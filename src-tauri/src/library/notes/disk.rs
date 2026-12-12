use super::record::{file_stamp, read_markdown};
use super::*;

impl Notes {
    pub fn open_file(&mut self, path: &Path) -> Result<NoteId, String> {
        let path = fs::canonicalize(path).map_err(|error| format!("无法打开文档：{error}"))?;
        if !crate::library::workspace::is_document(&path) || !path.is_file() {
            return Err("请选择 .md、.markdown 或 .txt 文件".into());
        }
        let stamp = file_stamp(&path);
        let markdown = read_markdown(&path)
            .map_err(|error| format!("无法读取 {}：{error}", path.display()))?;
        if let Some(&id) = self.by_path.get(&path) {
            if self.unavailable.contains_key(&id) || self.records[&id].note.markdown != markdown {
                self.update_from_disk(id, markdown)?;
            }
            self.remember_file(id, stamp);
            return Ok(id);
        }
        let id = self.next_id;
        let in_inbox = path.parent() == Some(self.inbox_directory().as_path());
        let note = Note {
            id,
            source: "Jotiva".into(),
            markdown,
            version: 1,
            updated: timestamp(),
            origin: None,
            location: in_inbox.then(|| NoteLocation {
                folder: None,
                path: path.clone(),
            }),
            name: in_inbox.then(|| file_stem(&path)).flatten(),
            file: (!in_inbox).then_some(path),
        };
        self.register_file(&note)
            .map_err(|error| error.to_string())?;
        self.next_id += 1;
        self.insert(note, None);
        self.remember_file(id, stamp);
        Ok(id)
    }

    pub(super) fn update_from_disk(&mut self, id: NoteId, markdown: String) -> Result<(), String> {
        let entry = &self.records[&id];
        let mut note = entry.note.clone();
        note.markdown = markdown;
        note.version += 1;
        // The note was edited outside Jotiva. Preserve its position in the Jotiva recency index.
        self.write_record(&note, true)
            .map_err(|error| error.to_string())?;
        self.insert(note, entry.host);
        Ok(())
    }

    pub fn refresh_from_disk(&mut self, id: NoteId) -> Result<(&Note, bool), String> {
        let path = self.records.get(&id).ok_or("找不到便签")?.note.disk_path();
        let Some(path) = path else {
            return Ok((&self.records[&id].note, false));
        };
        let stamp = file_stamp(path);
        let markdown = match read_markdown(path) {
            Ok(markdown) => markdown,
            Err(error) => {
                let message = format!("无法读取 {}：{error}", path.display());
                self.mark_unavailable(id);
                return Err(message);
            }
        };
        let changed =
            self.unavailable.contains_key(&id) || self.records[&id].note.markdown != markdown;
        if changed {
            self.update_from_disk(id, markdown)?;
        }
        self.remember_file(id, stamp);
        Ok((&self.records[&id].note, changed))
    }

    pub(super) fn remember_file(&mut self, id: NoteId, stamp: Option<u64>) {
        self.unavailable.remove(&id);
        if let Some(stamp) = stamp {
            self.observed_files.insert(id, stamp);
        } else {
            self.observed_files.remove(&id);
        }
    }

    fn mark_unavailable(&mut self, id: NoteId) {
        self.observed_files.remove(&id);
        if self.unavailable.get(&id) != Some(&true) {
            let note = &self.records[&id].note;
            let saved = note.markdown.is_empty() || self.write_record(note, false).is_ok();
            if saved {
                restore::invalidate(self.restore_cache.as_deref(), id);
            }
            self.unavailable.insert(id, saved);
        }
    }

    pub fn reconcile_if_due(&mut self) -> bool {
        if self
            .last_reconcile
            .is_some_and(|last| last.elapsed() < std::time::Duration::from_secs(2))
        {
            return false;
        }
        self.reconcile_disk()
    }

    pub fn reconcile_disk(&mut self) -> bool {
        let changed: Vec<_> = self
            .records
            .iter()
            .filter_map(|(&id, entry)| {
                let path = entry.note.disk_path()?;
                let stamp = file_stamp(path);
                (stamp.is_none() || stamp != self.observed_files.get(&id).copied()).then_some(id)
            })
            .collect();
        let mut updated = false;
        for id in changed {
            updated |= self.refresh_observed_revision(id);
        }
        self.last_reconcile = Some(Instant::now());
        updated
    }

    pub(crate) fn refresh_watched_file(&mut self, id: NoteId, path: &Path) -> bool {
        if self.disk_path(id) != Some(path) {
            return false;
        }
        if file_stamp(path).is_some_and(|stamp| self.observed_files.get(&id) == Some(&stamp)) {
            return false;
        }
        self.refresh_observed_revision(id)
    }

    fn refresh_observed_revision(&mut self, id: NoteId) -> bool {
        let was_unavailable = self.unavailable.contains_key(&id);
        match self.refresh_from_disk(id) {
            Ok((_, changed)) => changed,
            Err(_) => !was_unavailable && self.unavailable.contains_key(&id),
        }
    }

    pub fn recovery_notes(&self) -> Vec<RecoveryNote> {
        let legacy_inbox = self.folder.join("其他");
        self.recent
            .iter()
            .rev()
            .filter_map(|(_, id)| {
                if !self.unavailable.contains_key(id) {
                    return None;
                }
                let entry = &self.records[id];
                let path = entry.note.disk_path()?;
                let has_snapshot = !entry.note.markdown.is_empty();
                let matching_inbox_id =
                    if has_snapshot && path.parent() == Some(legacy_inbox.as_path()) {
                        path.file_name()
                            .and_then(|name| self.by_path.get(&self.inbox.join(name)))
                            .copied()
                            .filter(|other| {
                                !self.unavailable.contains_key(other)
                                    && self.records[other].note.markdown == entry.note.markdown
                            })
                    } else {
                        None
                    };
                Some(RecoveryNote {
                    id: *id,
                    title: entry.card.title.clone(),
                    path: path.to_owned(),
                    has_snapshot,
                    matching_inbox_id,
                })
            })
            .collect()
    }

    fn require_unavailable(&mut self, id: NoteId) -> Result<(), String> {
        let path = self.disk_path(id).ok_or("找不到待恢复的文档")?;
        if read_markdown(path).is_ok() {
            let _ = self.refresh_from_disk(id);
            return Err("原文档已可以读取".into());
        }
        self.mark_unavailable(id);
        Ok(())
    }

    pub fn locate_recovery(&mut self, id: NoteId, path: &Path) -> Result<(), String> {
        self.require_unavailable(id)?;
        let mut note = self.records[&id].note.clone();
        let path = path.canonicalize().map_err(|error| error.to_string())?;
        if !crate::library::workspace::is_document(&path) {
            return Err("请选择 .md、.markdown 或 .txt 文件".into());
        }
        if self.by_path.contains_key(&path) {
            return Err("所选文档已有记录，请打开现有文档或忘记旧记录".into());
        }
        let stamp = file_stamp(&path);
        note.markdown = read_markdown(&path).map_err(|error| error.to_string())?;
        if path.parent() == Some(self.inbox.as_path()) {
            note.name = file_stem(&path);
            note.file = None;
            note.location = Some(NoteLocation { folder: None, path });
        } else if let Some(location) = &mut note.location
            && location.path.parent() == path.parent()
        {
            note.name = file_stem(&path);
            location.path = path;
        } else {
            note.location = None;
            note.file = Some(path);
        }
        note.version += 1;
        self.write_record(&note, true)
            .map_err(|error| error.to_string())?;
        self.update_metadata(note);
        self.remember_file(id, stamp);
        Ok(())
    }

    pub fn restore_recovery(&mut self, id: NoteId) -> Result<NoteId, String> {
        self.require_unavailable(id)?;
        let entry = &self.records[&id];
        if entry.note.markdown.is_empty() {
            return Err("没有可恢复的正文副本".into());
        }
        let title = note_name(&entry.card.title).unwrap_or_else(|| "文档".into());
        let title = format!("{title} {}", crate::i18n::t("恢复副本"));
        self.create_named(title, entry.note.markdown.clone(), None)
    }

    pub fn forget_recovery(&mut self, id: NoteId) -> Result<(), String> {
        self.require_unavailable(id)?;
        check_directory(&self.folder).map_err(|error| error.to_string())?;
        let note = self.note(id).ok_or("找不到待恢复的文档")?;
        self.prepare_file_edits(&[note])
            .map_err(|error| error.to_string())?;
        write_json(&self.folder.join(".next-id"), &self.next_id)
            .and_then(|()| fs::remove_file(self.metadata_path(id)))
            .map_err(|error| error.to_string())?;
        self.forget(id);
        Ok(())
    }
}
