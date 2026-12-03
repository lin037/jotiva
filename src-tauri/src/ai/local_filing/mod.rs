mod package;

use crate::{
    desktop, events,
    library::{
        LibraryAccess,
        folders::{Folder, markdown_paths},
    },
    storage::write_json,
    windows,
};
use jotiva_cascade::{Classifier, FilingMode, Request};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tokio::sync::Semaphore;

use self::package::{Release, invalid};

const DIRECTORY: &str = "filing-models";
const CURRENT: &str = "current.json";
const PREFIX: &str = "model-";
const STAGING: &str = ".install-";
const MAX_FOLDERS: usize = 254;
const REFERENCES_PER_FOLDER: usize = 3;
const REFERENCE_BYTES: u64 = 4096;
const REFERENCE_CHARS: usize = 900;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ModelVersion {
    version: Version,
    bytes: u64,
}

#[derive(Clone, Default, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Activity {
    #[default]
    Idle,
    Checking,
    Downloading {
        percent: u64,
    },
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    release_configured: bool,
    installed: Option<ModelVersion>,
    available: Option<ModelVersion>,
    activity: Activity,
}

struct State {
    installed: Option<ModelVersion>,
    available: Option<Release>,
    activity: Activity,
    classifier: Option<Classifier>,
}

pub(crate) struct Models {
    root: PathBuf,
    repository: Option<&'static str>,
    operation: Semaphore,
    cancelled: AtomicBool,
    state: Mutex<State>,
}

impl Models {
    pub(crate) fn new(data: PathBuf) -> Self {
        let root = data.join(DIRECTORY);
        let installed = installed_model(&root);
        Self {
            root,
            repository: package::repository(),
            operation: Semaphore::new(1),
            cancelled: AtomicBool::new(false),
            state: Mutex::new(State {
                installed,
                available: None,
                activity: Activity::Idle,
                classifier: None,
            }),
        }
    }

    pub(crate) fn installed(&self) -> bool {
        self.state_with_installed_model().installed.is_some()
    }

    fn status(&self) -> ModelStatus {
        let state = self.state_with_installed_model();
        ModelStatus {
            release_configured: self.repository.is_some(),
            installed: state.installed.clone(),
            available: state.available.as_ref().map(|asset| ModelVersion {
                version: asset.version.clone(),
                bytes: asset.bytes,
            }),
            activity: state.activity.clone(),
        }
    }

    fn record_release(&self, asset: Release) -> Option<Release> {
        let mut state = self.state_with_installed_model();
        let available = state
            .installed
            .as_ref()
            .is_none_or(|model| asset.version > model.version)
            .then_some(asset);
        state.available = available.clone();
        available
    }

    fn publish(&self, app: &AppHandle, activity: Activity) {
        self.state.lock().unwrap().activity = activity;
        let _ = app.emit_to(
            windows::SETTINGS,
            events::FILING_MODEL_STATUS,
            self.status(),
        );
    }

    fn install(
        &self,
        asset: &Release,
        receive: impl FnOnce(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        fs::create_dir_all(&self.root)?;
        if !fs::symlink_metadata(&self.root)?.is_dir() {
            return Err(invalid("invalid model directory"));
        }
        let staging = tempfile::Builder::new()
            .prefix(STAGING)
            .tempdir_in(&self.root)?;
        let zip = staging.path().join("model.zip");
        let unpacked = staging.path().join("model");
        fs::create_dir(&unpacked)?;
        receive(&zip)?;
        self.check_cancelled()?;
        let bytes = package::unpack(&zip, &unpacked, &asset.version)?;
        let classifier = Classifier::load(&unpacked, FilingMode::General)?;
        self.check_cancelled()?;

        let mut state = self.state_with_installed_model();
        let model = ModelVersion {
            version: asset.version.clone(),
            bytes,
        };
        let directory = model_directory(&self.root, &model.version);
        if state
            .installed
            .as_ref()
            .is_some_and(|old| old.version >= model.version)
        {
            return Ok(());
        }
        remove_directory(&directory)?;
        fs::rename(&unpacked, &directory)?;
        if let Err(error) = write_json(&self.root.join(CURRENT), &model) {
            let _ = remove_directory(&directory);
            return Err(error);
        }
        state.installed = Some(model);
        state.classifier = Some(classifier);
        state.available = None;
        drop(state);
        drop(staging);
        self.clean_unused();
        Ok(())
    }

    fn remove(&self) -> io::Result<()> {
        let mut state = self.state_with_installed_model();
        let Some(model) = &state.installed else {
            return Ok(());
        };
        remove_directory(&model_directory(&self.root, &model.version))?;
        state.installed = None;
        state.classifier = None;
        drop(state);
        match fs::remove_file(self.root.join(CURRENT)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn clean_unused(&self) {
        if !fs::symlink_metadata(&self.root).is_ok_and(|metadata| metadata.is_dir()) {
            return;
        }
        let installed = self.state_with_installed_model().installed.clone();
        let can_remove_versions = installed.is_some()
            || fs::symlink_metadata(self.root.join(CURRENT))
                .is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
        let Ok(entries) = fs::read_dir(&self.root) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(STAGING)
                || can_remove_versions
                    && name
                        .strip_prefix(PREFIX)
                        .and_then(|name| Version::parse(name).ok())
                        .is_some_and(|version| {
                            installed
                                .as_ref()
                                .is_none_or(|model| model.version != version)
                        })
            {
                let _ = remove_directory(&entry.path());
            }
        }
    }

    fn check_cancelled(&self) -> io::Result<()> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }

    pub(crate) fn suggest(&self, request: &Request) -> Result<Option<usize>, String> {
        let mut state = self.state_with_installed_model();
        let model = state
            .installed
            .as_ref()
            .ok_or("请先在设置中下载本地模型。")?;
        if state.classifier.is_none() {
            let dir = model_directory(&self.root, &model.version);
            state.classifier = Some(
                Classifier::load(&dir, FilingMode::General)
                    .map_err(|_| "无法加载本地模型，请在设置中移除后重新下载。")?,
            );
        }
        state
            .classifier
            .as_mut()
            .unwrap()
            .suggest(request)
            .map_err(|_| "无法生成本地归档建议，请重试。".into())
    }

    fn state_with_installed_model(&self) -> MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap();
        let installed = installed_model(&self.root);
        if state.installed != installed {
            if let Some(model) = &installed
                && state
                    .available
                    .as_ref()
                    .is_some_and(|asset| asset.version <= model.version)
            {
                state.available = None;
            }
            state.installed = installed;
            state.classifier = None;
        }
        state
    }
}

fn installed_model(root: &Path) -> Option<ModelVersion> {
    File::open(root.join(CURRENT))
        .ok()
        .and_then(|file| serde_json::from_reader::<_, ModelVersion>(file).ok())
        .filter(|model| model_directory(root, &model.version).is_dir())
}

fn remove_directory(directory: &Path) -> io::Result<()> {
    match fs::remove_dir_all(directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn model_directory(root: &Path, version: &Version) -> PathBuf {
    root.join(format!("{PREFIX}{version}"))
}

pub(crate) fn request(
    note: String,
    title: String,
    folders: &[Folder],
    original: Option<&Path>,
) -> Result<Request, String> {
    if folders.len() > MAX_FOLDERS {
        return Err("AI 一次最多可比较 254 个归档文件夹，请手动选择".into());
    }
    Ok(Request {
        title,
        note,
        folders: folders
            .iter()
            .map(|folder| format!("{}：{}", folder.name, folder.description))
            .collect(),
        support: folders
            .iter()
            .map(|folder| references(&folder.path, original))
            .collect(),
    })
}

fn references(directory: &Path, original: Option<&Path>) -> Vec<String> {
    let mut excerpts = Vec::new();
    for path in markdown_paths(directory).unwrap_or_default() {
        if !fs::canonicalize(&path).is_ok_and(|resolved| resolved == path)
            || original.is_some_and(|original| {
                original == path || same_file::is_same_file(original, &path).unwrap_or(false)
            })
        {
            continue;
        }
        let mut bytes = Vec::new();
        if File::open(path)
            .and_then(|file| file.take(REFERENCE_BYTES).read_to_end(&mut bytes))
            .is_ok()
        {
            let text = String::from_utf8_lossy(&bytes);
            let excerpt: String = text.trim().chars().take(REFERENCE_CHARS).collect();
            if !excerpt.is_empty() && !excerpts.contains(&excerpt) {
                excerpts.push(excerpt);
            }
        }
        if excerpts.len() == REFERENCES_PER_FOLDER {
            break;
        }
    }
    excerpts
}

pub(crate) fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let handle = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            let models = handle.state::<Models>();
            if let Ok(_operation) = models.operation.try_acquire() {
                models.clean_unused();
            }
        })
        .await;
        if app.state::<Models>().repository.is_none() {
            return;
        }
        loop {
            if app.state::<Models>().installed()
                && app.library(|data| data.filing.local_enabled())
                && !desktop::quitting(&app)
            {
                let _ = check(app.clone(), false).await;
            }
            tokio::time::sleep(Duration::from_secs(6 * 60 * 60)).await;
        }
    });
}

async fn check(app: AppHandle, install: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let models = app.state::<Models>();
        let repository = models.repository.ok_or("模型下载源尚未配置。")?;
        let _operation = models
            .operation
            .try_acquire()
            .map_err(|_| "正在处理本地模型，请稍候。")?;
        models.cancelled.store(false, Ordering::Relaxed);
        models.publish(&app, Activity::Checking);
        let result = (|| {
            let release =
                package::latest(repository).map_err(|_| "暂时无法获取模型版本，请稍后重试。")?;
            let available = models.record_release(release);
            if let (true, Some(asset)) = (install, available) {
                let mut percent = 0;
                models.publish(&app, Activity::Downloading { percent });
                let result = models.install(&asset, |path| {
                    package::download(&asset, path, |received| {
                        models.check_cancelled()?;
                        let next = received * 100 / asset.bytes;
                        if next != percent {
                            percent = next;
                            models.publish(&app, Activity::Downloading { percent });
                        }
                        Ok(())
                    })
                });
                if let Err(error) = result
                    && error.kind() != io::ErrorKind::Interrupted
                {
                    return Err("未能下载或安装模型，请检查网络和磁盘空间后重试。");
                }
            }
            Ok(())
        })();
        models.publish(&app, Activity::Idle);
        result.map_err(str::to_owned)
    })
    .await
    .map_err(|_| "暂时无法管理本地模型。".to_owned())?
}

fn settings_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != windows::SETTINGS {
        return Err("请在设置中管理归档".into());
    }
    Ok(())
}

#[tauri::command]
pub fn read_filing_model(window: WebviewWindow) -> Result<ModelStatus, String> {
    settings_only(&window)?;
    Ok(window.state::<Models>().status())
}

#[tauri::command]
pub async fn check_filing_model(window: WebviewWindow, install: bool) -> Result<(), String> {
    settings_only(&window)?;
    check(window.app_handle().clone(), install).await
}

#[tauri::command]
pub fn cancel_filing_model(window: WebviewWindow) -> Result<(), String> {
    settings_only(&window)?;
    let models = window.state::<Models>();
    if matches!(
        models.state.lock().unwrap().activity,
        Activity::Downloading { .. }
    ) {
        models.cancelled.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn remove_filing_model(window: WebviewWindow) -> Result<(), String> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let models = window.state::<Models>();
        let _operation = models
            .operation
            .try_acquire()
            .map_err(|_| "正在处理本地模型，请稍候。")?;
        let result = models.remove();
        models.publish(window.app_handle(), Activity::Idle);
        result.map_err(|_| "无法移除本地模型，请稍后重试。".into())
    })
    .await
    .map_err(|_| "暂时无法管理本地模型。".to_owned())?
}

#[cfg(test)]
mod tests;
