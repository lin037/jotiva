use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};

use serde::Serialize;

use super::document_entry;

#[derive(Default)]
pub(super) struct SearchCatalog(Mutex<Option<DocumentFiles>>);

impl SearchCatalog {
    pub(super) fn files(&self, roots: Vec<PathBuf>, archives: Vec<PathBuf>) -> Arc<FileCatalog> {
        // Concurrent searches share a scan. The caller runs directory I/O off the library thread.
        let mut cached = self.0.lock().unwrap();
        if let Some(current) = cached
            .as_ref()
            .filter(|index| index.current(&roots, &archives))
        {
            return Arc::clone(&current.files);
        }
        let current = DocumentFiles::scan(roots, archives);
        let files = Arc::clone(&current.files);
        *cached = Some(current);
        files
    }
}

pub(super) type FileCatalog = Vec<(PathBuf, String)>;

struct DocumentFiles {
    roots: Vec<PathBuf>,
    archives: Vec<PathBuf>,
    directories: Vec<(PathBuf, Option<SystemTime>)>,
    files: Arc<FileCatalog>,
}

impl DocumentFiles {
    fn scan(roots: Vec<PathBuf>, archives: Vec<PathBuf>) -> Self {
        let mut files = Vec::new();
        let mut directories = Vec::new();
        let mut visited = HashSet::new();
        let mut dirs: Vec<_> = archives.iter().cloned().map(|path| (path, false)).collect();
        dirs.extend(roots.iter().cloned().map(|path| (path, true)));
        // Walk recursive roots first so overlapping archive directories need only one visit.
        while let Some((directory, recursive)) = dirs.pop() {
            if !visited.insert(directory.clone()) {
                continue;
            }
            let modified = directory_modified(&directory);
            let Ok(children) = fs::read_dir(&directory) else {
                directories.push((directory, None));
                continue;
            };
            let mut complete = modified;
            for child in children {
                let entry = match child.and_then(document_entry) {
                    Ok(Some(entry)) => entry,
                    Ok(None) => continue,
                    Err(_) => {
                        complete = None;
                        continue;
                    }
                };
                if entry.directory {
                    if recursive {
                        dirs.push((entry.path, true));
                    }
                } else {
                    files.push((entry.path, entry.name.to_lowercase()));
                }
            }
            directories.push((directory, complete));
        }
        files.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        Self {
            roots,
            archives,
            directories,
            files: Arc::new(files),
        }
    }

    fn current(&self, roots: &[PathBuf], archives: &[PathBuf]) -> bool {
        self.roots == roots
            && self.archives == archives
            && self
                .directories
                .iter()
                .all(|(path, modified)| modified.is_some() && directory_modified(path) == *modified)
    }
}

fn directory_modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .ok()
}

pub(super) fn search_file_page(
    files: &FileCatalog,
    query: &str,
    after: Option<&Path>,
    limit: usize,
    inbox: &Path,
    include: impl Fn(&Path, bool) -> bool,
) -> SearchFilePage {
    let query = query.trim().to_lowercase();
    let start = after.map_or(0, |after| {
        files.partition_point(|(path, _)| path.as_path() <= after)
    });
    let mut matches = files[start..].iter().filter_map(|(path, name)| {
        if !name.contains(&query) {
            return None;
        }
        let unfiled = path.parent() == Some(inbox);
        include(path, unfiled).then_some((path, unfiled))
    });
    let items = matches
        .by_ref()
        .take(limit.min(40))
        .map(|(path, unfiled)| SearchFile {
            path: path.clone(),
            unfiled,
        })
        .collect();
    SearchFilePage {
        items,
        more: matches.next().is_some(),
    }
}

#[derive(Serialize)]
struct SearchFile {
    path: PathBuf,
    unfiled: bool,
}

#[derive(Serialize)]
pub struct SearchFilePage {
    items: Vec<SearchFile>,
    more: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_unopened_files_across_overlapping_roots_and_shallow_archives() {
        let base = std::env::temp_dir().join(format!("jot-search-files-{}", std::process::id()));
        let root = base.join("project");
        let nested = root.join("sub");
        let archive = base.join("archive");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(archive.join("private")).unwrap();
        for i in 0..28 {
            fs::write(nested.join(format!("Match-{i}.txt")), "").unwrap();
        }
        fs::write(archive.join("match.md"), "").unwrap();
        fs::write(archive.join("private/match.md"), "").unwrap();
        fs::write(root.join(".match.md"), "").unwrap();
        fs::write(root.join("match.bin"), "").unwrap();
        let roots = vec![root, nested];
        let archives = vec![archive.clone()];
        let catalog = DocumentFiles::scan(roots.clone(), archives.clone());
        assert!(catalog.current(&roots, &archives));
        let find = |after: Option<&Path>, limit| {
            search_file_page(&catalog.files, " mAtCh ", after, limit, &archive, |_, _| {
                true
            })
        };
        let empty = find(None, 0);
        assert!(empty.items.is_empty() && empty.more);
        let first = find(None, 12);
        let second = find(first.items.last().map(|file| file.path.as_path()), 12);
        let last = find(second.items.last().map(|file| file.path.as_path()), 12);
        assert!(first.more && second.more && !last.more);
        let files: Vec<_> = [first, second, last]
            .into_iter()
            .flat_map(|page| page.items)
            .map(|file| file.path)
            .collect();
        assert_eq!(files.len(), 29);
        assert!(files.windows(2).all(|pair| pair[0] < pair[1]));
        fs::remove_dir_all(roots[1].as_path()).unwrap();
        assert!(!catalog.current(&roots, &archives));
        fs::remove_dir_all(base).unwrap();
    }
}
