use super::record::{StoredNote, body_hash, file_stamp, read_markdown};
use super::*;

impl Notes {
    #[cfg(test)]
    pub fn load(folder: PathBuf) -> io::Result<Self> {
        Self::load_cached(folder, None)
    }

    pub fn load_cached(folder: PathBuf, restore_cache: Option<PathBuf>) -> io::Result<Self> {
        fs::create_dir_all(&folder)?;
        if !fs::symlink_metadata(&folder)?.is_dir() {
            return Err(io::Error::other("便签存储目录已被替换"));
        }
        let folder = fs::canonicalize(folder)?;
        let inbox = folder.join("inbox");
        fs::create_dir_all(&inbox)?;
        check_directory(&inbox)?;
        let sources_file = folder.join("sources.json");
        let saved_sources: BTreeMap<NoteId, String> = match fs::read(&sources_file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error),
        };
        let next_id = saved_sources.last_key_value().map_or(1, |(id, _)| id + 1);
        let next_id = fs::read(folder.join(".next-id"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<NoteId>(&bytes).ok())
            .map_or(next_id, |saved| next_id.max(saved));
        let binding_file = folder.join("window-bindings.json");
        let bindings = match fs::read(&binding_file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error),
        };
        let mut notes = Self {
            inbox,
            restore_cache,
            folder,
            sources_file,
            saved_sources,
            bindings,
            source_hosts: HashMap::new(),
            records: HashMap::new(),
            by_path: BTreeMap::new(),
            recent: BTreeSet::new(),
            by_host: HashMap::new(),
            by_origin: HashMap::new(),
            next_id,
            observed_files: HashMap::new(),
            unavailable: BTreeMap::new(),
            last_reconcile: None,
        };
        let mut stages = Vec::new();
        let mut records = Vec::new();
        for item in fs::read_dir(&notes.folder)? {
            let path = item?.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if let Some(id) = name
                .strip_prefix('.')
                .and_then(|s| s.strip_suffix(".inbox"))
                .and_then(|s| s.parse::<NoteId>().ok())
            {
                if name == format!(".{id}.inbox") {
                    stages.push((id, path));
                }
                continue;
            }
            let Some(id) = name
                .strip_suffix(".json")
                .and_then(|s| s.parse::<NoteId>().ok())
            else {
                continue;
            };
            let Some(next_id) = id.checked_add(1) else {
                continue;
            };
            notes.next_id = notes.next_id.max(next_id);
            if name == format!("{id}.json") {
                records.push((id, path));
            } else {
                eprintln!("无法读取便签记录 {}，已保留原文件", path.display());
            }
        }
        notes.restore_cache = notes
            .restore_cache
            .as_deref()
            .and_then(|dir| restore::directory(dir, records.len()));
        let restored = restore::read(&records, notes.restore_cache.as_deref());
        let restored = notes.hydrate_records(restored);
        notes.restore_notes(restored)?;
        // A crash after committing metadata may leave our staging hard link.
        for (id, stage) in stages {
            if let Some(path) = notes.records.get(&id).and_then(|e| e.note.disk_path())
                && same_regular_file(path, &stage)?
            {
                fs::remove_file(stage)?;
            }
        }
        // A close can span several note records. Its marker is authoritative until
        // every index and note was written, including when Jotiva stopped mid-close.
        let closures = notes.folder.join("closing-sources");
        if closures.is_dir() {
            for item in fs::read_dir(&closures)? {
                let path = item?.path();
                if let Some(origin) = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.parse().ok())
                {
                    notes.complete_source_close(origin, &path);
                    notes.next_id = notes.next_id.max(origin + 1);
                }
            }
        }
        let origins = notes.origins();
        notes.bindings.retain(|origin, _| origins.contains(origin));
        Ok(notes)
    }

    fn hydrate_records(&mut self, mut records: Vec<StoredNote>) -> Vec<Note> {
        self.relink_legacy_inbox(&mut records);
        let files = restore::batches(&records, records.len() > 64, |batch| {
            batch
                .iter()
                .map(|record| {
                    record
                        .note
                        .disk_path()
                        .map(|path| (file_stamp(path), read_markdown(path)))
                })
                .collect()
        });
        let mut notes = Vec::with_capacity(records.len());
        for (
            StoredNote {
                mut note,
                disk_hash,
            },
            file,
        ) in records.into_iter().zip(files)
        {
            match file {
                Some((stamp, Ok(markdown))) => {
                    let changed = disk_hash.map_or_else(
                        || note.markdown != markdown,
                        |hash| hash != body_hash(&markdown),
                    );
                    note.markdown = markdown;
                    if changed {
                        note.version += 1;
                    }
                    // Only compact a legacy snapshot after checking that it matches the file.
                    // A differing legacy snapshot remains available if the file disappears.
                    let needs_write = if disk_hash.is_some() {
                        changed
                    } else {
                        !changed
                    };
                    if needs_write {
                        if let Err(error) = self.write_record(&note, true) {
                            eprintln!("无法更新便签 {} 的文档记录：{error}", note.id);
                        } else {
                            restore::invalidate(self.restore_cache.as_deref(), note.id);
                        }
                    }
                    if let Some(stamp) = stamp {
                        self.observed_files.insert(note.id, stamp);
                    }
                }
                Some((_, Err(_))) => {
                    // Legacy and previously retained recovery records still carry their text.
                    self.unavailable.insert(note.id, true);
                }
                None if note.version != 0 && !note.markdown.is_empty() => {
                    if let Err(error) = self.publish_inbox(&mut note) {
                        eprintln!("无法完成便签 {} 的首次保存：{error}", note.id);
                    }
                }
                None => {}
            }
            notes.push(note);
        }
        notes
    }

    pub(super) fn restore_notes(&mut self, notes: Vec<Note>) -> io::Result<()> {
        // Insertions retain directory order. Only search-text preparation is independent.
        let parallel = notes.len() >= 4
            && notes.iter().map(|note| note.markdown.len()).sum::<usize>() >= 4 * 1024 * 1024;
        let mut entries = Vec::new();
        for note in notes {
            self.next_id = self.next_id.max(note.id.max(note.origin.unwrap_or(0)) + 1);
            if parallel {
                entries.push(Entry::unindexed(note, None));
            } else {
                self.insert(note, None);
            }
        }
        let texts = restore::batches(&entries, parallel, |batch| {
            batch.iter().map(Entry::search_text).collect()
        });
        for (entry, text) in entries.into_iter().zip(texts) {
            self.index(entry, text);
        }
        Ok(())
    }

    fn relink_legacy_inbox(&self, notes: &mut [StoredNote]) {
        let mut paths = HashMap::<PathBuf, usize>::new();
        for path in notes.iter().filter_map(|record| record.note.disk_path()) {
            *paths.entry(path.to_owned()).or_default() += 1;
        }
        let legacy = self.folder.join("其他");
        for record in notes {
            let note = &mut record.note;
            let Some(location) = note.location.as_ref().filter(|loc| loc.folder.is_none()) else {
                continue;
            };
            let original = &location.path;
            if note.file.is_some()
                || original.parent() != Some(legacy.as_path())
                || note.markdown.trim().is_empty()
                || paths.get(original) != Some(&1)
                || !matches!(fs::symlink_metadata(original), Err(e) if e.kind() == io::ErrorKind::NotFound)
            {
                continue;
            }
            let Some(name) = original.file_name() else {
                continue;
            };
            let path = self.inbox.join(name);
            if paths.contains_key(&path) || check_markdown(&path, &note.markdown).is_err() {
                continue;
            }
            let mut relocated = note.clone();
            relocated.location = Some(NoteLocation {
                folder: None,
                path: path.clone(),
            });
            if self.write_record(&relocated, true).is_ok() {
                paths.insert(path, 1);
                restore::invalidate(self.restore_cache.as_deref(), note.id);
                record.disk_hash = Some(body_hash(&relocated.markdown));
                *note = relocated;
            }
        }
    }

    pub fn new_note(&mut self, host: Option<HostId>, source: String) -> NoteId {
        let origin = host.map(|host| self.origin_for_host(host).unwrap_or(self.next_id));
        let source = origin
            .and_then(|origin| self.saved_sources.get(&origin))
            .cloned()
            .unwrap_or(source);
        self.insert_draft(host, origin, source)
    }

    pub(super) fn insert_draft(
        &mut self,
        host: Option<HostId>,
        origin: Option<NoteId>,
        source: String,
    ) -> NoteId {
        let id = self.next_id;
        self.next_id += 1;
        self.insert(
            Note {
                id,
                source,
                markdown: String::new(),
                version: 0,
                updated: timestamp(),
                origin,
                name: None,
                location: None,
                file: None,
            },
            host,
        );
        id
    }

    pub fn note(&self, id: NoteId) -> Option<Note> {
        self.records.get(&id).map(|entry| entry.note.clone())
    }

    pub fn missing_file_snapshot(&self, id: NoteId) -> Option<Note> {
        let note = &self.records.get(&id)?.note;
        (self.unavailable.contains_key(&id) && !note.markdown.is_empty()).then(|| note.clone())
    }

    pub(crate) fn filing_note(&self, id: NoteId, version: u64) -> Result<&Note, &'static str> {
        let note = &self
            .records
            .get(&id)
            .filter(|entry| {
                version != 0 && entry.note.version == version && entry.note.file.is_none()
            })
            .ok_or("请打开「未归档」或归档目录中已保存的文档")?
            .note;
        if note.markdown.trim().is_empty() {
            return Err("请输入正文后再归档");
        }
        Ok(note)
    }

    pub fn disk_path(&self, id: NoteId) -> Option<&Path> {
        self.records.get(&id)?.note.disk_path()
    }

    pub fn title(&self, id: NoteId) -> Option<&str> {
        self.records.get(&id).map(|entry| entry.card.title.as_str())
    }

    pub fn discard_empty(&mut self, id: NoteId) -> bool {
        let Some(entry) = self.records.get(&id) else {
            return false;
        };
        if entry.note.version != 0 {
            return false;
        }
        self.forget(id);
        true
    }

    pub fn forget(&mut self, id: NoteId) {
        restore::invalidate(self.restore_cache.as_deref(), id);
        self.unavailable.remove(&id);
        self.observed_files.remove(&id);
        let entry = &self.records[&id];
        if let Some(path) = entry.note.disk_path() {
            self.by_path.remove(path);
        }
        let key = (entry.note.updated, id);
        self.recent.remove(&key);
        if let Some(host) = entry.host {
            let notes = self
                .by_host
                .get_mut(&host)
                .expect("note is indexed by its host");
            notes.remove(&key);
            if notes.is_empty() {
                self.by_host.remove(&host);
                if !self.is_registered(host) {
                    self.source_hosts.remove(&host);
                }
            }
        }
        if let Some(entry) = self.records.remove(&id)
            && let Some(origin) = entry.note.origin
        {
            self.remove_origin_member(origin, key);
        }
    }

    pub fn inbox_directory(&self) -> PathBuf {
        self.inbox.clone()
    }

    pub(super) fn publish_inbox(&self, note: &mut Note) -> io::Result<()> {
        let inbox = self.inbox_directory();
        check_directory(&inbox)?;
        let stage = self.folder.join(format!(".{}.inbox", note.id));
        let mut published = None;
        if stage.try_exists()? {
            for entry in fs::read_dir(&inbox)? {
                let entry = entry?;
                if same_regular_file(&entry.path(), &stage)? {
                    published = Some(entry.path());
                    break;
                }
            }
        }
        let first = note
            .markdown
            .lines()
            .find_map(|line| note_name(line.trim().trim_start_matches('#').trim()));
        let title = note.name.as_deref().or(first.as_deref());
        let path = if let Some(path) = published
            && check_markdown(&path, &note.markdown).is_ok()
        {
            path
        } else {
            // The old inode can have a new owner/content after interruption. Keep its visible file.
            if stage.try_exists()? {
                fs::remove_file(&stage)?;
            }
            crate::storage::create_markdown(&stage, &note.markdown)?;
            crate::storage::named_markdown_path(&inbox, title.unwrap_or("未命名"), |path| {
                fs::hard_link(&stage, path)
            })?
        };
        let original_name = note.name.clone();
        if title.is_some() {
            note.name = file_stem(&path);
        }
        note.location = Some(NoteLocation { folder: None, path });
        if let Err(error) = self.write_record(note, true) {
            note.location = None;
            note.name = original_name;
            return Err(error);
        }
        restore::invalidate(self.restore_cache.as_deref(), note.id);
        // The persisted location is authoritative. Startup can remove this link if cleanup fails.
        let _ = fs::remove_file(stage);
        Ok(())
    }

    pub fn metadata_path(&self, id: NoteId) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }

    pub(super) fn write_record(&self, note: &Note, body_on_disk: bool) -> io::Result<()> {
        write_json(&self.metadata_path(note.id), &note.record(body_on_disk))
    }

    pub(super) fn write_association(&self, note: &Note) -> io::Result<()> {
        let body_on_disk = !self.unavailable.contains_key(&note.id)
            && note.disk_path().is_some_and(|path| path.is_file());
        self.write_record(note, body_on_disk)
    }

    pub fn under(&self, path: &Path) -> Vec<Note> {
        self.by_path
            .range(path.to_owned()..)
            .take_while(|(file, _)| file.starts_with(path))
            .map(|(_, id)| self.records[id].note.clone())
            .collect()
    }

    pub fn update_metadata(&mut self, note: Note) {
        let host = self.host(note.id);
        self.insert(note, host);
    }

    pub fn duplicate(
        &mut self,
        id: NoteId,
        destination: Option<&Folder>,
    ) -> Result<NoteId, String> {
        let markdown = self.refresh_from_disk(id)?.0.markdown.clone();
        let title = format!("{} 副本", self.records[&id].card.title);
        self.create_named(title, markdown, destination)
    }

    pub(super) fn create_archive_file(
        &self,
        folder: Option<&Folder>,
        title: &str,
        markdown: &str,
    ) -> Result<NoteLocation, String> {
        let inbox = self.inbox_directory();
        let directory = folder.map_or(inbox.as_path(), |f| f.path.as_path());
        check_directory(directory).map_err(|e| e.to_string())?;
        let path = crate::storage::create_named_markdown(directory, title, markdown)?;
        Ok(NoteLocation {
            folder: folder.map(|f| f.id),
            path,
        })
    }

    pub fn create_named(
        &mut self,
        title: String,
        markdown: String,
        destination: Option<&Folder>,
    ) -> Result<NoteId, String> {
        let location = self.create_archive_file(destination, &title, &markdown)?;
        let id = self.next_id;
        let copy = Note {
            id,
            name: file_stem(&location.path),
            source: "Jotiva".into(),
            origin: None,
            location: Some(location),
            file: None,
            version: 1,
            updated: timestamp(),
            markdown,
        };
        self.commit_archive(copy, None)?;
        self.next_id += 1;
        Ok(id)
    }

    pub fn create_window_note(
        &mut self,
        host: Option<HostId>,
        source: String,
    ) -> Result<NoteId, String> {
        let location = self.create_archive_file(None, "新便签", "")?;
        let id = self.new_note(host, source);
        let mut note = self.records[&id].note.clone();
        note.version = 1;
        note.location = Some(location);
        if let Err(error) = self.commit_archive(note, host) {
            self.forget(id);
            return Err(error);
        }
        Ok(id)
    }

    pub fn name_unfiled_draft(&mut self, mut note: Note, name: String) -> Result<(), String> {
        let inbox = self.inbox_directory();
        check_directory(&inbox).map_err(|e| e.to_string())?;
        let path = inbox.join(format!("{name}.md"));
        crate::storage::create_markdown(&path, &note.markdown).map_err(|e| e.to_string())?;
        let host = self.host(note.id);
        note.location = Some(NoteLocation { folder: None, path });
        note.name = Some(name);
        note.version = 1;
        self.commit_archive(note, host)
    }

    pub(super) fn commit_archive(
        &mut self,
        note: Note,
        host: Option<HostId>,
    ) -> Result<(), String> {
        if let Err(error) = self.write_record(&note, true) {
            let location = note
                .location
                .as_ref()
                .expect("new archive has a Markdown path");
            let _ = remove_matching(&location.path, &note.markdown);
            return Err(error.to_string());
        }
        self.insert(note, host);
        Ok(())
    }

    pub fn has_folder(&self, id: FolderId) -> bool {
        self.records
            .values()
            .any(|entry| entry.card.folder == Some(id))
    }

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
        self.write_record(&note, true)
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

    fn remember_file(&mut self, id: NoteId, stamp: Option<u64>) {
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
            let was_unavailable = self.unavailable.contains_key(&id);
            match self.refresh_from_disk(id) {
                Ok((_, changed)) => updated |= changed,
                Err(_) => updated |= !was_unavailable && self.unavailable.contains_key(&id),
            }
        }
        self.last_reconcile = Some(Instant::now());
        updated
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
        write_json(&self.folder.join(".next-id"), &self.next_id)
            .and_then(|()| fs::remove_file(self.metadata_path(id)))
            .map_err(|error| error.to_string())?;
        self.forget(id);
        Ok(())
    }

    pub fn move_to(&mut self, id: NoteId, folder: Option<&Folder>) -> Result<MoveResult, String> {
        check_directory(&self.folder).map_err(|e| e.to_string())?;
        let entry = self.records.get(&id).ok_or("找不到便签")?;
        if entry.note.file.is_some() {
            return Err("此文档在原路径编辑，请在 Finder 中管理文件位置".into());
        }
        if entry.note.version == 0 {
            return Err("请先输入并保存正文".into());
        }
        let previous = entry.note.location.clone();
        if previous.as_ref().and_then(|location| location.folder) == folder.map(|folder| folder.id)
        {
            return Ok(MoveResult {
                path: previous.map(|location| location.path),
                warning: None,
            });
        }
        let mut note = entry.note.clone();
        let host = entry.host;
        if let Some(location) = &previous {
            if let Some(parent) = location.path.parent() {
                check_directory(parent).map_err(|e| e.to_string())?;
            }
            check_markdown(&location.path, &note.markdown)
                .map_err(|error| format!("无法移动原文件：{error}"))?;
        }
        let location = self.create_archive_file(folder, &entry.card.title, &note.markdown)?;
        note.name = file_stem(&location.path);
        note.location = Some(location);
        if let Err(error) = self.write_record(&note, true) {
            if let Some(location) = &note.location {
                let _ = remove_matching(&location.path, &note.markdown);
            }
            return Err(format!("无法记录新位置：{error}"));
        }
        let warning = previous.and_then(|location| {
            remove_matching(&location.path, &note.markdown)
                .err()
                .map(|error| {
                    format!(
                        "文档已保存到新位置，未能清理原路径 {}（{error}）",
                        location.path.display()
                    )
                })
        });
        let path = note.location.as_ref().map(|location| location.path.clone());
        self.insert(note, host);
        Ok(MoveResult { path, warning })
    }

    pub fn save(&mut self, id: NoteId, version: u64, markdown: String) -> Result<u64, String> {
        check_directory(&self.folder).map_err(|e| e.to_string())?;
        let entry = self.records.get(&id).ok_or("便签已关闭")?;
        if entry.note.file.is_none() && entry.card.folder.is_none() {
            check_directory(&self.inbox_directory()).map_err(|e| e.to_string())?;
        }
        if version != entry.note.version {
            return Err("此便签已在另一个编辑窗口更新".into());
        }
        let previous = &entry.note.markdown;
        let markdown = if entry.note.disk_path().is_some()
            && previous.contains("\r\n")
            && previous
                .split_inclusive('\n')
                .all(|line| !line.ends_with('\n') || line.ends_with("\r\n"))
        {
            markdown.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            markdown
        };
        if version != 0 && markdown == *previous {
            return Ok(version);
        }
        let old_key = (entry.note.updated, id);
        let host = entry.host;
        let mut note = entry.note.clone();
        note.markdown = markdown;
        if note.file.is_none() && note.name.is_none() {
            note.name = note
                .markdown
                .lines()
                .find_map(|line| note_name(line.trim().trim_start_matches('#').trim()));
        }
        note.version = version + 1;
        note.updated = timestamp();
        let previous_path = entry.note.disk_path();
        let first_title =
            entry.note.name.is_none() && note.name.is_some() && note.location.is_some();
        if let (Some(path), Some(title)) = (previous_path, note.name.as_deref())
            && first_title
        {
            check_markdown(path, previous).map_err(|e| e.to_string())?;
            let target = crate::storage::create_named_markdown(
                &self.inbox_directory(),
                title,
                &note.markdown,
            )?;
            note.name = file_stem(&target);
            note.location = Some(NoteLocation {
                folder: None,
                path: target,
            });
        } else if let Some(path) = previous_path {
            replace_markdown(path, previous, &note.markdown)
                .map_err(|error| format!("无法保存 Markdown：{error}"))?;
        }
        if let Err(error) = self.write_record(&note, note.disk_path().is_some()) {
            if let Some(path) = note.disk_path() {
                let rollback = if first_title {
                    remove_matching(path, &note.markdown)
                } else {
                    replace_markdown(path, &note.markdown, previous)
                };
                if let Err(restore) = rollback {
                    return Err(format!(
                        "记录更新失败（{error}），当前正文已写入 {}（{restore}）",
                        path.display()
                    ));
                }
            }
            return Err(error.to_string());
        }
        if note.disk_path().is_none() {
            self.publish_inbox(&mut note).map_err(|e| e.to_string())?;
        } else if first_title && let Some(path) = previous_path {
            // The new name and the new content have already committed.
            // Preserve the old file when the filesystem refuses to remove it.
            let _ = remove_matching(path, previous);
        }
        self.recent.remove(&old_key);
        if let Some(host) = host {
            self.by_host
                .get_mut(&host)
                .expect("note is indexed by its host")
                .remove(&old_key);
        }
        let version = note.version;
        let stamp = note.disk_path().and_then(file_stamp);
        self.insert(note, host);
        self.remember_file(id, stamp);
        Ok(version)
    }
}
