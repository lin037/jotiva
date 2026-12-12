use crate::library::{LibraryAccess, workspace::Workspace};
mod config;
use config::{
    Config, Destination, FolderRule, UploadMethod, UploadProfile, UploadSettings,
    existing_directory,
};
mod local;
mod upload;

use crate::{
    events,
    library::notes::NoteId,
    platform::{CredentialKind, KeyAction},
    storage, windows,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use tauri::{
    AppHandle, Emitter, Manager, WebviewWindow, http,
    ipc::{InvokeBody, Request},
};

const LIMIT: usize = 32 * 1024 * 1024;

#[derive(Default, Deserialize, Serialize)]
struct Saved {
    config: Config,
    // Previously selected folders keep their existing Markdown image links readable.
    #[serde(default)]
    directories: Vec<PathBuf>,
}

pub struct Images {
    file: PathBuf,
    saved: Saved,
    revision: u64,
}

impl Images {
    pub fn load(file: PathBuf) -> io::Result<Self> {
        let mut saved: Saved = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Saved::default(),
            Err(e) => return Err(e),
        };
        saved.config.upgrade_upload();
        Ok(Self {
            file,
            saved,
            revision: 0,
        })
    }

    fn view(&self, folder: Option<PathBuf>) -> SettingsView {
        let config = &self.saved.config;
        SettingsView {
            revision: self.revision,
            folder: folder.map(|path| FolderContext {
                effective_rule: config.rule_at(&path).cloned(),
                inherited_rule: path
                    .parent()
                    .and_then(|parent| config.rule_at(parent))
                    .cloned(),
                path,
            }),
            config: config.clone(),
        }
    }

    fn check_revision(&self, revision: u64) -> Result<(), String> {
        if revision != self.revision {
            return Err("图片设置已在别处更新，请重新载入后再保存。".into());
        }
        Ok(())
    }

    fn read_roots(&self, workspace: &Workspace, doc: &Path, destination: &str) -> Vec<PathBuf> {
        let mut roots = self.saved.directories.clone();
        if !destination.starts_with("file:") {
            roots.extend(workspace.roots_containing(doc).cloned());
        }
        roots
    }

    fn save(&mut self, mut config: Config) -> Result<(), String> {
        config.validate(&self.saved.config)?;
        let mut directories = self.saved.directories.clone();
        if !config.directory.as_os_str().is_empty() && !directories.contains(&config.directory) {
            directories.push(config.directory.clone());
        }
        for rule in &config.rules {
            if let Some((base, parts)) = rule.fixed_path()? {
                let directory = base.join(parts);
                if !directories.contains(&directory) {
                    directories.push(directory);
                }
            }
        }
        let saved = Saved {
            config,
            directories,
        };
        storage::write_json(&self.file, &saved).map_err(|e| e.to_string())?;
        self.saved = saved;
        self.revision += 1;
        Ok(())
    }
}

fn settings_folder(
    window: &WebviewWindow,
    folder: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let path = match (window.label(), folder) {
        (windows::SETTINGS, None) => return Ok(None),
        (windows::SETTINGS, Some(path)) => {
            if window.library(|data| {
                data.images
                    .saved
                    .config
                    .rules
                    .iter()
                    .any(|rule| rule.path == path)
            }) {
                return Ok(Some(path.to_owned()));
            }
            return existing_directory(path).map(Some);
        }
        (windows::MAIN, Some(path)) => existing_directory(path)?,
        _ => return Err("请在设置或文件夹菜单中管理图片".into()),
    };
    let app = window.app_handle();
    if app.library(|data| data.workspace.resolve(&path)).is_ok()
        || app
            .library(|data| data.folders.list())
            .iter()
            .any(|folder| path == folder.path)
        || path == app.library(|data| data.notes.inbox_directory())
    {
        return Ok(Some(path));
    }
    Err("这个文件夹已移出工作区或归档目录。".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    revision: u64,
    config: Config,
    folder: Option<FolderContext>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FolderContext {
    path: PathBuf,
    effective_rule: Option<FolderRule>,
    inherited_rule: Option<FolderRule>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRoutePreview {
    location: Option<String>,
    link: Option<String>,
}

#[tauri::command]
pub fn read_image_settings(
    window: WebviewWindow,
    folder: Option<PathBuf>,
) -> Result<SettingsView, String> {
    let folder = settings_folder(&window, folder.as_deref())?;
    Ok(window.library(|data| data.images.view(folder)))
}

#[tauri::command]
pub fn save_image_settings(
    window: WebviewWindow,
    config: Config,
    revision: u64,
) -> Result<SettingsView, String> {
    settings_folder(&window, None)?;
    let mut config = config;
    window
        .library(|data| {
            let state = &mut data.images;
            state.check_revision(revision)?;
            config.rules.clone_from(&state.saved.config.rules);
            config.uploads.clone_from(&state.saved.config.uploads);
            state.save(config)?;
            Ok::<_, String>(state.view(None))
        })
        .inspect(|_| notify_image_settings(window.app_handle()))
}

#[tauri::command]
pub fn save_image_folder(
    window: WebviewWindow,
    folder: PathBuf,
    rule: Option<FolderRule>,
    revision: u64,
) -> Result<SettingsView, String> {
    let path = settings_folder(&window, Some(&folder))?.ok_or("请选择已有的目录")?;
    let view = window.library(|data| {
        let state = &mut data.images;
        state.check_revision(revision)?;
        let mut config = state.saved.config.clone();
        config.set_rule(&path, rule);
        state.save(config)?;
        Ok::<_, String>(state.view(Some(path)))
    })?;
    notify_image_settings(window.app_handle());
    Ok(view)
}

fn notify_image_settings(app: &AppHandle) {
    for label in [windows::MAIN, windows::SETTINGS] {
        let _ = app.emit_to(label, events::IMAGE_SETTINGS_CHANGED, ());
    }
}

#[tauri::command]
pub fn save_image_upload_profile(
    window: WebviewWindow,
    id: Option<String>,
    profile: Option<UploadSettings>,
    revision: u64,
) -> Result<SettingsView, String> {
    settings_folder(&window, None)?;
    let view = window.library(|data| {
        let state = &mut data.images;
        state.check_revision(revision)?;
        let mut config = state.saved.config.clone();
        let index = id
            .as_ref()
            .map(|id| {
                config
                    .uploads
                    .iter()
                    .position(|p| p.id == *id)
                    .ok_or("找不到图片上传配置。")
            })
            .transpose()?;
        if let Some(mut settings) = profile {
            settings.validate()?;
            let name = settings.name.to_lowercase();
            if config
                .uploads
                .iter()
                .enumerate()
                .any(|(position, profile)| {
                    Some(position) != index && profile.settings.name.to_lowercase() == name
                })
            {
                return Err("已存在同名的上传配置。".into());
            }
            if let Some(index) = index {
                config.uploads[index].settings = settings;
            } else {
                config.uploads.push(UploadProfile {
                    id: uuid::Uuid::new_v4().to_string(),
                    settings,
                });
            }
        } else if let Some(index) = index {
            let id = &config.uploads[index].id;
            if config.rules.iter().any(|rule| {
                rule.mode == Destination::Http && rule.upload_profile.as_ref() == Some(id)
            }) || (config.default_upload.as_ref() == Some(id)
                && (config.default_mode == Destination::Http
                    || config.rules.iter().any(|rule| {
                        rule.mode == Destination::Http && rule.upload_profile.is_none()
                    })))
            {
                return Err("此上传配置正在使用，请先更改默认方式或相关文件夹规则。".into());
            }
            if config.default_upload.as_ref() == Some(id) {
                config.default_upload = None;
            }
            config.uploads.remove(index);
        } else {
            return Err("找不到图片上传配置。".into());
        }
        state.save(config)?;
        Ok::<_, String>(state.view(None))
    })?;
    notify_image_settings(window.app_handle());
    Ok(view)
}

#[tauri::command]
pub fn preview_image_route(
    window: WebviewWindow,
    folder: PathBuf,
    rule: Option<FolderRule>,
    id: Option<NoteId>,
) -> Result<ImageRoutePreview, String> {
    let path = settings_folder(&window, Some(&folder))?.ok_or("请选择已有的目录")?;
    let (mut config, document) = window.library(|data| {
        let config = data.images.saved.config.clone();
        let document = id
            .and_then(|id| data.notes.disk_path(id))
            .map(Path::to_owned);
        (config, document)
    });
    let previous = config.clone();
    config.set_rule(&path, rule);
    config.validate(&previous)?;
    let matches_scope = |doc: &Path| {
        doc.parent().is_some_and(|parent| parent.starts_with(&path))
            && config
                .rule_for(doc)
                .is_none_or(|rule| !rule.path.starts_with(&path) || rule.path == path)
    };
    let document = document.filter(|doc| matches_scope(doc));
    let has_document = document.is_some();
    let document = document.unwrap_or_else(|| path.join("example.md"));
    let mode = config.mode_for(&document);
    if mode == Destination::Http {
        let profile = config
            .upload_for(&document)
            .ok_or("请选择有效的图片上传配置。")?;
        let data = &profile.settings;
        let link = (data.method == UploadMethod::Put)
            .then(|| upload::filename_url(&data.public_url, "diagram.png"))
            .transpose()?
            .map(Into::into);
        return Ok(ImageRoutePreview {
            location: Some(data.name.clone()),
            link,
        });
    }
    let route = local::route(&document, &config, mode)?;
    let directory = route.base.join(&route.parts);
    let link = route.link(&directory.join("diagram.png"))?;
    let location = if mode == Destination::Relative && !has_document {
        None
    } else {
        let location = if config.group_by_document {
            directory.parent().unwrap_or(&directory)
        } else {
            &directory
        };
        Some(location.to_string_lossy().into_owned())
    };
    Ok(ImageRoutePreview {
        location,
        link: Some(link),
    })
}

#[tauri::command]
pub async fn image_key(
    window: WebviewWindow,
    address: String,
    method: UploadMethod,
    action: KeyAction,
) -> Result<bool, String> {
    settings_folder(&window, None)?;
    let url = upload::credential_address(method, &address)?;
    let service = format!("{}.images", window.config().identifier);
    tauri::async_runtime::spawn_blocking(move || {
        action
            .apply(&service, CredentialKind::ImageUpload, url.as_str())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Serialize)]
pub struct Options {
    compress: bool,
    revision: u64,
    mode: Destination,
}

#[tauri::command]
pub fn image_options(app: AppHandle, id: NoteId) -> Result<Options, String> {
    let path = document(&app, id)?;
    Ok(app.library(|data| {
        let state = &data.images;
        Options {
            mode: state.saved.config.mode_for(&path),
            compress: state.saved.config.compress,
            revision: state.revision,
        }
    }))
}

fn document(app: &AppHandle, id: NoteId) -> Result<PathBuf, String> {
    app.library(|data| {
        let notes = &data.notes;
        if let Some(path) = notes.disk_path(id) {
            return Ok(path.to_owned());
        }
        if notes.title(id).is_none() {
            return Err("找不到图片所属的文档".into());
        }
        Ok(notes.inbox_directory().join(format!("{id}.md")))
    })
}

fn image_format(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(("gif", "image/gif"))
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some(("webp", "image/webp"))
    } else if bytes.get(4..8) == Some(b"ftyp")
        && matches!(bytes.get(8..12), Some(b"avif" | b"avis"))
    {
        Some(("avif", "image/avif"))
    } else if is_svg(bytes) {
        Some(("svg", "image/svg+xml"))
    } else {
        None
    }
}

fn is_svg(bytes: &[u8]) -> bool {
    use quick_xml::{NsReader, events::Event, name::ResolveResult};

    let Ok(source) = std::str::from_utf8(bytes) else {
        return false;
    };
    if !source
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
    {
        return false;
    }
    let mut reader = NsReader::from_str(source);
    let mut depth = 0_usize;
    let mut seen_root = false;
    loop {
        let Ok((namespace, event)) = reader.read_resolved_event() else {
            return false;
        };
        let open = matches!(event, Event::Start(_));
        match event {
            Event::Start(element) | Event::Empty(element) => {
                if depth == 0 {
                    if seen_root
                        || element.local_name().as_ref() != "svg"
                        || !matches!(namespace, ResolveResult::Bound(ns) if ns.as_ref() == "http://www.w3.org/2000/svg")
                    {
                        return false;
                    }
                    seen_root = true;
                }
                depth += usize::from(open);
            }
            Event::End(_) if depth > 0 => depth -= 1,
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
            Event::Text(text) if depth > 0 || text.as_ref().trim().is_empty() => {}
            Event::CData(_) | Event::GeneralRef(_) if depth > 0 => {}
            Event::Eof => return seen_root && depth == 0,
            // In particular, a DTD is outside the supported image format.
            _ => return false,
        }
    }
}

#[tauri::command]
pub async fn store_note_image(app: AppHandle, request: Request<'_>) -> Result<String, String> {
    let number = |key: &str| {
        request
            .headers()
            .get(key)
            .and_then(|s| s.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or("无效的图片请求")
    };
    let id = number("x-jot-note")?;
    let revision = number("x-jot-revision")?;
    let path = document(&app, id)?;
    let (config, mode) = app.library(|data| {
        let state = &data.images;
        let mode = state.saved.config.mode_for(&path);
        let expected = request
            .headers()
            .get("x-jot-mode")
            .and_then(|h| h.to_str().ok());
        if revision != state.revision || expected != Some(mode.as_str()) {
            return Err("图片设置已经改变，请重新插入图片".into());
        }
        Ok::<_, String>((state.saved.config.clone(), mode))
    })?;
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("缺少图片数据".into());
    };
    if bytes.len() > LIMIT {
        return Err("图片超过 32 MiB".into());
    }
    let (ext, mime) = image_format(bytes).ok_or("支持 PNG、JPEG、GIF、WebP、AVIF 和 SVG 图片")?;
    let name = request
        .headers()
        .get("x-jot-name")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("image");
    let decoded = percent_encoding::percent_decode_str(name).decode_utf8_lossy();
    let stem = local::safe_stem(
        Path::new(decoded.as_ref())
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image"),
    );
    let bytes = bytes.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if mode == Destination::Http {
            let settings = &config
                .upload_for(&path)
                .ok_or("请选择有效的图片上传配置。")?
                .settings;
            let service = format!("{}.images", app.config().identifier);
            let key = if settings.bearer {
                let url = upload::credential_address(settings.method, &settings.endpoint)?;
                Some(upload::credential(&service, url.as_str())?)
            } else {
                None
            };
            upload::send(
                settings,
                &format!("{stem}-{}.{}", uuid::Uuid::new_v4(), ext),
                mime,
                bytes,
                key.as_deref(),
            )
        } else {
            local::save(&path, &config, mode, &stem, ext, &bytes)
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

pub(crate) fn read_note_image(
    app: &AppHandle,
    id: NoteId,
    destination: &str,
) -> Option<(&'static str, Vec<u8>)> {
    let doc = document(app, id).ok()?;
    let roots = app.library(|data| data.images.read_roots(&data.workspace, &doc, destination));
    local::read(&doc, destination, &roots)
}

pub fn serve(
    context: tauri::UriSchemeContext<'_, tauri::Wry>,
    request: http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let read = || {
            let route =
                percent_encoding::percent_decode_str(request.uri().path().strip_prefix('/')?)
                    .decode_utf8()
                    .ok()?;
            let (id, dest) = route.split_once('/')?;
            read_note_image(&app, id.parse().ok()?, dest)
        };
        let (code, mime, bytes) = match read() {
            Some((mime, bytes)) => (200, mime, bytes),
            None => (404, "text/plain", Vec::new()),
        };
        let mut response = http::Response::builder()
            .status(code)
            .header("Content-Type", mime)
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store");
        if mime == "image/svg+xml" {
            // Keep SVG inert even if the asset URL is opened as a document.
            response = response.header(
                "Content-Security-Policy",
                "sandbox; default-src 'none'; style-src 'unsafe-inline'; img-src data:",
            );
        }
        responder.respond(response.body(bytes).unwrap());
    });
}

#[cfg(test)]
mod tests;
