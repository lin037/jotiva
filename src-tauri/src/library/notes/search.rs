use super::*;

impl Notes {
    pub(super) fn insert(&mut self, note: Note, host: Option<HostId>) {
        let entry = Entry::unindexed(note, host);
        let text = entry.search_text();
        self.index(entry, text);
    }

    pub(super) fn index(&mut self, mut entry: Entry, text: String) {
        entry.searchable = text;
        let note = &entry.note;
        let host = entry.host;
        let key = (note.updated, note.id);
        self.recent.insert(key);
        if let Some(host) = host {
            self.by_host.entry(host).or_default().insert(key);
            if let Some(origin) = note.origin {
                self.source_hosts.insert(host, origin);
            }
        }
        let old_membership = self
            .records
            .get(&note.id)
            .and_then(|entry| entry.note.origin.map(|origin| (origin, entry.note.updated)));
        if old_membership != note.origin.map(|origin| (origin, note.updated)) {
            if let Some((origin, updated)) = old_membership {
                self.remove_origin_member(origin, (updated, note.id));
            }
            if let Some(origin) = note.origin {
                self.by_origin.entry(origin).or_default().insert(key);
            }
        }
        let previous_path = self
            .records
            .get(&note.id)
            .and_then(|entry| entry.note.disk_path());
        if previous_path != note.disk_path() {
            if let Some(previous) = previous_path {
                self.by_path.remove(previous);
            }
            if let Some(path) = note.disk_path() {
                self.by_path.insert(path.to_owned(), note.id);
            }
        }
        if self
            .records
            .get(&note.id)
            .is_some_and(|old| old.note.version != note.version)
        {
            restore::invalidate(self.restore_cache.as_deref(), note.id);
        }
        self.records.insert(note.id, entry);
    }

    pub fn card_at_path(&self, path: &Path) -> Option<&Card> {
        self.by_path
            .get(path)
            .and_then(|id| self.records.get(id))
            .map(|entry| &entry.card)
    }

    pub fn card(&self, id: NoteId) -> Option<Card> {
        self.card_matching(id, "")
    }

    pub(crate) fn card_matching(&self, id: NoteId, query: &str) -> Option<Card> {
        self.records
            .get(&id)
            .filter(|entry| entry.searchable.contains(query))
            .map(|entry| entry.card.clone())
    }

    pub fn list(&self, query: &str, offset: usize, scope: Option<&Scope>) -> Page {
        const LIMIT: usize = 40;
        let query = query.trim().to_lowercase();
        let keys = match scope {
            Some(Scope::Host { id }) => self.by_host.get(id),
            Some(Scope::Source { key }) => match key.strip_prefix("window/") {
                Some(id) => id
                    .parse()
                    .ok()
                    .and_then(|origin| self.by_origin.get(&origin)),
                None => Some(&self.recent),
            },
            _ => Some(&self.recent),
        };
        let mut matches = keys
            .into_iter()
            .flatten()
            .rev()
            .filter_map(|(_, id)| {
                let entry = &self.records[id];
                (entry.note.version != 0
                    && !self.unavailable.contains_key(id)
                    && entry.matches(scope)
                    && entry.searchable.contains(&query))
                .then_some(&entry.card)
            })
            .skip(offset);
        let items = matches.by_ref().take(LIMIT).cloned().collect();
        Page {
            items,
            more: matches.next().is_some(),
        }
    }

    pub fn search(&self, query: &str, host: Option<HostId>, page: usize) -> SearchPage {
        const LIMIT: usize = 12;
        let query = query.trim().to_lowercase();
        let mut result = SearchPage::default();
        let mut skip = page.saturating_mul(LIMIT);
        let mut taken = 0;
        let current = host
            .and_then(|id| self.by_host.get(&id))
            .map_or(0, BTreeSet::len);
        let attached: usize = self.by_host.values().map(BTreeSet::len).sum();
        // One stable order across batches lets a keyboard user walk every group exactly once.
        for (group, count) in [current, attached - current, self.recent.len() - attached]
            .into_iter()
            .enumerate()
        {
            if count == 0 {
                continue;
            }
            for (_, id) in self.recent.iter().rev() {
                let entry = &self.records[id];
                let destination = match entry.host {
                    Some(id) if Some(id) == host => 0,
                    Some(_) => 1,
                    None => 2,
                };
                if destination != group
                    || entry.note.version == 0
                    || self.unavailable.contains_key(id)
                    || !entry.searchable.contains(&query)
                {
                    continue;
                }
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if taken == LIMIT {
                    result.more = true;
                    return result;
                }
                match group {
                    0 => &mut result.current,
                    1 => &mut result.attached,
                    _ => &mut result.documents,
                }
                .push(entry.card.clone());
                taken += 1;
            }
        }
        result
    }
}
