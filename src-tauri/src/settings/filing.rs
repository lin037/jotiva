use crate::ai::{
    provider::AiProtocol,
    tasks::filing::{Suggestion, query_model, request},
};
use crate::library::LibraryAccess;
use crate::net::endpoint;
use crate::platform::{CredentialKind, KeyAction};
use std::{collections::HashMap, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, ipc::Channel};
use tokio::sync::Semaphore;

use crate::{
    desktop, events,
    library::{
        folders::Folder,
        notes::{NoteId, Notes},
    },
    storage::{check_markdown, write_json},
    windows,
};

const DEFAULT_MODEL: &str = "jev-latest";

fn default_model() -> String {
    DEFAULT_MODEL.into()
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    enabled: bool,
    endpoint: String,
    protocol: AiProtocol,
    #[serde(default)]
    model: String,
    #[serde(default)]
    custom_instructions: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: String::new(),
            protocol: AiProtocol::JevSystemOne,
            model: default_model(),
            custom_instructions: String::new(),
        }
    }
}

impl Config {
    fn service_url(&self) -> Result<String, String> {
        self.protocol.service_url(&self.endpoint)
    }
}

fn filing_preferences(text: &str) -> Result<String, String> {
    if text.chars().count() > 500 || text.chars().any(|c| c.is_control() && c != '\n') {
        return Err("归档偏好最多 500 字，仅支持普通文本和换行".into());
    }
    Ok(text.trim().into())
}

fn model_name(value: &str, protocol: AiProtocol) -> Result<String, String> {
    let name = value.trim();
    if name.is_empty() {
        return if protocol == AiProtocol::JevSystemOne {
            Ok(default_model())
        } else {
            Err("请填写 Chat 服务的模型名称".into())
        };
    }
    if name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err("模型名称最多 128 个字符，不能包含控制字符".into());
    }
    Ok(name.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FilingSettings {
    #[serde(flatten)]
    config: Config,
    load_error: Option<String>,
}

pub struct Filing {
    load_error: Option<String>,
    file: PathBuf,
    config: Config,
    sequence: u64,
    attempts: HashMap<NoteId, Attempt>,
}

struct Attempt {
    version: u64,
    ticket: u64,
    suggestion: Option<Folder>,
}

impl Filing {
    pub fn load(file: PathBuf) -> Self {
        let read = fs::read(&file).and_then(|bytes| {
            let mut config: Config = serde_json::from_slice(&bytes)?;
            if config.enabled || !config.endpoint.is_empty() {
                config.service_url().map_err(io::Error::other)?;
            }
            config.model = model_name(&config.model, config.protocol).map_err(io::Error::other)?;
            filing_preferences(&config.custom_instructions).map_err(io::Error::other)?;
            Ok(config)
        });
        let (config, load_error) = match read {
            Ok(config) => (config, None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Config::default(), None),
            Err(error) => (Config::default(), Some(error.to_string())),
        };
        Self {
            file,
            config,
            load_error,
            sequence: 0,
            attempts: HashMap::new(),
        }
    }

    fn save(&mut self, config: Config) -> io::Result<()> {
        write_json(&self.file, &config)?;
        self.config = config;
        self.load_error = None;
        self.attempts.clear();
        Ok(())
    }

    fn begin(&mut self, id: NoteId, version: u64) -> Option<u64> {
        if !self.config.enabled
            || self
                .attempts
                .get(&id)
                .is_some_and(|last| last.version == version && last.suggestion.is_none())
        {
            return None;
        }
        self.sequence += 1;
        self.attempts.insert(
            id,
            Attempt {
                version,
                ticket: self.sequence,
                suggestion: None,
            },
        );
        Some(self.sequence)
    }

    pub fn pending_for_edit(&self, id: NoteId, version: u64) -> Option<u64> {
        self.attempts
            .get(&id)
            .filter(|a| a.version == version)
            .map(|a| a.ticket)
    }

    fn cancel(&mut self, id: NoteId, version: u64, ticket: u64) {
        if self.pending_for_edit(id, version) == Some(ticket) {
            self.attempts.remove(&id);
        }
    }

    fn propose(
        &mut self,
        id: NoteId,
        version: u64,
        ticket: u64,
        result: Result<Option<Suggestion>, String>,
    ) -> Result<Option<FilingReply>, String> {
        if self.pending_for_edit(id, version) != Some(ticket) {
            return Ok(None);
        }
        match result {
            Ok(Some(chosen)) => {
                let folder = chosen.folder.name.clone();
                self.attempts.get_mut(&id).unwrap().suggestion = Some(chosen.folder);
                Ok(Some(FilingReply::Suggestion {
                    folder,
                    ticket,
                    reason: chosen.reason,
                }))
            }
            other => {
                self.cancel(id, version, ticket);
                other.map(|_| {
                    Some(FilingReply::Message {
                        message: "没有匹配的目录，便签已保留在「收件箱」".into(),
                    })
                })
            }
        }
    }

    fn take_suggestion(&mut self, id: NoteId, version: u64, ticket: u64) -> Result<Folder, String> {
        if self.pending_for_edit(id, version) != Some(ticket) {
            return Err("这条归档建议已失效，请重新归档".into());
        }
        self.attempts
            .remove(&id)
            .and_then(|a| a.suggestion)
            .ok_or_else(|| "尚无归档建议".into())
    }

    pub fn manually_moved(&mut self, id: NoteId) {
        self.attempts.remove(&id);
    }
}

#[tauri::command]
pub fn read_filing(window: WebviewWindow) -> Result<FilingSettings, String> {
    if window.label() != windows::SETTINGS {
        return Err("请在设置中管理归档".into());
    }
    Ok(window.library(|data| FilingSettings {
        config: data.filing.config.clone(),
        load_error: data.filing.load_error.clone(),
    }))
}

#[tauri::command]
pub async fn save_filing(
    window: WebviewWindow,
    enabled: bool,
    endpoint: String,
    protocol: AiProtocol,
    model: String,
    custom_instructions: String,
) -> Result<Config, String> {
    if window.label() != windows::SETTINGS {
        return Err("请在设置中管理归档".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let config = Config {
            enabled,
            endpoint: if !enabled && endpoint.trim().is_empty() {
                String::new()
            } else {
                self::endpoint(&endpoint)?.into()
            },
            protocol,
            model: model_name(&model, protocol)?,
            custom_instructions: filing_preferences(&custom_instructions)?,
        };
        window.library(|data| {
            data.filing
                .save(config.clone())
                .map_err(|e| e.to_string())?;
            Ok(config)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn filing_key(
    window: WebviewWindow,
    endpoint: String,
    protocol: AiProtocol,
    action: KeyAction,
) -> Result<bool, String> {
    static KEY_EDITS: Semaphore = Semaphore::const_new(1);
    if window.label() != windows::SETTINGS {
        return Err("请在设置中管理密钥".into());
    }
    let url = protocol.service_url(&endpoint)?;
    let permit = if action == KeyAction::Check {
        None
    } else {
        Some(KEY_EDITS.acquire().await.map_err(|e| e.to_string())?)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let app = window.app_handle();
        let has_key = action
            .apply(&app.config().identifier, CredentialKind::Ai, url.as_str())
            .map_err(|e| e.to_string())?;
        if action != KeyAction::Check {
            app.library(|data| {
                let filing = &mut data.filing;
                if filing.config.service_url().as_deref() == Ok(url.as_str()) {
                    filing.attempts.clear();
                }
            });
        }
        Ok(has_key)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn test_filing_connection(
    window: WebviewWindow,
    endpoint: String,
    protocol: AiProtocol,
    model: String,
) -> Result<(), String> {
    if window.label() != windows::SETTINGS {
        return Err("请在设置中管理归档".into());
    }
    let url = protocol.service_url(&endpoint)?;
    let model = model_name(&model, protocol)?;
    tauri::async_runtime::spawn_blocking(move || {
        let probe = request("This is a synthetic connection test.", &[], &model)?;
        query_model(protocol, &url, &probe, "", &[], |body| {
            Ok(crate::ai::provider::post(
                &window.app_handle().config().identifier,
                &url,
                body,
            ))
        })
        .map(|_| ())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

fn verify_saved_note(notes: &Notes, id: NoteId, version: u64) -> Result<(), String> {
    let text = notes
        .filing_text(id, version)
        .ok_or("请在「收件箱」中打开已保存的便签")?;
    if let Some(path) = notes.disk_path(id) {
        check_markdown(path, text).map_err(|_| "原文件已更改或无法读取，请先检查文件再归档")?;
    }
    Ok(())
}

fn classify(
    app: &AppHandle,
    id: NoteId,
    version: u64,
    ticket: u64,
    config: &Config,
) -> Result<Option<Suggestion>, String> {
    let (folders, payload) = app.library(|data| {
        let folders = data.folders.filing_candidates();
        if folders.is_empty() {
            return Err("请在归档目录设置中勾选「允许 AI 自动归入此目录」".to_owned());
        }
        let text = data
            .notes
            .filing_text(id, version)
            .ok_or("请在「收件箱」中打开已保存的便签")?;
        let payload = request(text, &folders, &config.model).map_err(|e| e.to_string())?;
        Ok((folders, payload))
    })?;
    let url = config.service_url()?;
    query_model(
        config.protocol,
        &url,
        &payload,
        &config.custom_instructions,
        &folders,
        |payload| {
            app.library(|data| {
                if data.filing.pending_for_edit(id, version) != Some(ticket)
                    || data.folders.filing_candidates() != folders
                {
                    return Err("便签或归档设置已更改，请重新归档".into());
                }
                verify_saved_note(&data.notes, id, version)
            })?;
            Ok(crate::ai::provider::post(
                &app.config().identifier,
                &url,
                payload,
            ))
        },
    )
    .map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FilingReply {
    Setup,
    Message {
        message: String,
    },
    Suggestion {
        folder: String,
        ticket: u64,
        reason: Option<String>,
    },
}

#[tauri::command]
pub async fn cancel_filing(app: AppHandle, id: NoteId, version: u64, ticket: u64) {
    app.library(|data| data.filing.cancel(id, version, ticket));
}

#[tauri::command]
pub async fn file_note(
    app: AppHandle,
    id: NoteId,
    version: u64,
    started: Channel<u64>,
) -> Result<Option<FilingReply>, String> {
    static SLOTS: Semaphore = Semaphore::const_new(2);
    let _slot = SLOTS
        .try_acquire()
        .map_err(|_| "已有两份便签正在归档，请稍后重试")?;
    let Some((ticket, config)) = app.library(|data| {
        let filing = &mut data.filing;
        if !filing.config.enabled {
            return Ok(None);
        }
        let ticket = filing.begin(id, version).ok_or("此便签正在归档")?;
        Ok::<_, String>(Some((ticket, filing.config.clone())))
    })?
    else {
        return Ok(Some(FilingReply::Setup));
    };
    let handle = app.clone();
    let result = if started.send(ticket).is_ok() {
        tauri::async_runtime::spawn_blocking(move || {
            classify(&handle, id, version, ticket, &config)
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r)
    } else {
        Err("文档窗口已关闭".into())
    };
    app.library(|data| data.filing.propose(id, version, ticket, result))
}

fn apply_destination(
    notes: &mut Notes,
    id: NoteId,
    version: u64,
    chosen: &Folder,
    current: &Folder,
) -> Result<String, String> {
    if chosen != current
        || fs::canonicalize(&chosen.path).ok().as_ref() != Some(&chosen.path)
        || !chosen.path.is_dir()
    {
        return Err("归档目录已更改，请重新归档".into());
    }
    if notes.filing_text(id, version).is_none() {
        return Err("便签已被编辑或移动，请重新归档".into());
    }
    let moved = notes.move_to(id, Some(chosen))?;
    Ok(moved.warning.unwrap_or_else(|| {
        crate::i18n::t("已归档至「{folder}」").replace("{folder}", &chosen.name)
    }))
}

#[tauri::command]
pub async fn confirm_filing(
    app: AppHandle,
    id: NoteId,
    version: u64,
    ticket: u64,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let message = app.library(|data| {
            let chosen = data.filing.take_suggestion(id, version, ticket)?;
            apply_destination(
                &mut data.notes,
                id,
                version,
                &chosen,
                data.folders.destination(chosen.id)?,
            )
        })?;
        let _ = app.emit(crate::events::FILES_CHANGED, ());
        let _ = app.emit(events::NOTES_CHANGED, id);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || desktop::note_saved(&handle, id));
        Ok(message)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests;
