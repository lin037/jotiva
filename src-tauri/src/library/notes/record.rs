use super::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
};

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct StoredNote {
    #[serde(flatten)]
    pub(super) note: Note,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) disk_hash: Option<u64>,
}

impl StoredNote {
    pub(super) fn encoded_metadata(&self) -> serde_json::Result<String> {
        let mut record = self.note.record(true);
        record.disk_hash = self.disk_hash;
        serde_json::to_string(&record)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NoteRecord<'a> {
    id: NoteId,
    source: &'a str,
    version: u64,
    updated: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<NoteId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    location: Option<&'a NoteLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<&'a Path>,
    #[serde(skip_serializing_if = "Option::is_none")]
    disk_hash: Option<u64>,
    // Older versions can still open these records and fetch the text from the file.
    markdown: &'a str,
}

impl Note {
    /// Markdown is inline only while awaiting publication or retained for recovery.
    pub(crate) fn record(&self, body_on_disk: bool) -> NoteRecord<'_> {
        NoteRecord {
            id: self.id,
            source: &self.source,
            version: self.version,
            updated: self.updated,
            name: self.name.as_deref(),
            origin: self.origin,
            location: self.location.as_ref(),
            file: self.file.as_deref(),
            disk_hash: body_on_disk.then(|| body_hash(&self.markdown)),
            markdown: if body_on_disk { "" } else { &self.markdown },
        }
    }
}

pub(super) fn body_hash(markdown: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    markdown.hash(&mut hash);
    hash.finish()
}

pub(super) fn file_stamp(path: &Path) -> Option<u64> {
    let revision = Native::file_revision(path)?;
    let mut hash = DefaultHasher::new();
    revision.hash(&mut hash);
    Some(hash.finish())
}

pub(super) fn read_markdown(path: &Path) -> io::Result<String> {
    let mut file = Native::open_options(0).read(true).open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("原路径不是普通文件"));
    }
    let mut content = String::new();
    file.read_to_string(&mut content)?;
    Ok(content)
}
