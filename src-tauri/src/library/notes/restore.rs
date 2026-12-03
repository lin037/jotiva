use crate::platform::{Native, StorageBackend};
// JSON records are authoritative. This disposable read cache amortizes the cost of
// opening many small files without changing the write, migration or recovery formats.
use super::{NoteId, record::StoredNote};
use crate::storage::{check_directory, write_atomic};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
};

type Record = (NoteId, PathBuf);
const PAGE: u64 = 128;
const MIN_RECORDS: usize = 256;
// A large document already reads sequentially. Reserve cache space for small-file I/O.
const PAGE_BYTES: u64 = 1024 * 1024;
const CACHE_BYTES: u64 = 64 * PAGE_BYTES;

fn regular_bytes(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = Native::open_options(0).read(true).open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(meta.len().try_into().ok()?).ok()?;
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn read_record((id, path): &Record) -> Option<StoredNote> {
    let note = regular_bytes(path, u64::MAX)
        .and_then(|bytes| serde_json::from_slice::<StoredNote>(&bytes).ok())
        .filter(|record| record.note.id == *id);
    if note.is_none() {
        eprintln!("无法读取便签记录 {}，已保留原文件", path.display());
    }
    note
}

fn read_files(records: &[&Record]) -> Vec<StoredNote> {
    batches(records, records.len() > 64, |part| {
        part.iter().filter_map(|r| read_record(r)).collect()
    })
}

pub(super) fn batches<T: Sync, R: Send>(
    records: &[T],
    parallel: bool,
    read: impl Fn(&[T]) -> Vec<R> + Sync,
) -> Vec<R> {
    if !parallel || records.len() < 2 {
        return read(records);
    }
    let read = &read;
    let readers = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    if readers == 1 {
        return read(records);
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = records
            .chunks(records.len().div_ceil(readers))
            .map(|part| {
                (
                    part,
                    std::thread::Builder::new().spawn_scoped(scope, move || read(part)),
                )
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|(part, worker)| {
                worker.map_or_else(
                    |_| read(part),
                    |w| w.join().expect("note restoration worker panicked"),
                )
            })
            .collect()
    })
}

fn fingerprint(records: &[&Record]) -> Option<(DefaultHasher, u64)> {
    let mut hash = DefaultHasher::new();
    let mut size = 0u64;
    for (id, path) in records {
        id.hash(&mut hash);
        let (len, revision) = Native::file_revision(path)?;
        (len, revision).hash(&mut hash);
        size = size.checked_add(len)?;
        if size > PAGE_BYTES {
            return None;
        }
    }
    Some((hash, size))
}

fn cached(path: &Path, mut hash: DefaultHasher, records: &[&Record]) -> Option<Vec<StoredNote>> {
    let bytes = regular_bytes(path, PAGE_BYTES + 8)?;
    let (digest, json) = bytes.split_at_checked(8)?;
    hash.write(json);
    if digest != hash.finish().to_le_bytes() {
        return None;
    }
    let notes: Vec<StoredNote> = serde_json::from_slice(json).ok()?;
    (notes.len() == records.len() && notes.iter().zip(records).all(|(n, r)| n.note.id == r.0))
        .then_some(notes)
}

fn page_path(dir: &Path, page: u64) -> PathBuf {
    dir.join(format!("{page}.pack"))
}

pub(super) fn invalidate(dir: Option<&Path>, id: NoteId) {
    if let Some(dir) = dir.filter(|dir| check_directory(dir).is_ok()) {
        let _ = fs::remove_file(page_path(dir, id / PAGE));
    }
}

pub(super) fn directory(dir: &Path, records: usize) -> Option<PathBuf> {
    if records < MIN_RECORDS && !dir.is_dir() {
        return None;
    }
    let parent = dir.parent()?;
    fs::create_dir_all(parent).ok()?;
    let dir = fs::canonicalize(parent).ok()?.join(dir.file_name()?);
    fs::create_dir_all(&dir).ok()?;
    check_directory(&dir).ok()?;
    Some(dir)
}

pub(super) fn read(records: &[Record], dir: Option<&Path>) -> Vec<StoredNote> {
    let Some(dir) = dir else {
        return read_files(&records.iter().collect::<Vec<_>>());
    };
    let mut pages = BTreeMap::<u64, Vec<&Record>>::new();
    for record in records {
        pages.entry(record.0 / PAGE).or_default().push(record);
    }
    // Prune pages after out-of-process removal, even when the library becomes empty.
    if let Ok(files) = fs::read_dir(dir) {
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_some_and(|ext| ext == "pack")
                && path
                    .file_stem()
                    .and_then(|stem| stem.to_str()?.parse::<u64>().ok())
                    .is_some_and(|p| !pages.contains_key(&p))
            {
                let _ = fs::remove_file(path);
            }
        }
    }
    let mut remaining = CACHE_BYTES;
    let mut loaded = HashMap::with_capacity(records.len());
    for (page, mut group) in pages {
        group.sort_unstable_by_key(|r| r.0);
        let path = page_path(dir, page);
        let signature = (remaining > 0 && group.len() > 1)
            .then(|| fingerprint(&group))
            .flatten()
            .filter(|(_, len)| *len <= remaining);
        if let Some((hash, len)) = &signature {
            remaining -= len;
            if let Some(notes) = cached(&path, hash.clone(), &group) {
                loaded.extend(notes.into_iter().map(|n| (n.note.id, n)));
                continue;
            }
        }
        let notes = read_files(&group);
        // Only publish a complete, stable page; the files may have changed during the read.
        if let Some((mut hash, _)) = signature
            && notes.len() == group.len()
            && fingerprint(&group).is_some_and(|(after, _)| after.finish() == hash.finish())
            && let Ok(json) = serde_json::to_vec(&notes)
            && json.len() as u64 <= PAGE_BYTES
        {
            hash.write(&json);
            let mut bytes = Vec::with_capacity(8 + json.len());
            bytes.extend(hash.finish().to_le_bytes());
            bytes.extend(json);
            let _ = write_atomic(&path, &bytes);
        } else {
            let _ = fs::remove_file(&path);
        }
        loaded.extend(notes.into_iter().map(|n| (n.note.id, n)));
    }
    // Legacy migration and duplicate-path resolution retain directory enumeration order.
    records
        .iter()
        .filter_map(|(id, _)| loaded.remove(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redirected_cache_directory_falls_back_to_the_json_record() {
        let root = std::env::temp_dir().join(format!("jot-cache-link-{}", uuid::Uuid::new_v4()));
        let outside = root.join("unrelated");
        fs::create_dir_all(&outside).unwrap();
        crate::platform::test_links::directory(&outside, root.join("cache")).unwrap();
        let dir = directory(&root.join("cache"), MIN_RECORDS);
        assert!(dir.is_none());
        let path = root.join("1.json");
        fs::write(
            &path,
            r#"{"id":1,"source":"Jotiva","markdown":"original","version":1,"updated":1}"#,
        )
        .unwrap();
        assert_eq!(
            read(&[(1, path)], dir.as_deref())[0].note.markdown,
            "original"
        );
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn packs_are_disposable_and_never_override_changed_or_missing_records() {
        let root = std::env::temp_dir().join(format!("jot-packed-notes-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&root).unwrap();
        let cache = directory(&root.join("cache"), MIN_RECORDS).unwrap();
        let fixture = |id, text| {
            serde_json::json!({
                "id":id, "source":"Jotiva", "markdown":text, "version":1, "updated":12
            })
        };
        let mut records: Vec<_> = (0..MIN_RECORDS as u64)
            .rev()
            .map(|id| {
                let path = root.join(format!("{id}.json"));
                fs::write(&path, fixture(id, "before").to_string()).unwrap();
                (id, path)
            })
            .collect();
        let first = read(&records, Some(&cache));
        assert!(
            first
                .iter()
                .map(|n| n.note.id)
                .eq(records.iter().map(|r| r.0))
        );
        let page = page_path(&cache, 0);
        let mut group: Vec<_> = records.iter().filter(|r| r.0 < PAGE).collect();
        group.sort_by_key(|r| r.0);
        let (key, _) = fingerprint(&group).unwrap();
        assert_eq!(cached(&page, key, &group).unwrap().len(), PAGE as usize);
        // An external in-place edit may preserve both length and modification time.
        let file = &group[0].1;
        let mtime = fs::metadata(file).unwrap().modified().unwrap();
        fs::write(file, fixture(0, "edited").to_string()).unwrap();
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(mtime)
            .unwrap();
        let (changed, _) = fingerprint(&group).unwrap();
        assert!(cached(&page, changed, &group).is_none());
        // Damage a cache page while leaving a syntactically valid JSON payload.
        let other = page_path(&cache, 1);
        let mut bytes = fs::read(&other).unwrap();
        let pos = bytes.windows(6).position(|s| s == b"before").unwrap();
        bytes[pos..pos + 6].copy_from_slice(b"forged");
        fs::write(other, bytes).unwrap();
        fs::remove_file(root.join("9.json")).unwrap();
        records.retain(|r| r.0 != 9);
        let restored = read(&records, Some(&cache));
        assert_eq!(restored.len(), MIN_RECORDS - 1);
        assert!(restored.iter().all(|n| n.note.id != 9
            && n.note.markdown == if n.note.id == 0 { "edited" } else { "before" }));
        invalidate(Some(&cache), 0);
        assert!(!page.exists());
        read(&[], Some(&cache));
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }
}
