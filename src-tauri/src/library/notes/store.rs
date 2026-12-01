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
        matches!(note.disk_path()?.try_exists(), Ok(false)).then(|| note.clone())
    }

    pub fn filing_text(&self, id: NoteId, version: u64) -> Option<&str> {
        let note = &self.records.get(&id)?.note;
        if version == 0
            || note.version != version
            || note.file.is_some()
            || note.location.as_ref().and_then(|loc| loc.folder).is_some()
        {
            return None;
        }
        (!note.markdown.trim().is_empty()).then_some(&note.markdown)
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
        if title.is_some() {
            note.name = file_stem(&path);
        }
        note.location = Some(NoteLocation { folder: None, path });
        write_json(&self.metadata_path(note.id), note)?;
        // The persisted location is authoritative. Startup can remove this link if cleanup fails.
        let _ = fs::remove_file(stage);
        Ok(())
    }

    pub fn metadata_path(&self, id: NoteId) -> PathBuf {
        self.folder.join(format!("{id}.json"))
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
        if let Err(error) = write_json(&self.metadata_path(note.id), &note) {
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
        let markdown = fs::read_to_string(&path)
            .map_err(|error| format!("无法读取 {}：{error}", path.display()))?;
        if let Some(&id) = self.by_path.get(&path) {
            if self.records[&id].note.markdown != markdown {
                self.update_from_disk(id, markdown)?;
            }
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
        write_json(&self.folder.join(format!("{id}.json")), &note)
            .map_err(|error| error.to_string())?;
        self.next_id += 1;
        self.insert(note, None);
        Ok(id)
    }

    pub(super) fn update_from_disk(&mut self, id: NoteId, markdown: String) -> Result<(), String> {
        let entry = &self.records[&id];
        let mut note = entry.note.clone();
        note.markdown = markdown;
        note.version += 1;
        // The note was edited outside Jotiva. Preserve its position in the Jotiva recency index.
        write_json(&self.folder.join(format!("{id}.json")), &note)
            .map_err(|error| error.to_string())?;
        self.insert(note, entry.host);
        Ok(())
    }

    pub fn refresh_from_disk(&mut self, id: NoteId) -> Result<(&Note, bool), String> {
        let entry = self.records.get(&id).ok_or("找不到便签")?;
        if let Some(path) = entry.note.disk_path() {
            let markdown = fs::read_to_string(path)
                .map_err(|error| format!("无法读取 {}：{error}", path.display()))?;
            if entry.note.markdown != markdown {
                self.update_from_disk(id, markdown)?;
                return Ok((&self.records[&id].note, true));
            }
        }
        Ok((&self.records[&id].note, false))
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
        if let Err(error) = write_json(&self.folder.join(format!("{id}.json")), &note) {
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
        if let Err(error) = write_json(&self.metadata_path(id), &note) {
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
        self.insert(note, host);
        Ok(version)
    }
}
