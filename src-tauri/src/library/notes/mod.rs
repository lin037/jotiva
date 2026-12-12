use crate::platform::{Native, StorageBackend};
mod disk;
mod recent_files;
mod record;
mod restore;
#[cfg(test)]
mod search_bench;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs, io,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::storage::{
    check_directory, check_markdown, remove_matching, replace_markdown, write_json,
};

use super::folders::{Folder, FolderId};
use crate::host::WindowIdentity;

pub type NoteId = u64;
pub type HostId = u64;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: NoteId,
    pub source: String,
    pub markdown: String,
    pub version: u64,
    updated: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<NoteId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<NoteLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
}

impl Note {
    pub fn disk_path(&self) -> Option<&Path> {
        self.file
            .as_deref()
            .or_else(|| self.location.as_ref().map(|value| value.path.as_path()))
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub struct NoteLocation {
    pub folder: Option<FolderId>,
    pub path: PathBuf,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: NoteId,
    pub version: u64,
    pub title: String,
    pub excerpt: String,
    pub source: String,
    pub attached: bool,
    pub folder: Option<FolderId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archive_path: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
}

#[derive(Clone, Serialize)]
pub struct Page {
    pub items: Vec<Card>,
    pub more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryNote {
    pub id: NoteId,
    pub title: String,
    pub path: PathBuf,
    pub has_snapshot: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matching_inbox_id: Option<NoteId>,
}

#[derive(Default, Serialize)]
pub struct SearchPage {
    current: Vec<Card>,
    attached: Vec<Card>,
    documents: Vec<Card>,
    more: bool,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Scope {
    Folder { id: Option<FolderId> },
    Source { key: String },
    Host { id: HostId },
}

#[derive(Serialize)]
pub struct SourceGroup {
    app: String,
    windows: Vec<SourceWindow>,
}

#[derive(Serialize)]
pub struct SourceWindow {
    key: String,
    title: String,
    attached: bool,
}

#[derive(Serialize)]
pub struct MoveResult {
    pub path: Option<PathBuf>,
    pub warning: Option<String>,
}

struct Entry {
    note: Note,
    host: Option<HostId>,
    card: Card,
    searchable: String,
    source_key: String,
}

// Cards use plain text, retaining the status of a task without its Markdown syntax.
fn preview_prefix(line: &str) -> (&'static str, &str) {
    let Some((marker, rest)) = line.split_once(char::is_whitespace) else {
        return ("", line);
    };
    let rest = rest.trim_start();
    if marker.len() <= 6 && marker.bytes().all(|b| b == b'#') {
        return ("", rest);
    }
    if !matches!(marker, "-" | "*" | "+") {
        return ("", line);
    }
    for (token, checkbox) in [("[ ]", "☐ "), ("[x]", "☑ "), ("[X]", "☑ ")] {
        if let Some(label) = rest.strip_prefix(token)
            && (label.is_empty() || label.starts_with(char::is_whitespace))
        {
            return (checkbox, label.trim_start());
        }
    }
    ("• ", rest)
}

impl Entry {
    fn unindexed(mut note: Note, host: Option<HostId>) -> Self {
        let mut lines = note.markdown.lines().filter(|line| !line.trim().is_empty());
        let opening = lines.next().unwrap_or("");
        let first = opening.trim().trim_start_matches('#').trim();
        if note.file.is_none() && note.name.is_none() {
            note.name = note
                .location
                .as_ref()
                .filter(|location| location.folder.is_some())
                .and_then(|value| value.path.file_stem())
                .and_then(|name| name.to_str())
                .map(str::to_owned)
                .or_else(|| note_name(first));
        }
        let title = note
            .file
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .or(note.name.as_deref())
            .or_else(|| note.location.as_ref()?.path.file_stem()?.to_str())
            .unwrap_or("新便签");
        let stem = note
            .disk_path()
            .and_then(Path::file_stem)
            .and_then(|s| s.to_str())
            .unwrap_or(title);
        // A one-line quick capture often supplies its own filename. Its only
        // paragraph is still useful preview text, even when both strings match.
        let include_opening = first != stem
            || (!opening.trim_start().starts_with('#') && lines.clone().next().is_none());
        let preview = include_opening.then_some(opening).into_iter().chain(lines);
        let mut literal = note
            .disk_path()
            .and_then(Path::extension)
            .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
        let mut preview = preview.map(|line| {
            let text = line.trim();
            literal |= text.starts_with("```") || text.starts_with("~~~");
            let (prefix, body) = if literal || line.starts_with("    ") || line.starts_with('\t') {
                ("", text)
            } else {
                preview_prefix(text)
            };
            prefix.chars().chain(body.chars())
        });
        let mut excerpt: String = preview.next().into_iter().flatten().take(120).collect();
        let remaining = 120 - excerpt.chars().count();
        if remaining > 1
            && let Some(second) = preview.next()
        {
            excerpt.push('\n');
            excerpt.extend(second.take(remaining - 1));
        }
        let card = Card {
            id: note.id,
            version: note.version,
            title: title.chars().take(100).collect(),
            excerpt,
            source: note.source.clone(),
            attached: host.is_some(),
            file: note.file.clone(),
            archive_path: note.location.as_ref().map(|location| location.path.clone()),
            folder: note.location.as_ref().and_then(|location| location.folder),
        };
        let source_key = note.origin.map_or_else(
            || format!("label/{}", note.source),
            |id| format!("window/{id}"),
        );
        Self {
            note,
            host,
            card,
            searchable: String::new(),
            source_key,
        }
    }

    fn search_text(&self) -> String {
        let filename = self
            .note
            .disk_path()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .unwrap_or("");
        format!(
            "{} {} {} {}",
            self.card.title, filename, self.note.source, self.note.markdown
        )
        .to_lowercase()
    }

    fn matches(&self, scope: Option<&Scope>) -> bool {
        match scope {
            None => true,
            Some(Scope::Folder { id }) => self.note.file.is_none() && self.card.folder == *id,
            Some(Scope::Source { key }) => self.source_key == *key,
            Some(Scope::Host { id }) => self.host == Some(*id),
        }
    }
}

pub struct Notes {
    inbox: PathBuf,
    restore_cache: Option<PathBuf>,
    recent_files: Option<Vec<recent_files::RecentFile>>,
    folder: PathBuf,
    sources_file: PathBuf,
    saved_sources: BTreeMap<NoteId, String>,
    bindings: BTreeMap<NoteId, WindowIdentity>,
    source_hosts: HashMap<HostId, NoteId>,
    records: HashMap<NoteId, Entry>,
    by_path: BTreeMap<PathBuf, NoteId>,
    recent: BTreeSet<(u64, NoteId)>,
    by_host: HashMap<HostId, BTreeSet<(u64, NoteId)>>,
    by_origin: HashMap<NoteId, BTreeSet<(u64, NoteId)>>,
    next_id: NoteId,
    observed_files: HashMap<NoteId, u64>,
    unavailable: BTreeMap<NoteId, bool>,
    last_reconcile: Option<Instant>,
}

fn same_regular_file(left: &Path, right: &Path) -> io::Result<bool> {
    for path in [left, right] {
        match fs::symlink_metadata(path) {
            Ok(metadata) if metadata.is_file() => {}
            Ok(_) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        }
    }
    same_file::is_same_file(left, right)
}

pub fn file_stem(path: &Path) -> Option<String> {
    path.file_stem()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
}

fn note_name(line: &str) -> Option<String> {
    let name: String = line
        .chars()
        .take(40)
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | ':' | '\\') || Native::invalid_name_char(ch) {
                '-'
            } else {
                ch
            }
        })
        .collect();
    let name = name.trim_matches(['.', ' ']);
    if Native::reserved_name(name) {
        return Some(format!("_{name}"));
    }
    (!name.is_empty()).then(|| name.to_owned())
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock precedes Unix epoch")
        .as_millis() as u64
}

mod search;
mod sources;
mod store;
#[cfg(test)]
mod tests;
