// A bounded history of unassociated external documents. Numbered records
// always win, including after a crash between publishing and compacting.
use super::record::{StoredNote, body_hash};
use super::*;
use std::collections::HashSet;

const INDEX: &str = "recent-files-v1.json";
const LIMIT: usize = 256;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecentFile {
    id: NoteId,
    path: PathBuf,
    version: u64,
    updated: u64,
    hash: u64,
}

impl RecentFile {
    fn snapshot(&self) -> StoredNote {
        StoredNote {
            note: Note {
                id: self.id,
                source: "Jotiva".into(),
                markdown: String::new(),
                version: self.version,
                updated: self.updated,
                name: None,
                origin: None,
                location: None,
                file: Some(self.path.clone()),
            },
            disk_hash: Some(self.hash),
        }
    }

    fn candidate(record: &StoredNote) -> Option<Self> {
        let note = &record.note;
        if note.origin.is_some()
            || note.location.is_some()
            || note.name.is_some()
            || note.source != "Jotiva"
            || !note.markdown.is_empty()
            || note.version == 0
        {
            return None;
        }
        let path = note.file.as_ref().filter(|path| path.is_absolute())?;
        Some(Self {
            id: note.id,
            path: path.clone(),
            version: note.version,
            updated: note.updated,
            hash: record.disk_hash?,
        })
    }
}

fn load(path: &Path) -> io::Result<Vec<RecentFile>> {
    let bytes = match Native::open_options(0).read(true).open(path) {
        Ok(mut file) => {
            use std::io::Read;
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)?;
            bytes
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let rows: Vec<RecentFile> = serde_json::from_slice(&bytes)?;
    let mut ids = HashSet::new();
    if rows
        .iter()
        .any(|row| !ids.insert(row.id) || row.id == NoteId::MAX || !row.path.is_absolute())
    {
        return Err(io::Error::other("外部文档索引无效"));
    }
    Ok(rows)
}

impl Notes {
    pub(super) fn restore_external_files(
        &mut self,
        numbered: &[(NoteId, PathBuf)],
        records: &mut Vec<StoredNote>,
        retired: &mut Vec<(NoteId, String)>,
    ) {
        let path = self.folder.join(INDEX);
        let Ok(mut recent) = load(&path) else {
            // Keep the original bytes for diagnosis and fall back to individual records.
            self.recent_files = None;
            return;
        };
        let ids: HashSet<_> = numbered.iter().map(|(id, _)| *id).collect();
        let previous = recent.len();
        for row in &recent {
            self.next_id = self.next_id.max(row.id + 1);
        }
        recent.retain(|row| !ids.contains(&row.id));
        // Validate independent records in parallel before committing a single index.
        let candidates = restore::batches(records, records.len() > LIMIT, |batch| {
            batch
                .iter()
                .filter_map(|record| {
                    let row = RecentFile::candidate(record)?;
                    let bytes = record.encoded_metadata().ok()?;
                    check_markdown(&self.metadata_path(row.id), &bytes).ok()?;
                    Some((row, bytes))
                })
                .collect()
        });
        if previous != recent.len() || !candidates.is_empty() {
            let mut merged = recent.clone();
            merged.extend(candidates.iter().map(|(row, _)| row.clone()));
            merged.sort_unstable_by_key(|row| std::cmp::Reverse((row.updated, row.id)));
            merged.truncate(LIMIT);
            // Reserve retired IDs and commit the index before removing only
            // byte-for-byte known metadata. Never remove text or unknown fields.
            if write_json(&self.folder.join(".next-id"), &self.next_id)
                .and_then(|()| write_json(&path, &merged))
                .is_ok()
            {
                // Only the bounded set still in the index can be opened under its
                // old ID. Reserve all other IDs above and retire their files later.
                let live: HashSet<_> = merged.iter().map(|row| row.id).collect();
                let mut indexed = HashSet::new();
                for (row, bytes) in candidates {
                    if !live.contains(&row.id) {
                        retired.push((row.id, bytes));
                    } else if remove_matching(&self.metadata_path(row.id), &bytes).is_err() {
                        continue;
                    } else {
                        restore::invalidate(self.restore_cache.as_deref(), row.id);
                    }
                    indexed.insert(row.id);
                }
                records.retain(|row| !indexed.contains(&row.note.id));
                let remaining: HashSet<_> = records.iter().map(|row| row.note.id).collect();
                merged.retain(|row| !remaining.contains(&row.id));
                recent = merged;
            }
        }
        records.extend(recent.iter().map(RecentFile::snapshot));
        self.recent_files = Some(recent);
    }

    pub(crate) fn remove_retired(&self, id: NoteId, expected: &str) -> io::Result<()> {
        if !self.records.contains_key(&id) {
            remove_matching(&self.metadata_path(id), expected)?;
            restore::invalidate(self.restore_cache.as_deref(), id);
        }
        Ok(())
    }

    pub(super) fn register_file(&mut self, note: &Note) -> io::Result<()> {
        let (Some(path), Some(rows)) = (&note.file, &self.recent_files) else {
            return self.write_record(note, true);
        };
        let mut next = Vec::with_capacity(LIMIT.min(rows.len() + 1));
        next.push(RecentFile {
            id: note.id,
            path: path.clone(),
            updated: note.updated,
            version: note.version,
            hash: body_hash(&note.markdown),
        });
        next.extend(rows.iter().take(LIMIT - 1).cloned());
        write_json(&self.folder.join(".next-id"), &(note.id + 1))?;
        write_json(&self.folder.join(INDEX), &next)?;
        self.recent_files = Some(next);
        Ok(())
    }

    // Native moves and trash use a rollback-capable batch of individual metadata
    // files. Convert just the affected entries before that transaction starts.
    pub(crate) fn prepare_file_edits(&mut self, notes: &[Note]) -> io::Result<()> {
        let Some(rows) = &self.recent_files else {
            return Ok(());
        };
        let mut ids = HashSet::new();
        for note in notes.iter().filter(|note| note.file.is_some()) {
            let path = self.metadata_path(note.id);
            if !path.try_exists()? {
                if let Some(row) = rows.iter().find(|row| row.id == note.id) {
                    crate::storage::write_atomic(
                        &path,
                        row.snapshot().encoded_metadata()?.as_bytes(),
                    )?;
                } else {
                    self.write_record(note, !self.unavailable.contains_key(&note.id))?;
                }
            }
            ids.insert(note.id);
        }
        if rows.iter().any(|row| ids.contains(&row.id)) {
            let remaining: Vec<_> = rows
                .iter()
                .filter(|row| !ids.contains(&row.id))
                .cloned()
                .collect();
            write_json(&self.folder.join(INDEX), &remaining)?;
            self.recent_files = Some(remaining);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_history_is_bounded_and_never_evicts_document_text() {
        let base = std::env::temp_dir().join(format!("jot-bounded-{}", uuid::Uuid::new_v4()));
        let root = base.join("notes");
        let mut notes = Notes::load(root.clone()).unwrap();
        let draft = notes.new_note(None, "Jotiva".into());
        notes.save(draft, 0, "protected draft".into()).unwrap();
        let mut last = 0;
        for n in 0..LIMIT + 6 {
            let path = base.join(format!("{n}.md"));
            fs::write(&path, "external document").unwrap();
            last = notes.open_file(&path).unwrap();
        }
        let history = load(&root.join(INDEX)).unwrap();
        assert_eq!(history.len(), LIMIT);
        assert_eq!(history[0].id, last);
        assert!(!notes.metadata_path(last).exists());
        assert!(
            !fs::read_to_string(root.join(INDEX))
                .unwrap()
                .contains("external document")
        );
        let mut reopened = Notes::load(root).unwrap();
        assert_eq!(reopened.records.len(), LIMIT + 1);
        assert_eq!(reopened.note(draft).unwrap().markdown, "protected draft");
        assert_eq!(reopened.note(last).unwrap().markdown, "external document");
        assert_eq!(
            fs::read_to_string(base.join("0.md")).unwrap(),
            "external document"
        );
        assert!(reopened.open_file(&base.join("0.md")).unwrap() > last);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn damaged_index_falls_back_to_numbered_records_without_reusing_ids() {
        let base = std::env::temp_dir().join(format!("jot-index-{}", uuid::Uuid::new_v4()));
        let root = base.join("notes");
        let original = base.join("original.md");
        let second = base.join("second.md");
        let mut notes = Notes::load(root.clone()).unwrap();
        fs::write(&original, "original text").unwrap();
        let first = notes.open_file(&original).unwrap();
        drop(notes);
        fs::write(root.join(INDEX), b"interrupted").unwrap();
        fs::write(&second, "other text").unwrap();
        let mut notes = Notes::load(root.clone()).unwrap();
        let id = notes.open_file(&second).unwrap();
        assert!(id > first && notes.metadata_path(id).exists());
        assert_eq!(fs::read(root.join(INDEX)).unwrap(), b"interrupted");
        assert_eq!(fs::read_to_string(original).unwrap(), "original text");
        assert_eq!(
            Notes::load(root).unwrap().note(id).unwrap().markdown,
            "other text"
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn retired_metadata_requires_a_committed_index_and_an_exact_match() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("notes");
        let notes = Notes::load(root.clone()).unwrap();
        for id in 1..=LIMIT as u64 + 2 {
            let file = dir.path().join(format!("{id}.md"));
            fs::write(&file, "kept").unwrap();
            let note = Note {
                id,
                file: Some(file),
                source: "Jotiva".into(),
                name: None,
                location: None,
                origin: None,
                markdown: "kept".into(),
                version: 1,
                updated: id,
            };
            fs::write(
                notes.metadata_path(id),
                serde_json::to_vec(&note.record(true)).unwrap(),
            )
            .unwrap();
        }
        drop(notes);

        let (notes, work) = Notes::load_cached(root.clone(), None).unwrap();
        assert_eq!(work.retired.len(), 2);
        assert_eq!(load(&root.join(INDEX)).unwrap().len(), LIMIT);
        assert!(notes.metadata_path(1).exists());
        assert!(notes.metadata_path(2).exists());
        drop(notes);

        // Simulate an interruption after the index commit, then an external change
        // after a new cleanup pass has already selected its candidates.
        let (notes, work) = Notes::load_cached(root.clone(), None).unwrap();
        assert_eq!(work.retired.len(), 2);
        fs::write(notes.metadata_path(1), "edited metadata").unwrap();
        for (id, bytes) in work.retired {
            assert_eq!(notes.remove_retired(id, &bytes).is_ok(), id == 2);
        }
        assert_eq!(
            fs::read_to_string(notes.metadata_path(1)).unwrap(),
            "edited metadata"
        );
        assert!(!notes.metadata_path(2).exists());
        assert_eq!(fs::read_to_string(dir.path().join("2.md")).unwrap(), "kept");
        assert!(notes.next_id > LIMIT as u64 + 2);
    }

    #[test]
    fn migration_only_removes_known_metadata_and_respects_individual_edits() {
        let base = std::env::temp_dir().join(format!("jot-compact-{}", uuid::Uuid::new_v4()));
        let root = base.join("notes");
        let notes = Notes::load(root.clone()).unwrap();
        for id in 1..=4 {
            let path = base.canonicalize().unwrap().join(format!("{id}.md"));
            let note = Note {
                id,
                file: Some(path.clone()),
                source: "Jotiva".into(),
                name: None,
                location: None,
                origin: (id == 2).then_some(2),
                markdown: "keep me".into(),
                version: 1,
                updated: timestamp(),
            };
            if id != 3 {
                fs::write(path, &note.markdown).unwrap();
            }
            notes.write_record(&note, id != 3).unwrap();
            if id == 4 {
                let mut unknown = serde_json::to_value(note.record(true)).unwrap();
                unknown["future"] = true.into();
                write_json(&notes.metadata_path(id), &unknown).unwrap();
            }
        }
        let mut notes = Notes::load(root.clone()).unwrap();
        assert!(!notes.metadata_path(1).exists());
        for id in 2..=4 {
            assert!(notes.metadata_path(id).exists());
        }
        assert_eq!(notes.missing_file_snapshot(3).unwrap().markdown, "keep me");
        assert!(
            fs::read_to_string(notes.metadata_path(4))
                .unwrap()
                .contains("future")
        );
        notes.save(1, 1, "new body".into()).unwrap();
        let mut notes = Notes::load(root.clone()).unwrap();
        assert_eq!(notes.note(1).unwrap().markdown, "new body");
        assert_eq!(notes.note(1).unwrap().version, 2);
        notes.prepare_file_edits(&[notes.note(1).unwrap()]).unwrap();
        fs::remove_file(notes.metadata_path(1)).unwrap();
        assert!(Notes::load(root).unwrap().note(1).is_none());
        fs::remove_dir_all(base).unwrap();
    }
}
