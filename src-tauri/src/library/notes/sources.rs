use super::*;

impl Notes {
    pub fn has_origin(&self, origin: NoteId) -> bool {
        self.by_origin.contains_key(&origin) || self.saved_sources.contains_key(&origin)
    }

    pub fn origin_for_host(&self, host: HostId) -> Option<NoteId> {
        self.source_hosts.get(&host).copied()
    }

    pub(super) fn remove_origin_member(&mut self, origin: NoteId, key: (u64, NoteId)) {
        if let Some(members) = self.by_origin.get_mut(&origin) {
            members.remove(&key);
            if members.is_empty() {
                self.by_origin.remove(&origin);
            }
        }
    }

    pub(super) fn origins(&self) -> BTreeSet<NoteId> {
        self.saved_sources
            .keys()
            .copied()
            .chain(self.by_origin.keys().copied())
            .collect()
    }

    pub fn needs_identity(&self, host: HostId) -> bool {
        self.source_hosts
            .get(&host)
            .is_some_and(|origin| !self.bindings.contains_key(origin))
    }

    pub fn hosts_needing_identity(&self) -> Vec<HostId> {
        self.source_hosts
            .iter()
            .filter(|(_, origin)| !self.bindings.contains_key(origin))
            .map(|(&host, _)| host)
            .collect()
    }

    pub fn remember(&mut self, host: HostId, identity: WindowIdentity) -> Result<(), String> {
        let Some(&origin) = self.source_hosts.get(&host) else {
            return Ok(());
        };
        if self.bindings.get(&origin) == Some(&identity) {
            return Ok(());
        }
        let mut bindings = self.bindings.clone();
        let origins = self.origins();
        bindings.retain(|key, _| origins.contains(key));
        bindings.insert(origin, identity);
        write_json(&self.folder.join("window-bindings.json"), &bindings)
            .map_err(|e| e.to_string())?;
        self.bindings = bindings;
        Ok(())
    }

    fn binding_title<'a>(&'a self, key: &NoteId, identity: &'a WindowIdentity) -> Option<&'a str> {
        identity
            .title
            .as_deref()
            .or_else(|| {
                let source = self.saved_sources.get(key).or_else(|| {
                    let (_, id) = self.by_origin.get(key)?.last()?;
                    Some(&self.records.get(id)?.note.source)
                })?;
                let (_, title) = source.split_once(" · ")?;
                Some(title)
            })
            .filter(|title| {
                !title.trim().is_empty() && !matches!(*title, "未命名窗口" | "未指定窗口")
            })
    }

    pub fn pending_bindings(&self) -> BTreeMap<NoteId, WindowIdentity> {
        let origins = self.origins();
        let live: BTreeSet<_> = self.source_hosts.values().copied().collect();
        let mut documents = HashMap::new();
        let mut titles = HashMap::new();
        for (key, identity) in &self.bindings {
            if !origins.contains(key) {
                continue;
            }
            if let Some(doc) = &identity.document {
                *documents.entry((&identity.app, doc)).or_insert(0) += 1;
            }
            if let Some(title) = self.binding_title(key, identity) {
                *titles.entry((&identity.app, title)).or_insert(0) += 1;
            }
        }
        self.bindings
            .iter()
            .filter(|(key, _)| origins.contains(key) && !live.contains(key))
            .filter_map(|(key, original)| {
                let mut identity = original.clone();
                identity.title = self
                    .binding_title(key, original)
                    .filter(|title| {
                        original.document.is_none()
                            && !original.ambiguous
                            && original.instance.is_some()
                            && titles.get(&(&original.app, *title)) == Some(&1)
                    })
                    .map(str::to_owned);
                if original.ambiguous
                    || original
                        .document
                        .as_ref()
                        .is_some_and(|doc| documents[&(&original.app, doc)] != 1)
                {
                    identity.document = None;
                }
                (identity.session.is_some()
                    || identity.document.is_some()
                    || identity.title.is_some())
                .then_some((*key, identity))
            })
            .collect()
    }

    pub fn restore(&mut self, origin: NoteId, host: HostId, identity: &WindowIdentity) -> bool {
        let Some(wanted) = self.bindings.get(&origin) else {
            return false;
        };
        if !self.has_origin(origin)
            || self.source_hosts.contains_key(&host)
            || self.source_hosts.values().any(|&value| value == origin)
            || wanted.app != identity.app
        {
            return false;
        }
        let exact = wanted.session.is_some()
            && wanted.session == identity.session
            && (wanted.document.is_none() || wanted.document == identity.document);
        let same_document = !wanted.ambiguous
            && !identity.ambiguous
            && wanted.document.is_some()
            && wanted.document == identity.document
            && !self.bindings.iter().any(|(other, value)| {
                *other != origin
                    && value.app == wanted.app
                    && value.document == wanted.document
                    && (self.saved_sources.contains_key(other)
                        || self.by_origin.contains_key(other))
            });
        let relaunched_title = || {
            !identity.ambiguous
                && identity.document.is_none()
                && identity.title.is_some()
                && identity.instance.is_some()
                && identity.instance != wanted.instance
                && self.pending_bindings().get(&origin).is_some_and(|pending| {
                    pending.title.is_some() && pending.title == identity.title
                })
        };
        if !exact && !same_document && !relaunched_title() {
            return false;
        }
        self.source_hosts.insert(host, origin);
        for (_, id) in self.by_origin.get(&origin).into_iter().flatten() {
            let entry = self.records.get_mut(id).expect("origin indexes its notes");
            entry.host = Some(host);
            entry.card.attached = true;
            self.by_host
                .entry(host)
                .or_default()
                .insert((entry.note.updated, entry.note.id));
        }
        true
    }

    pub fn live_source(&self, key: &str) -> Result<HostId, String> {
        let origin = key
            .strip_prefix("window/")
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or("找不到该应用窗口")?;
        self.source_hosts
            .iter()
            .find_map(|(&host, &value)| (value == origin).then_some(host))
            .ok_or_else(|| "窗口已丢失，请选择已打开的来源".into())
    }

    pub fn register_source(&mut self, host: HostId, source: String) -> Result<String, String> {
        if let Some(origin) = self.source_hosts.get(&host)
            && self.saved_sources.contains_key(origin)
        {
            return Ok(format!("window/{origin}"));
        }
        let origin = self.origin_for_host(host).unwrap_or(self.next_id);
        let mut sources = self.saved_sources.clone();
        let name = self
            .latest(host)
            .map_or(source, |id| self.records[&id].note.source.clone());
        sources.insert(origin, name);
        write_json(&self.sources_file, &sources).map_err(|error| error.to_string())?;
        self.saved_sources = sources;
        self.source_hosts.insert(host, origin);
        self.next_id = self.next_id.max(origin + 1);
        Ok(format!("window/{origin}"))
    }

    pub fn is_registered(&self, host: HostId) -> bool {
        self.source_hosts
            .get(&host)
            .is_some_and(|origin| self.saved_sources.contains_key(origin))
    }

    pub fn attach_to_host(
        &mut self,
        id: NoteId,
        host: HostId,
        source_name: String,
    ) -> Result<String, String> {
        let entry = self.records.get(&id).ok_or("找不到便签")?;
        if entry.host == Some(host) {
            return Ok(entry.source_key.clone());
        }

        let origin = self.origin_for_host(host).unwrap_or(self.next_id);
        let source = self.saved_sources.get(&origin).cloned().or_else(|| {
            self.latest(host)
                .map(|id| self.records[&id].note.source.clone())
        });
        let mut note = entry.note.clone();
        note.origin = Some(origin);
        note.source = source.unwrap_or(source_name);
        self.replace_association(note, Some(host))?;
        self.next_id = self.next_id.max(origin + 1);
        Ok(format!("window/{origin}"))
    }

    pub fn close_source(&mut self, key: &str) -> Result<(Option<HostId>, Vec<NoteId>), String> {
        let origin: NoteId = key
            .strip_prefix("window/")
            .and_then(|s| s.parse().ok())
            .ok_or("找不到应用窗口")?;
        if !self.saved_sources.contains_key(&origin) && !self.by_origin.contains_key(&origin) {
            return Err("找不到应用窗口".into());
        }
        let directory = self.folder.join("closing-sources");
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let marker = directory.join(origin.to_string());
        write_json(&marker, &origin).map_err(|e| e.to_string())?;
        Ok(self.complete_source_close(origin, &marker))
    }

    pub(super) fn complete_source_close(
        &mut self,
        origin: NoteId,
        marker: &Path,
    ) -> (Option<HostId>, Vec<NoteId>) {
        let host = self
            .source_hosts
            .iter()
            .find_map(|(&host, &key)| (key == origin).then_some(host));
        if let Some(host) = host {
            self.return_to_main(host);
        }
        let mut ids: Vec<_> = self
            .by_origin
            .get(&origin)
            .into_iter()
            .flatten()
            .map(|&(_, id)| id)
            .collect();
        ids.sort_unstable();
        self.saved_sources.remove(&origin);
        self.bindings.remove(&origin);
        let mut written = write_json(&self.sources_file, &self.saved_sources)
            .and_then(|_| write_json(&self.folder.join("window-bindings.json"), &self.bindings))
            .is_ok();
        for &id in &ids {
            let mut note = self.records[&id].note.clone();
            note.origin = None;
            note.source = "Jotiva".into();
            if note.version != 0 {
                written &= write_json(&self.folder.join(format!("{id}.json")), &note).is_ok();
            }
            self.insert(note, None);
        }
        if written {
            let _ = fs::remove_file(marker);
        }
        (host, ids)
    }

    pub fn detach(&mut self, id: NoteId) -> Result<(), String> {
        let mut note = self.note(id).ok_or("找不到便签")?;
        let Some(origin) = note.origin else {
            return Ok(());
        };
        if self
            .by_origin
            .get(&origin)
            .is_some_and(|ids| ids.len() == 1)
            && self.saved_sources.contains_key(&origin)
        {
            self.close_source(&format!("window/{origin}"))?;
            return Ok(());
        }
        note.origin = None;
        note.source = "Jotiva".into();
        self.replace_association(note, None)
    }

    pub(super) fn replace_association(
        &mut self,
        note: Note,
        host: Option<HostId>,
    ) -> Result<(), String> {
        let id = note.id;
        if note.version != 0 {
            write_json(&self.folder.join(format!("{id}.json")), &note).map_err(|error| {
                crate::i18n::t("无法保存便签与窗口：{error}").replace("{error}", &error.to_string())
            })?;
        }
        if let Some(previous) = self.host(id) {
            let keys = self
                .by_host
                .get_mut(&previous)
                .expect("host indexes its notes");
            keys.remove(&(note.updated, id));
            if keys.is_empty() {
                self.by_host.remove(&previous);
                if !self.is_registered(previous) {
                    self.source_hosts.remove(&previous);
                }
            }
        }
        self.insert(note, host);
        Ok(())
    }

    pub fn new_at_source(&mut self, key: &str) -> Result<NoteId, String> {
        if let Some(origin) = key
            .strip_prefix("window/")
            .and_then(|id| id.parse::<NoteId>().ok())
            && let Some(source) = self.saved_sources.get(&origin)
        {
            let host = self
                .source_hosts
                .iter()
                .find_map(|(&host, &id)| (id == origin).then_some(host));
            return Ok(self.insert_draft(host, Some(origin), source.clone()));
        }
        let entry = self
            .records
            .values()
            .find(|entry| entry.source_key == key)
            .ok_or("找不到来源")?;
        Ok(self.insert_draft(entry.host, entry.note.origin, entry.note.source.clone()))
    }

    pub fn offline_origin(&self, id: NoteId) -> Option<NoteId> {
        let entry = self.records.get(&id)?;
        entry.note.origin.filter(|_| entry.host.is_none())
    }

    pub fn host(&self, id: NoteId) -> Option<HostId> {
        self.records.get(&id).and_then(|entry| entry.host)
    }

    pub fn latest(&self, host: HostId) -> Option<NoteId> {
        self.on_host(host).next()
    }

    pub fn on_host(&self, host: HostId) -> impl Iterator<Item = NoteId> + '_ {
        self.by_host
            .get(&host)
            .into_iter()
            .flatten()
            .rev()
            .map(|(_, id)| *id)
    }

    pub fn saved_on_host(&self, host: HostId) -> impl Iterator<Item = NoteId> + '_ {
        self.on_host(host)
            .filter(|id| self.records[id].note.version != 0)
    }

    pub fn attached_notes(&self) -> Vec<(HostId, NoteId)> {
        let mut ids: Vec<_> = self
            .by_host
            .keys()
            .flat_map(|&host| self.on_host(host).map(move |id| (host, id)))
            .collect();
        ids.sort_unstable_by_key(|&(_, id)| id);
        ids
    }

    pub fn return_to_main(&mut self, host: HostId) -> bool {
        let registered = self.source_hosts.remove(&host).is_some();
        let Some(keys) = self.by_host.remove(&host) else {
            return registered;
        };
        for (_, id) in keys {
            let entry = self
                .records
                .get_mut(&id)
                .expect("host index points to a note");
            entry.host = None;
            entry.card.attached = false;
        }
        true
    }

    pub fn sources(&self) -> Vec<SourceGroup> {
        let mut groups = BTreeMap::<String, BTreeMap<String, SourceWindow>>::new();
        let live_saved: BTreeSet<_> = self.source_hosts.values().copied().collect();
        let saved = self
            .saved_sources
            .iter()
            .map(|(id, source)| (format!("window/{id}"), source, live_saved.contains(id)));
        let observed = self
            .records
            .values()
            .filter(|entry| entry.note.version != 0 && entry.note.origin.is_some())
            .map(|entry| {
                (
                    entry.source_key.clone(),
                    &entry.note.source,
                    entry.host.is_some(),
                )
            });
        for (key, source, attached) in observed.chain(saved) {
            let (app, title) = source.split_once(" · ").unwrap_or((source, ""));
            groups
                .entry(app.into())
                .or_default()
                .entry(key.clone())
                .and_modify(|window| window.attached |= attached)
                .or_insert_with(|| SourceWindow {
                    key,
                    title: title.into(),
                    attached,
                });
        }
        groups
            .into_iter()
            .map(|(app, entries)| {
                let mut windows: Vec<_> = entries.into_values().collect();
                windows.sort_unstable_by(|left, right| {
                    left.title.cmp(&right.title).then(left.key.cmp(&right.key))
                });
                SourceGroup { app, windows }
            })
            .collect()
    }
}
