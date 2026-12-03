use crate::ai::{
    local_filing::{self, Models},
    provider::{self, AiProtocol, PreviousCredential},
    tasks::filing::{FilingInput, Suggestion, query_model, request},
};
use crate::library::LibraryAccess;
use crate::net::endpoint;
use crate::platform::{CredentialError, FILING_KEY_ACCOUNT, KeyAction};
use std::{collections::HashMap, fs, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, ipc::Channel};
use tokio::sync::Semaphore;

use crate::{
    desktop, events,
    library::{
        folders::Folder,
        notes::{Note, NoteId, NoteLocation, Notes},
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
    #[serde(default)]
    mode: FilingMode,
    protocol: AiProtocol,
    profiles: Profiles,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum FilingMode {
    #[default]
    Online,
    Local,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
struct Profiles {
    jev_system_one: Connection,
    open_ai_chat: Connection,
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            jev_system_one: Connection {
                model: default_model(),
                ..Connection::default()
            },
            open_ai_chat: Connection::default(),
        }
    }
}

impl Profiles {
    fn get(&self, protocol: AiProtocol) -> &Connection {
        match protocol {
            AiProtocol::JevSystemOne => &self.jev_system_one,
            AiProtocol::OpenAiChat => &self.open_ai_chat,
        }
    }

    fn get_mut(&mut self, protocol: AiProtocol) -> &mut Connection {
        match protocol {
            AiProtocol::JevSystemOne => &mut self.jev_system_one,
            AiProtocol::OpenAiChat => &mut self.open_ai_chat,
        }
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Connection {
    endpoint: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    custom_instructions: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    legacy: Option<LegacyConnection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    previous_key: Option<PreviousCredential>,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct LegacyConnection {
    exact_endpoint: bool,
}

impl Connection {
    fn previous_key(&self, protocol: AiProtocol) -> Option<PreviousCredential> {
        self.previous_key.clone().or_else(|| {
            let (address, untyped) = self.target(protocol, &self.endpoint).ok()?;
            Some(PreviousCredential { address, untyped })
        })
    }

    fn matching_legacy(&self, address: &str) -> Option<LegacyConnection> {
        self.legacy.filter(|_| {
            matches!((endpoint(&self.endpoint), endpoint(address)), (Ok(old), Ok(new)) if old == new)
        })
    }

    fn target(&self, protocol: AiProtocol, address: &str) -> Result<(String, bool), String> {
        let legacy = self.matching_legacy(address);
        let url = if legacy.is_some_and(|old| old.exact_endpoint) {
            endpoint(address)?.into()
        } else {
            protocol.service_url(address)?
        };
        Ok((url, legacy.is_some()))
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum LegacyAddressKind {
    Base,
    #[default]
    Endpoint,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum LegacyProtocol {
    OpenAiChat,
    JevSystemOne,
    JevSystemOneEndpoint,
    CustomEndpoint,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LegacyConfig {
    enabled: bool,
    endpoint: String,
    protocol: Option<LegacyProtocol>,
    #[serde(default)]
    address_kind: LegacyAddressKind,
    #[serde(default)]
    model: String,
    #[serde(default)]
    custom_instructions: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: FilingMode::Online,
            protocol: AiProtocol::JevSystemOne,
            profiles: Profiles::default(),
        }
    }
}

impl Config {
    fn load(bytes: &[u8]) -> io::Result<Self> {
        let value: serde_json::Value = serde_json::from_slice(bytes)?;
        let config = if value.get("profiles").is_some() {
            serde_json::from_value(value)?
        } else {
            let legacy: LegacyConfig = serde_json::from_value(value)?;
            let (protocol, exact_endpoint) = match legacy.protocol {
                Some(LegacyProtocol::OpenAiChat) => (AiProtocol::OpenAiChat, false),
                Some(LegacyProtocol::CustomEndpoint) => (AiProtocol::OpenAiChat, true),
                Some(LegacyProtocol::JevSystemOne) => (AiProtocol::JevSystemOne, false),
                Some(LegacyProtocol::JevSystemOneEndpoint) => (AiProtocol::JevSystemOne, true),
                None => (
                    AiProtocol::JevSystemOne,
                    matches!(legacy.address_kind, LegacyAddressKind::Endpoint),
                ),
            };
            let mut config = Self {
                enabled: legacy.enabled,
                protocol,
                ..Self::default()
            };
            *config.profiles.get_mut(protocol) = Connection {
                legacy: (!legacy.endpoint.trim().is_empty())
                    .then_some(LegacyConnection { exact_endpoint }),
                endpoint: legacy.endpoint,
                model: legacy.model,
                custom_instructions: legacy.custom_instructions,
                previous_key: None,
            };
            config
        };
        Ok(config)
    }

    fn active(&self) -> &Connection {
        self.profiles.get(self.protocol)
    }

    fn target(&self) -> Result<(String, bool), String> {
        self.active().target(self.protocol, &self.active().endpoint)
    }

    fn retain_legacy_connections(&mut self, saved: &Self) {
        for protocol in [AiProtocol::OpenAiChat, AiProtocol::JevSystemOne] {
            let profile = self.profiles.get_mut(protocol);
            let previous = saved.profiles.get(protocol);
            profile.legacy = previous.matching_legacy(&profile.endpoint);
            // Keep the old credential account even when the connection URL changes.
            profile.previous_key = previous.previous_key(protocol);
        }
    }

    fn validate(&mut self) -> Result<(), String> {
        for protocol in [AiProtocol::OpenAiChat, AiProtocol::JevSystemOne] {
            let required =
                self.enabled && self.mode == FilingMode::Online && protocol == self.protocol;
            let profile = self.profiles.get_mut(protocol);
            if required || !profile.endpoint.trim().is_empty() {
                profile.endpoint = endpoint(&profile.endpoint)?.into();
            } else {
                profile.endpoint.clear();
            }
            profile.model =
                if !required && !protocol.is_systemone() && profile.model.trim().is_empty() {
                    String::new()
                } else {
                    model_name(&profile.model, protocol)?
                };
            profile.custom_instructions = filing_preferences(&profile.custom_instructions)?;
        }
        Ok(())
    }
}

fn filing_preferences(text: &str) -> Result<String, String> {
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err("归档偏好仅支持纯文本".into());
    }
    Ok(text.trim().into())
}

fn model_name(value: &str, protocol: AiProtocol) -> Result<String, String> {
    let name = value.trim();
    if name.is_empty() {
        return if protocol.is_systemone() {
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
    configuration_unreadable: bool,
}

pub struct Filing {
    configuration_unreadable: bool,
    file: PathBuf,
    config: Config,
    sequence: u64,
    attempts: HashMap<NoteId, Attempt>,
}

struct Attempt {
    version: u64,
    ticket: u64,
    source: Option<NoteLocation>,
    suggestion: Option<Folder>,
}

impl Filing {
    pub(crate) fn local_enabled(&self) -> bool {
        self.config.enabled && self.config.mode == FilingMode::Local
    }

    pub fn load(file: PathBuf) -> Self {
        let read = fs::read(&file).and_then(|bytes| {
            let mut config = Config::load(&bytes)?;
            config.validate().map_err(io::Error::other)?;
            Ok(config)
        });
        let (config, configuration_unreadable) = match read {
            Ok(config) => (config, false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Config::default(), false),
            Err(_) => (Config::default(), true),
        };
        Self {
            file,
            config,
            configuration_unreadable,
            sequence: 0,
            attempts: HashMap::new(),
        }
    }

    fn save(&mut self, config: Config) -> io::Result<()> {
        write_json(&self.file, &config)?;
        self.config = config;
        self.configuration_unreadable = false;
        self.attempts.clear();
        Ok(())
    }

    fn begin(&mut self, id: NoteId, version: u64, source: Option<NoteLocation>) -> Option<u64> {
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
                source,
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

    fn source(
        &self,
        id: NoteId,
        version: u64,
        ticket: u64,
    ) -> Result<Option<&NoteLocation>, String> {
        self.attempts
            .get(&id)
            .filter(|attempt| attempt.version == version && attempt.ticket == ticket)
            .map(|attempt| attempt.source.as_ref())
            .ok_or_else(|| "归档建议已失效，请重试。".into())
    }

    fn propose(
        &mut self,
        id: NoteId,
        version: u64,
        ticket: u64,
        result: Result<Option<Suggestion>, String>,
    ) -> Result<Option<FilingReply>, String> {
        let Ok(source) = self.source(id, version, ticket) else {
            return Ok(None);
        };
        let current_folder = source.and_then(|location| location.folder);
        match result {
            Ok(Some(chosen)) if current_folder == Some(chosen.folder.id) => {
                self.cancel(id, version, ticket);
                Ok(Some(FilingReply::Message {
                    message: "AI 更推荐留在当前目录".into(),
                }))
            }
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
                        message: "未找到合适的归档目录。文档仍在原位置。".into(),
                    })
                })
            }
        }
    }

    fn take_suggestion(
        &mut self,
        id: NoteId,
        version: u64,
        ticket: u64,
    ) -> Result<(Option<NoteLocation>, Folder), String> {
        self.source(id, version, ticket)?;
        self.attempts
            .remove(&id)
            .and_then(|a| a.suggestion.map(|destination| (a.source, destination)))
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
        configuration_unreadable: data.filing.configuration_unreadable,
    }))
}

#[tauri::command]
pub async fn save_filing(window: WebviewWindow, config: Config) -> Result<Config, String> {
    if window.label() != windows::SETTINGS {
        return Err("请在设置中管理归档".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut config = config;
        config.validate()?;
        window.library(|data| {
            config.retain_legacy_connections(&data.filing.config);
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
    protocol: AiProtocol,
    action: KeyAction,
) -> Result<bool, String> {
    static KEY_EDITS: Semaphore = Semaphore::const_new(1);
    if window.label() != windows::SETTINGS {
        return Err("请在设置中管理密钥".into());
    }
    let permit = if action == KeyAction::Check {
        None
    } else {
        Some(KEY_EDITS.acquire().await.map_err(|e| e.to_string())?)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let app = window.app_handle();
        let previous = app.library(|data| {
            data.filing
                .config
                .profiles
                .get(protocol)
                .previous_key(protocol)
        });
        let service = &app.config().identifier;
        let accounts = protocol.key_accounts(previous.as_ref());
        let change = || -> Result<bool, CredentialError> {
            match action {
                KeyAction::Check => {
                    for (kind, account) in accounts {
                        if action.apply(service, kind, account)? {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                }
                KeyAction::Set => {
                    action.apply(service, protocol.credential_kind(), FILING_KEY_ACCOUNT)
                }
                KeyAction::Remove => {
                    for (kind, account) in accounts.rev() {
                        action.apply(service, kind, account)?;
                    }
                    Ok(false)
                }
            }
        };
        let has_key = change().map_err(|e| e.to_string())?;
        if action != KeyAction::Check {
            app.library(|data| {
                let filing = &mut data.filing;
                if filing.config.protocol == protocol {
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
    let model = model_name(&model, protocol)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (url, previous) = window.library(|data| {
            let profile = data.filing.config.profiles.get(protocol);
            let (url, _) = profile.target(protocol, &endpoint)?;
            Ok::<_, String>((url, profile.previous_key(protocol)))
        })?;
        let folders = [Folder {
            id: 1,
            name: "Connection tests".into(),
            description: "Synthetic documents used to check the filing connection".into(),
            path: PathBuf::new(),
            classify: true,
        }];
        let probe = request("This is a synthetic connection test.", &folders, &model)
            .map_err(|e| e.to_string())?;
        query_model(protocol, &url, &probe, "", &folders, |body| {
            Ok(provider::post(
                &window.app_handle().config().identifier,
                protocol,
                &url,
                previous.as_ref(),
                body,
            ))
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn filing_note_at<'a>(
    notes: &'a Notes,
    id: NoteId,
    version: u64,
    source: Option<&NoteLocation>,
) -> Result<&'a Note, String> {
    notes
        .filing_note(id, version)
        .filter(|note| note.location.as_ref() == source)
        .ok_or_else(|| "文档已被编辑或移动，请重新归档".into())
}

fn verify_saved_note(note: &Note) -> Result<(), String> {
    if let Some(path) = note.disk_path() {
        check_markdown(path, &note.markdown)
            .map_err(|_| "原文件已更改或无法读取，请先检查文件再归档")?;
    }
    Ok(())
}

enum ClassificationInput {
    Online(FilingInput),
    Local {
        text: String,
        title: String,
        original: Option<PathBuf>,
    },
}

fn classify(
    app: &AppHandle,
    id: NoteId,
    version: u64,
    ticket: u64,
    config: &Config,
) -> Result<Option<Suggestion>, String> {
    let connection = config.active();
    let Some((folders, input)) = app.library(|data| {
        let source = data.filing.source(id, version, ticket)?;
        let note = filing_note_at(&data.notes, id, version, source)?;
        let folders = data.folders.filing_candidates();
        if folders.is_empty() {
            return Err("请在归档目录设置中勾选「允许 AI 自动归入此目录」".to_owned());
        }
        let current_folder = source.and_then(|location| location.folder);
        if folders
            .iter()
            .all(|folder| Some(folder.id) == current_folder)
        {
            verify_saved_note(note)?;
            return Ok(None);
        }
        let text = &note.markdown;
        let input = if config.mode == FilingMode::Local {
            ClassificationInput::Local {
                text: text.trim().chars().take(6000).collect(),
                title: data.notes.title(id).unwrap_or_default().to_owned(),
                original: note.disk_path().map(PathBuf::from),
            }
        } else {
            ClassificationInput::Online(
                request(text, &folders, &connection.model).map_err(|e| e.to_string())?,
            )
        };
        Ok(Some((folders, input)))
    })?
    else {
        return Ok(None);
    };
    let verify = || {
        app.library(|data| {
            let source = data.filing.source(id, version, ticket)?;
            if data.folders.filing_candidates() != folders {
                return Err("便签或归档设置已更改，请重新归档".into());
            }
            verify_saved_note(filing_note_at(&data.notes, id, version, source)?)
        })
    };
    let payload = match input {
        ClassificationInput::Online(payload) => payload,
        ClassificationInput::Local {
            text,
            title,
            original,
        } => {
            verify()?;
            let request = local_filing::request(text, title, &folders, original.as_deref())?;
            let index = app.state::<Models>().suggest(&request)?;
            verify()?;
            return Ok(index
                .and_then(|index| folders.get(index).cloned())
                .map(|folder| Suggestion {
                    folder,
                    reason: None,
                }));
        }
    };
    let (url, _) = config.target()?;
    let previous = connection.previous_key(config.protocol);
    query_model(
        config.protocol,
        &url,
        &payload,
        &connection.custom_instructions,
        &folders,
        |payload| {
            verify()?;
            Ok(provider::post(
                &app.config().identifier,
                config.protocol,
                &url,
                previous.as_ref(),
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
    let model_installed = app.state::<Models>().installed();
    let Some((ticket, config)) = app.library(|data| {
        let filing = &mut data.filing;
        if !filing.config.enabled || (filing.local_enabled() && !model_installed) {
            return Ok(None);
        }
        let source = data
            .notes
            .filing_note(id, version)
            .ok_or("请打开已保存的收件箱或归档文档")?
            .location
            .clone();
        let ticket = filing.begin(id, version, source).ok_or("此便签正在归档")?;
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
    source: Option<&NoteLocation>,
    chosen: &Folder,
    current: &Folder,
) -> Result<String, String> {
    if chosen != current
        || fs::canonicalize(&chosen.path).ok().as_ref() != Some(&chosen.path)
        || !chosen.path.is_dir()
    {
        return Err("归档目录已更改，请重新归档".into());
    }
    filing_note_at(notes, id, version, source)?;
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
            let (source, chosen) = data.filing.take_suggestion(id, version, ticket)?;
            apply_destination(
                &mut data.notes,
                id,
                version,
                source.as_ref(),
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
