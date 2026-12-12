mod pdf;
pub(crate) mod preview;
pub(crate) mod renderer;
pub(crate) mod semantic;

use crate::{events, platform::Native, platform::StorageBackend, storage, windows};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tauri::{
    AppHandle, Emitter, Manager, WebviewWindow,
    ipc::{InvokeBody, Request, Response},
};
use tempfile::TempDir;

pub(crate) const RENDERER_LABEL_PREFIX: &str = "export-";
const RENDERER_START_TIMEOUT: Duration = Duration::from_secs(30);
const PDF_RENDER_TIMEOUT: Duration = Duration::from_secs(150);
const RECENT_RESULTS_LIMIT: usize = 6;
// Leave room for extensions and collision suffixes within filesystem component limits.
const MAX_FILENAME_BYTES: usize = 200;
const MAX_CONTINUOUS_HEIGHT_MM: f64 = 4_000.0;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Pdf,
    Pages,
    Long,
    Docx,
    Latex,
}

impl Format {
    fn extension(self) -> Option<&'static str> {
        match self {
            Self::Pdf => Some("pdf"),
            Self::Long => Some("png"),
            Self::Pages => None,
            Self::Docx => Some("docx"),
            Self::Latex => Some("zip"),
        }
    }

    fn semantic(self) -> bool {
        matches!(self, Self::Docx | Self::Latex)
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    width: f64,
    height: f64,
    margin: f64,
    leading: f64,
    heading: f64,
    font_size: f64,
    columns: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    long_scale: Option<u8>,
    #[serde(default)]
    paper_style: bool,
}

impl Layout {
    fn valid(&self) -> bool {
        [self.width, self.height]
            .iter()
            .all(|value| (100.0..=420.0).contains(value))
            && (5.0..=35.0).contains(&self.margin)
            && (1.0..=2.5).contains(&self.leading)
            && (0.8..=1.5).contains(&self.heading)
            && (8.0..=24.0).contains(&self.font_size)
            && (1..=4).contains(&self.columns)
            && self.long_scale.is_none_or(|scale| matches!(scale, 1 | 2))
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct ExportAppearance {
    scheme: String,
    font_family: String,
    colors: BTreeMap<String, String>,
}

#[derive(Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportInput {
    note_id: crate::library::notes::NoteId,
    source: String,
    title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    appearance: Option<ExportAppearance>,
    layout: Layout,
    format: Format,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reference_doc: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Layout,
    Rendering,
    Saving,
    Cancelling,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    Render,
    Save,
    ImageTooLarge,
    Interrupted,
    PandocMissing,
    PandocDataMissing,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    id: String,
    title: String,
    format: Format,
    stage: Stage,
    pages: Option<(u32, u32)>,
    failure: Option<Failure>,
}

struct Work {
    input: Arc<ExportInput>,
    destination: PathBuf,
    replace: bool,
    scratch: TempDir,
    cancelled: AtomicBool,
    claimed: AtomicBool,
    committing: AtomicBool,
    printing: tokio::sync::Mutex<()>,
    prepared_pdf: bool,
}

impl Work {
    fn pdf(&self) -> PathBuf {
        self.scratch.path().join("document.pdf")
    }
    fn images(&self) -> PathBuf {
        self.scratch.path().join("pages")
    }
    fn page_image(&self, page: u32, total: u32) -> PathBuf {
        let digits = total.to_string().len().max(2);
        self.images().join(format!("{page:0digits$}.png"))
    }
    fn long_image(&self) -> PathBuf {
        self.scratch.path().join("long.png")
    }
    fn semantic_file(&self) -> PathBuf {
        self.scratch
            .path()
            .join(if self.input.format == Format::Docx {
                "document.docx"
            } else {
                "document.zip"
            })
    }
    fn active(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire)
    }
}

struct Entry {
    task: Task,
    work: Option<Arc<Work>>,
    retry: Option<(Arc<ExportInput>, PathBuf)>,
    output: Option<PathBuf>,
}

#[derive(Default)]
struct State {
    tasks: VecDeque<Entry>,
    directory: Option<PathBuf>,
}

pub struct Exports {
    state: Mutex<State>,
    preferences: PathBuf,
    previews: preview::Previews,
}

impl Exports {
    pub fn load(preferences: PathBuf) -> Self {
        let directory = fs::read(&preferences)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            state: Mutex::new(State {
                directory,
                ..State::default()
            }),
            preferences,
            previews: preview::Previews::default(),
        }
    }

    fn tasks(&self) -> Vec<Task> {
        self.state
            .lock()
            .unwrap()
            .tasks
            .iter()
            .map(|entry| entry.task.clone())
            .collect()
    }

    fn output(&self, id: &str) -> Result<PathBuf, String> {
        self.state
            .lock()
            .unwrap()
            .tasks
            .iter()
            .find(|entry| entry.task.id == id)
            .and_then(|entry| entry.output.clone())
            .ok_or_else(|| crate::i18n::t("此路径已不存在").into())
    }

    fn work(&self, id: &str) -> Result<Arc<Work>, String> {
        self.state
            .lock()
            .unwrap()
            .tasks
            .iter()
            .find(|entry| entry.task.id == id)
            .and_then(|entry| entry.work.clone())
            .ok_or_else(|| crate::i18n::t("导出任务已结束").into())
    }

    fn finish(&self, id: &str, result: Result<PathBuf, Failure>) -> bool {
        let mut state = self.state.lock().unwrap();
        let Some(index) = state.tasks.iter().position(|entry| entry.task.id == id) else {
            return false;
        };
        let Some(work) = state.tasks[index].work.take() else {
            return false;
        };
        let mut entry = state.tasks.remove(index).expect("export task exists");
        entry.task.pages = None;
        match result {
            Ok(path) => {
                entry.task.stage = Stage::Done;
                entry.output = Some(path);
                state.directory = work.destination.parent().map(Path::to_path_buf);
                if let Err(error) = storage::write_json(&self.preferences, &state.directory) {
                    eprintln!("Jotiva export preferences: {error}");
                }
            }
            Err(_) if !work.active() => entry.task.stage = Stage::Cancelled,
            Err(error) => {
                entry.task.stage = Stage::Failed;
                entry.task.failure = Some(error);
                entry.retry = Some((work.input.clone(), work.destination.clone()));
            }
        }
        // Retain the latest completions even if an older job ran for longer.
        let first_result = state
            .tasks
            .iter()
            .position(|entry| entry.work.is_none())
            .unwrap_or(state.tasks.len());
        state.tasks.insert(first_result, entry);
        state.tasks.truncate(first_result + RECENT_RESULTS_LIMIT);
        true
    }
}

fn publish(app: &AppHandle) {
    let exports = app.state::<Exports>();
    let state = exports.state.lock().unwrap();
    let tasks: Vec<_> = state.tasks.iter().map(|entry| &entry.task).collect();
    let _ = app.emit(events::EXPORTS_CHANGED, tasks);
}

fn id_for(window: &WebviewWindow) -> Result<&str, String> {
    window
        .label()
        .strip_prefix(RENDERER_LABEL_PREFIX)
        .ok_or_else(|| crate::i18n::t("导出任务已结束").into())
}

fn can_export(window: &WebviewWindow) -> bool {
    let label = window.label();
    label == windows::MAIN || windows::is_quick(label) || windows::document_id(label).is_some()
}

fn filename(title: &str) -> String {
    let mut bytes = 0;
    let s: String = title
        .chars()
        .map(|ch| {
            if Native::invalid_name_char(ch)
                || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                || ch.is_control()
            {
                '_'
            } else {
                ch
            }
        })
        .take_while(|ch| {
            bytes += ch.len_utf8();
            bytes <= MAX_FILENAME_BYTES
        })
        .collect();
    let s = s.trim().trim_end_matches([' ', '.']);
    if s.is_empty() || Native::reserved_name(s) {
        crate::i18n::t("未命名").into()
    } else {
        s.into()
    }
}

async fn start(
    window: WebviewWindow,
    input: Arc<ExportInput>,
    previous: Option<PathBuf>,
    preview_token: Option<&str>,
) -> Result<Option<String>, String> {
    if !can_export(&window) || !input.layout.valid() {
        return Err(crate::i18n::t("无法导出文档").into());
    }
    if input.format.semantic() && semantic::pandoc().is_none() {
        return Err(crate::i18n::t("Word 和 LaTeX 导出需要安装 Pandoc。").into());
    }
    let app = window.app_handle();
    let exports = app.state::<Exports>();
    let prepared =
        preview_token.and_then(|token| exports.previews.prepared(window.label(), token, &input));
    let suggested = filename(&input.title);
    let extension = input.format.extension();
    let saved = exports.state.lock().unwrap().directory.clone();
    let directory = previous
        .as_ref()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .or(saved)
        .filter(|path| path.is_dir())
        .or_else(|| app.path().download_dir().ok().filter(|path| path.is_dir()));
    let name = extension
        .map(|ext| {
            previous
                .as_ref()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("{suggested}.{ext}"))
        })
        .unwrap_or_default();
    let Some(chosen) = crate::platform::choose_export(directory, name, extension).await? else {
        return Ok(None);
    };
    let parent = if extension.is_some() {
        chosen
            .parent()
            .ok_or(crate::i18n::t("无法保存到所选位置"))?
    } else {
        &chosen
    };
    let parent = parent
        .canonicalize()
        .map_err(|_| crate::i18n::t("无法保存到所选位置"))?;
    let scratch = tempfile::Builder::new()
        .prefix("jotiva-export-")
        .tempdir()
        .map_err(|_| crate::i18n::t("无法保存到所选位置"))?;
    let id = uuid::Uuid::new_v4().to_string();
    let label = format!("{RENDERER_LABEL_PREFIX}{id}");
    {
        let mut state = exports.state.lock().unwrap();
        let reserved = |path: &Path| {
            state.tasks.iter().any(|entry| {
                entry.work.as_ref().is_some_and(|work| {
                    work.destination == path
                        || same_file::is_same_file(&work.destination, path).unwrap_or(false)
                })
            })
        };
        let (destination, replace) = if let Some(ext) = extension {
            let mut path = parent.join(
                chosen
                    .file_name()
                    .ok_or(crate::i18n::t("无法保存到所选位置"))?,
            );
            let replace = path.is_file();
            match path.extension().and_then(|ext| ext.to_str()) {
                Some(value) if value.eq_ignore_ascii_case(ext) => {}
                None => {
                    path.set_extension(ext);
                }
                Some(_) => return Err(crate::i18n::t("请选择与导出格式对应的文件扩展名").into()),
            }
            if reserved(&path) {
                return Err(crate::i18n::t("此位置已有导出任务，请选择其他位置").into());
            }
            (path, replace && chosen.extension().is_some())
        } else {
            let mut path = parent.join(&suggested);
            let mut suffix = 2;
            while path.symlink_metadata().is_ok() || reserved(&path) {
                path = parent.join(format!("{suggested} ({suffix})"));
                suffix += 1;
            }
            (path, false)
        };
        let work = Work {
            input: input.clone(),
            destination,
            replace,
            scratch,
            cancelled: false.into(),
            claimed: false.into(),
            committing: false.into(),
            printing: tokio::sync::Mutex::new(()),
            prepared_pdf: prepared.is_some(),
        };
        if let Some(prepared) = prepared.as_ref() {
            fs::copy(prepared.pdf(), work.pdf()).map_err(|_| crate::i18n::t("无法生成导出文件"))?;
        }
        if input.format == Format::Pages {
            fs::create_dir(work.images()).map_err(|_| crate::i18n::t("无法保存到所选位置"))?;
        }
        state.tasks.push_front(Entry {
            task: Task {
                id: id.clone(),
                title: input.title.clone(),
                format: input.format,
                stage: if work.prepared_pdf {
                    Stage::Rendering
                } else {
                    Stage::Layout
                },
                pages: None,
                failure: None,
            },
            work: Some(Arc::new(work)),
            retry: None,
            output: None,
        });
    }
    publish(app);
    let handle = app.clone();
    if let Err(error) = windows::on_main_thread(move || {
        windows::export_renderer(&handle, &label).map_err(|error| error.to_string())
    })
    .await
    {
        eprintln!("Jotiva export window: {error}");
        finish(app, &id, Err(Failure::Render));
    }
    let timeout_app = app.clone();
    let timeout_id = id.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(RENDERER_START_TIMEOUT).await;
        if timeout_app
            .state::<Exports>()
            .work(&timeout_id)
            .is_ok_and(|work| !work.claimed.load(Ordering::Acquire))
        {
            finish(&timeout_app, &timeout_id, Err(Failure::Interrupted));
            close_renderer(&timeout_app, &timeout_id);
        }
    });
    Ok(Some(id))
}

fn finish(app: &AppHandle, id: &str, result: Result<PathBuf, Failure>) {
    if app.state::<Exports>().finish(id, result) {
        publish(app);
    }
}

fn close_renderer(app: &AppHandle, id: &str) {
    if let Some(view) = app.get_webview_window(&format!("{RENDERER_LABEL_PREFIX}{id}")) {
        let _ = view.destroy();
    }
}

pub fn window_destroyed(app: &AppHandle, label: &str) {
    if preview::window_destroyed(app, label) {
        return;
    }
    if let Some(id) = label.strip_prefix(RENDERER_LABEL_PREFIX)
        && app
            .state::<Exports>()
            .work(id)
            .is_ok_and(|work| !work.committing.load(Ordering::Acquire))
    {
        finish(app, id, Err(Failure::Interrupted));
    }
}

#[tauri::command]
pub async fn start_document_export(
    window: WebviewWindow,
    input: ExportInput,
    preview_token: Option<String>,
) -> Result<Option<String>, String> {
    start(window, Arc::new(input), None, preview_token.as_deref()).await
}

#[tauri::command]
pub fn list_document_exports(app: AppHandle) -> Vec<Task> {
    app.state::<Exports>().tasks()
}

#[tauri::command]
pub async fn retry_document_export(
    window: WebviewWindow,
    id: String,
    format: Option<Format>,
) -> Result<Option<String>, String> {
    let previous = window
        .state::<Exports>()
        .state
        .lock()
        .unwrap()
        .tasks
        .iter()
        .find(|entry| entry.task.id == id)
        .and_then(|entry| entry.retry.clone());
    let Some((mut input, path)) = previous else {
        return Ok(None);
    };
    if let Some(format) = format {
        let input = Arc::make_mut(&mut input);
        input.format = format;
        if format != Format::Long {
            input.layout.long_scale = None;
        }
    }
    let next = start(window.clone(), input, Some(path), None).await?;
    if next.is_some() {
        window
            .state::<Exports>()
            .state
            .lock()
            .unwrap()
            .tasks
            .retain(|entry| entry.task.id != id);
        publish(window.app_handle());
    }
    Ok(next)
}

#[tauri::command]
pub fn cancel_document_export(app: AppHandle, id: String) {
    let cancelled = {
        let exports = app.state::<Exports>();
        let mut state = exports.state.lock().unwrap();
        state
            .tasks
            .iter_mut()
            .find(|entry| entry.task.id == id)
            .is_some_and(|entry| {
                let Some(work) = &entry.work else {
                    return false;
                };
                work.cancelled.store(true, Ordering::Release);
                entry.task.stage = Stage::Cancelling;
                true
            })
    };
    if cancelled {
        publish(&app);
    }
}

#[tauri::command]
pub async fn open_document_export(app: AppHandle, id: String) -> Result<(), String> {
    let path = app.state::<Exports>().output(&id)?;
    let result = tauri::async_runtime::spawn_blocking(move || {
        tauri_plugin_opener::open_path(path, None::<&str>)
    })
    .await;
    let error = match result {
        Ok(Ok(())) => return Ok(()),
        Ok(Err(tauri_plugin_opener::Error::Io(error)))
            if error.kind() == std::io::ErrorKind::NotFound =>
        {
            return Err(crate::i18n::t("此路径已不存在").into());
        }
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    eprintln!("Jotiva open export: {error}");
    Err(crate::i18n::t("无法打开导出结果").into())
}

#[tauri::command]
pub fn reveal_document_export(app: AppHandle, id: String) -> Result<(), String> {
    crate::library::file_actions::reveal_file(app.state::<Exports>().output(&id)?)
}

fn commit(work: &Work, pages: Option<(u32, u32)>) -> std::io::Result<PathBuf> {
    let source = match work.input.format {
        Format::Pdf => work.pdf(),
        Format::Long => work.long_image(),
        Format::Docx | Format::Latex => work.semantic_file(),
        Format::Pages => {
            if !pages.is_some_and(|(done, total)| {
                done == total && (1..=total).all(|page| work.page_image(page, total).is_file())
            }) {
                return Err(std::io::Error::other("Incomplete page export"));
            }
            work.images()
        }
    };
    let parent = work
        .destination
        .parent()
        .ok_or_else(|| std::io::Error::other("Missing export directory"))?;
    storage::check_directory(parent)?;
    if !work.active() {
        return Err(std::io::Error::other("Export cancelled"));
    }
    if work.input.format == Format::Pages {
        let staged = tempfile::Builder::new()
            .prefix(".jotiva-export-")
            .tempdir_in(parent)?;
        for entry in fs::read_dir(source)? {
            if !work.active() {
                return Err(std::io::Error::other("Export cancelled"));
            }
            let entry = entry?;
            fs::copy(entry.path(), staged.path().join(entry.file_name()))?;
        }
        if !work.active() {
            return Err(std::io::Error::other("Export cancelled"));
        }
        Native::rename_exclusive(staged.path(), &work.destination)?;
    } else {
        let staged = tempfile::Builder::new()
            .prefix(".jotiva-export-")
            .tempfile_in(parent)?;
        fs::copy(source, staged.path())?;
        staged.as_file().sync_all()?;
        if !work.active() {
            return Err(std::io::Error::other("Export cancelled"));
        }
        if work.replace {
            staged.persist(&work.destination)?;
        } else {
            staged.persist_noclobber(&work.destination)?;
        }
    }
    Ok(work.destination.clone())
}

#[cfg(test)]
mod tests;
