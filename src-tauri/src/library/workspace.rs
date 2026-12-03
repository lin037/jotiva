use crate::library::LibraryAccess;
use crate::platform::DesktopIntegration;
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::{folders, notes::NoteId};
use crate::{desktop, storage::write_json, windows};

pub struct Workspace {
    pub(super) file: PathBuf,
    pub(super) roots: Vec<PathBuf>,
}

#[derive(Serialize)]
pub struct FileEntry {
    name: String,
    path: PathBuf,
    directory: bool,
}

pub const DOCUMENT_EXTENSIONS: &[&str] = &["md", "markdown", "txt"];

pub fn is_document(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            DOCUMENT_EXTENSIONS
                .iter()
                .any(|suffix| ext.eq_ignore_ascii_case(suffix))
        })
}

impl Workspace {
    pub fn load(file: PathBuf) -> io::Result<Self> {
        let roots = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(error),
        };
        Ok(Self { file, roots })
    }

    fn add(&mut self, path: &Path) -> Result<(), String> {
        let root = fs::canonicalize(path).map_err(|error| error.to_string())?;
        if !root.is_dir() {
            return Err("请选择文件夹".into());
        }
        if self.roots.contains(&root) {
            return Ok(());
        }
        let mut roots = self.roots.clone();
        roots.push(root);
        write_json(&self.file, &roots).map_err(|error| error.to_string())?;
        self.roots = roots;
        Ok(())
    }

    fn remove(&mut self, root: &Path) -> Result<(), String> {
        let roots: Vec<_> = self
            .roots
            .iter()
            .filter(|path| *path != root)
            .cloned()
            .collect();
        write_json(&self.file, &roots).map_err(|error| error.to_string())?;
        self.roots = roots;
        Ok(())
    }

    pub(crate) fn roots_containing(&self, path: &Path) -> impl Iterator<Item = &PathBuf> {
        self.roots.iter().filter(move |root| path.starts_with(root))
    }

    pub(crate) fn resolve(&self, path: &Path) -> Result<PathBuf, String> {
        let path = fs::canonicalize(path).map_err(|error| error.to_string())?;
        if self.roots_containing(&path).next().is_none() {
            return Err("文件已移出工作区".into());
        }
        Ok(path)
    }
}

fn document_entry(child: fs::DirEntry) -> io::Result<Option<FileEntry>> {
    let name = child.file_name().to_string_lossy().into_owned();
    if name.starts_with('.') {
        return Ok(None);
    }
    let kind = child.file_type()?;
    let path = child.path();
    // Directory links can leave a selected root or introduce cycles, including Windows junctions.
    let directory = kind.is_dir() && !is_directory_link(&child);
    Ok(
        (directory || (kind.is_file() && is_document(&path))).then_some(FileEntry {
            name,
            path,
            directory,
        }),
    )
}

fn entries(directory: &Path) -> io::Result<Vec<FileEntry>> {
    let mut children = Vec::new();
    for child in fs::read_dir(directory)? {
        if let Some(entry) = document_entry(child?)? {
            children.push(entry);
        }
    }
    children.sort_by_cached_key(|child| (!child.directory, child.name.to_lowercase()));
    Ok(children)
}

#[tauri::command]
pub fn workspace_roots(app: AppHandle) -> Vec<PathBuf> {
    app.library(|data| data.workspace.roots.clone())
}

#[tauri::command]
pub async fn add_workspace_folder(app: AppHandle) -> Result<bool, String> {
    let Some(path) = crate::platform::Native::choose().await? else {
        return Ok(false);
    };
    app.library(|data| data.workspace.add(Path::new(&path)))?;
    Ok(true)
}

#[tauri::command]
pub fn remove_workspace_folder(app: AppHandle, path: PathBuf) -> Result<(), String> {
    app.library(|data| data.workspace.remove(&path))
}

#[tauri::command]
pub async fn workspace_children(app: AppHandle, path: PathBuf) -> Result<Vec<FileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let directory = app.library(|data| data.workspace.resolve(&path))?;
        entries(&directory).map_err(|error| format!("无法读取目录：{error}"))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Search filenames without opening documents or making them recently used.
fn document_paths(roots: Vec<PathBuf>, archives: Vec<PathBuf>, query: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut visited = HashSet::new();
    let mut dirs: Vec<_> = roots.into_iter().map(|path| (path, true)).collect();
    dirs.extend(archives.into_iter().map(|path| (path, false)));
    let query = query.trim().to_lowercase();
    while let Some((directory, recursive)) = dirs.pop() {
        if !visited.insert((directory.clone(), recursive)) {
            continue;
        }
        let Ok(children) = fs::read_dir(directory) else {
            continue;
        };
        for entry in children
            .flatten()
            .filter_map(|child| document_entry(child).ok().flatten())
        {
            if recursive && entry.directory {
                dirs.push((entry.path, true));
            } else if !entry.directory && entry.name.to_lowercase().contains(&query) {
                files.push(entry.path);
            }
        }
    }
    files.sort_unstable();
    files.dedup();
    files
}

#[cfg(windows)]
fn is_directory_link(entry: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    entry.metadata().map_or(true, |meta| {
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    })
}
#[cfg(not(windows))]
fn is_directory_link(_: &fs::DirEntry) -> bool {
    false
}

#[tauri::command]
pub async fn search_document_files(
    app: AppHandle,
    query: String,
    scope: FileSearchScope,
) -> Result<Vec<SearchFile>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (roots, archives, inbox) = app.library(|data| {
            let inbox = data.notes.inbox_directory();
            let (roots, archives) = match scope {
                FileSearchScope::All => (
                    data.workspace.roots.clone(),
                    data.folders
                        .items
                        .iter()
                        .map(|f| f.path.clone())
                        .chain(std::iter::once(inbox.clone()))
                        .collect(),
                ),
                FileSearchScope::Notes => (Vec::new(), vec![inbox.clone()]),
                FileSearchScope::Workspace => (data.workspace.roots.clone(), Vec::new()),
            };
            (roots, archives, inbox)
        });
        let files = document_paths(roots, archives, &query);
        app.library(|data| {
            files
                .into_iter()
                .filter_map(|path| {
                    let unfiled = path.parent() == Some(inbox.as_path());
                    let include = match scope {
                        FileSearchScope::Workspace => !unfiled,
                        _ => data.notes.card_at_path(&path).is_none(),
                    };
                    include.then_some(SearchFile { path, unfiled })
                })
                .collect()
        })
    })
    .await
    .map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileSearchScope {
    All,
    Notes,
    Workspace,
}

#[derive(Serialize)]
pub struct SearchFile {
    path: PathBuf,
    unfiled: bool,
}

#[tauri::command]
pub async fn open_library_file(app: AppHandle, path: PathBuf) -> Result<NoteId, String> {
    tauri::async_runtime::spawn_blocking(move || read_library_file(&app, &path))
        .await
        .map_err(|error| error.to_string())?
}

fn read_library_file(app: &AppHandle, path: &Path) -> Result<NoteId, String> {
    let file = fs::canonicalize(path).map_err(|error| error.to_string())?;
    let workspace_file = app.library(|data| {
        data.workspace
            .roots
            .iter()
            .any(|root| file.starts_with(root))
    });
    let inbox = app.library(|data| data.notes.inbox_directory());
    if file.parent() != Some(inbox.as_path())
        && !workspace_file
        && !app.library(|data| {
            data.folders
                .items
                .iter()
                .any(|folder| Some(folder.path.as_path()) == file.parent())
        })
    {
        return Err("文件已移出工作区或归档目录".into());
    }
    app.library(|data| data.notes.open_file(&file))
}

fn document_link_path(base: Option<&Path>, destination: &str) -> Result<PathBuf, String> {
    let decoded = percent_encoding::percent_decode_str(destination)
        .decode_utf8()
        .map_err(|_| "链接路径编码无效")?;
    let path = Path::new(decoded.as_ref());
    if !is_document(path) {
        return Err("链接目标需要是受支持的本地文档".into());
    }
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    base.and_then(Path::parent)
        .map(|directory| directory.join(path))
        .ok_or_else(|| "当前便签没有可用于解析相对链接的文件路径".into())
}

#[tauri::command]
pub async fn open_note_link(app: AppHandle, id: NoteId, destination: String) -> Result<(), String> {
    let handle = app.clone();
    let note = tauri::async_runtime::spawn_blocking(move || {
        let destination = destination.trim();
        if !Path::new(destination).is_absolute()
            && let Ok(url) = reqwest::Url::parse(destination)
        {
            if !matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
                return Err("不支持此链接协议".to_string());
            }
            tauri_plugin_opener::open_url(url.as_str(), None::<&str>)
                .map_err(|error| error.to_string())?;
            return Ok(None);
        }
        let card = handle
            .library(|data| data.notes.card(id))
            .ok_or_else(|| "当前文档已不存在".to_string())?;
        let path = document_link_path(
            card.file.as_deref().or(card.archive_path.as_deref()),
            destination,
        )?;
        read_library_file(&handle, &path).map(Some)
    })
    .await
    .map_err(|error| error.to_string())??;
    if let Some(id) = note {
        windows::on_main_thread(move || desktop::open_main(&app, Some(id))).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn choose_markdown_file(app: AppHandle) -> Result<Option<NoteId>, String> {
    let Some(path) = crate::platform::Native::choose_markdown().await? else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || {
        app.library(|data| data.notes.open_file(Path::new(&path)))
            .map(Some)
    })
    .await
    .map_err(|error| error.to_string())?
}

// A drop can open the main window from a floating note. Keep the delivery until
// that window has mounted its listener; an event alone can arrive too early.
#[derive(Default)]
pub struct DroppedTabs(Mutex<Vec<DocumentTab>>);

#[derive(Serialize)]
pub struct DocumentTab {
    id: NoteId,
    title: String,
}

#[tauri::command]
pub fn take_dropped_tabs(queue: tauri::State<'_, DroppedTabs>) -> Vec<DocumentTab> {
    std::mem::take(&mut *queue.0.lock().unwrap())
}

#[tauri::command]
pub fn read_tab_titles(
    library: tauri::State<'_, crate::library::Library>,
    ids: Vec<NoteId>,
) -> Vec<DocumentTab> {
    library.with(|data| {
        ids.into_iter()
            .filter_map(|id| {
                Some(DocumentTab {
                    id,
                    title: data.notes.title(id)?.to_owned(),
                })
            })
            .collect()
    })
}

pub fn open_drop(app: &AppHandle, paths: Vec<PathBuf>) {
    let paths: Vec<_> = paths.into_iter().filter(|p| is_document(p)).collect();
    if paths.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = drop_documents(app, paths, None).await {
            crate::platform::Native::show_error(&e);
        }
    });
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImportDestination {
    Workspace { path: PathBuf },
    Archive { folder: Option<folders::FolderId> },
}

impl ImportDestination {
    fn directory(self, app: &AppHandle) -> Result<PathBuf, String> {
        let directory = match self {
            Self::Workspace { path } => app.library(|data| data.workspace.resolve(&path))?,
            Self::Archive { folder: Some(id) } => app.library(|data| {
                data.folders
                    .destination(id)
                    .map(|folder| folder.path.clone())
            })?,
            Self::Archive { folder: None } => app.library(|data| data.notes.inbox_directory()),
        };
        crate::storage::check_directory(&directory).map_err(|e| e.to_string())?;
        Ok(directory)
    }
}

fn import_document(source: &Path, directory: &Path) -> Result<PathBuf, String> {
    if !source.is_file() || !is_document(source) {
        return Err("请选择 Markdown 或文本文件".into());
    }
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("无效文件名")?;
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .ok_or("无效扩展名")?;
    let contents = fs::read_to_string(source).map_err(|e| format!("{}: {e}", source.display()))?;
    crate::storage::numbered_path(directory, stem, ext, |target| {
        crate::storage::create_markdown(target, &contents)
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn paste_documents(app: AppHandle, destination: ImportDestination) -> Result<(), String> {
    let paths = windows::on_main_thread(crate::platform::Native::clipboard_files).await?;
    drop_documents(app, paths, Some(destination)).await
}

// Only a file list delivered by the native window may be claimed by its WebView.
#[derive(Default)]
pub struct NativeDrops(Mutex<std::collections::VecDeque<Vec<PathBuf>>>);

impl NativeDrops {
    pub fn received(&self, paths: Vec<PathBuf>) {
        let mut pending = self.0.lock().unwrap();
        if pending.len() == 16 {
            pending.pop_front();
        }
        pending.push_back(paths);
    }
}

#[tauri::command]
pub async fn finish_document_drop(
    window: tauri::WebviewWindow,
    paths: Vec<PathBuf>,
    destination: Option<ImportDestination>,
) -> Result<(), String> {
    if window.label() != windows::MAIN {
        return Err("只有工作区可以接收此拖放".into());
    }
    let state = window.state::<NativeDrops>();
    let paths = {
        let mut pending = state.0.lock().unwrap();
        let index = pending
            .iter()
            .position(|drop| drop == &paths)
            .ok_or("拖放已结束")?;
        pending.remove(index).unwrap()
    };
    drop_documents(window.app_handle().clone(), paths, destination).await
}

pub async fn drop_documents(
    app: AppHandle,
    paths: Vec<PathBuf>,
    destination: Option<ImportDestination>,
) -> Result<(), String> {
    let handle = app.clone();
    let copying = destination.is_some();
    let (ids, errors) = tauri::async_runtime::spawn_blocking(move || {
        let directory = destination.map(|d| d.directory(&handle)).transpose()?;
        let paths = paths.into_iter().filter(|p| is_document(p)).collect();
        Ok::<_, String>(read_paths(&handle, paths, directory.as_deref()))
    })
    .await
    .map_err(|e| e.to_string())??;
    if copying && !ids.is_empty() {
        app.emit_to(windows::MAIN, crate::events::FILES_CHANGED, ())
            .map_err(|e| e.to_string())?;
    }
    if !ids.is_empty() {
        let tabs = read_tab_titles(app.state::<crate::library::Library>(), ids);
        app.state::<DroppedTabs>().0.lock().unwrap().extend(tabs);
        let handle = app.clone();
        app.run_on_main_thread(move || {
            desktop::report(desktop::open_main(&handle, None));
            let _ = handle.emit_to(windows::MAIN, crate::events::DROPPED_TABS, ());
        })
        .map_err(|e| e.to_string())?;
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn read_paths(
    app: &AppHandle,
    paths: Vec<PathBuf>,
    directory: Option<&Path>,
) -> (Vec<NoteId>, Vec<String>) {
    let mut selected = Vec::new();
    let mut unique = HashSet::new();
    let mut errors = Vec::new();
    let mut seen = HashSet::new();
    for path in paths {
        if !seen.insert(path.clone()) {
            continue;
        }
        let path = match directory {
            Some(dir) => match import_document(&path, dir) {
                Ok(copy) => copy,
                Err(e) => {
                    errors.push(e);
                    continue;
                }
            },
            None => path,
        };
        match app.library(|data| data.notes.open_file(&path)) {
            Ok(id) if unique.insert(id) => selected.push(id),
            Ok(_) => {}
            Err(error) => errors.push(error),
        }
    }
    (selected, errors)
}

/// Native menu and Finder requests share the same canonical document identity.
pub fn open_paths(app: &AppHandle, paths: Vec<PathBuf>) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (selected, errors) = read_paths(&app, paths, None);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some((&first, others)) = selected.split_first() {
                desktop::report(desktop::open_main(&handle, Some(first)));
                for &id in others {
                    desktop::report(crate::commands::workspace::show_document(&handle, id));
                }
            }
            if !errors.is_empty() {
                crate::platform::Native::show_error(&errors.join("\n"));
            }
            let _ = handle.emit_to(windows::MAIN, crate::events::NOTES_CHANGED, ());
        });
    });
}

pub async fn menu_add(app: &AppHandle) -> Result<(), String> {
    if add_workspace_folder(app.clone()).await? {
        desktop::open_main(app, None)?;
        app.emit_to(windows::MAIN, crate::events::WORKSPACE_ADDED, ())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::notes::Notes;
    use crate::platform::test_links::directory as symlink;

    #[test]
    fn document_links_resolve_against_the_origin_document() {
        let root = std::env::temp_dir();
        let origin = root.join("work").join("current.md");
        assert_eq!(
            document_link_path(Some(&origin), "./meeting%20notes.markdown").unwrap(),
            root.join("work").join("meeting notes.markdown")
        );
        let absolute = root.join("target.md");
        assert_eq!(
            document_link_path(None, absolute.to_str().unwrap()).unwrap(),
            absolute
        );
        assert!(document_link_path(None, "./other.md").is_err());
        assert!(document_link_path(Some(&origin), "./other.pdf").is_err());
        assert!(document_link_path(Some(&origin), "./%FF.md").is_err());
    }

    #[test]
    fn folder_import_opens_the_copy_and_preserves_collisions() {
        let base = std::env::temp_dir().join(format!("jot-import-{}", uuid::Uuid::new_v4()));
        let directory = base.join("workspace");
        fs::create_dir_all(&directory).unwrap();
        let source = base.join("test.md");
        fs::write(&source, "incoming").unwrap();
        fs::write(directory.join("test.md"), "existing").unwrap();
        let copy = import_document(&source, &directory).unwrap();
        assert_eq!(copy, directory.join("test (2).md"));
        let mut notes = Notes::load(base.join("notes")).unwrap();
        let id = notes.open_file(&copy).unwrap();
        assert_eq!(
            notes.note(id).unwrap().file.unwrap(),
            fs::canonicalize(&copy).unwrap()
        );
        fs::write(copy, "edited").unwrap();
        assert_eq!(fs::read_to_string(&source).unwrap(), "incoming");
        assert_eq!(
            fs::read_to_string(directory.join("test.md")).unwrap(),
            "existing"
        );
        fs::remove_dir_all(base).unwrap();
    }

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
        let files = document_paths(vec![root, nested], vec![archive], " mAtCh ");
        assert_eq!(files.len(), 29);
        assert!(files.windows(2).all(|pair| pair[0] < pair[1]));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    #[ignore = "capacity fixture with thousands of files"]
    fn lists_a_large_workspace_directory() {
        let root = std::env::temp_dir().join(format!("jot-capacity-{}", std::process::id()));
        fs::create_dir_all(root.join("sub")).unwrap();
        for index in (0..2_000).rev() {
            fs::write(root.join(format!("笔记-{index:04}.md")), "# 内容").unwrap();
        }
        fs::write(root.join(".hidden.md"), "").unwrap();
        fs::write(root.join("sub/nested.md"), "").unwrap();
        fs::write(root.join("ignored.bin"), "").unwrap();
        symlink(&root, root.join("loop")).unwrap();
        let files = entries(&root).unwrap();
        assert_eq!(files.len(), 2_001);
        assert!(files[0].directory);
        assert_eq!(files[0].name, "sub");
        for (index, file) in files[1..].iter().enumerate() {
            assert!(!file.directory);
            assert_eq!(file.name, format!("笔记-{index:04}.md"));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn roots_persist_and_only_direct_visible_document_children_are_listed() {
        let data = std::env::temp_dir().join(format!("jot-workspace-{}", std::process::id()));
        let root = data.join("project");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("B.MD"), "# Title").unwrap();
        fs::write(root.join("a.markdown"), "# Content").unwrap();
        fs::write(root.join(".draft.md"), "").unwrap();
        fs::write(root.join("other.txt"), "").unwrap();
        fs::write(root.join("sub/nested.md"), "").unwrap();
        symlink(&data, root.join("loop")).unwrap();

        let config = data.join("workspace.json");
        let mut workspace = Workspace::load(config.clone()).unwrap();
        workspace.add(&root).unwrap();
        workspace.add(&root.join(".")).unwrap();
        let mut workspace = Workspace::load(config).unwrap();
        assert_eq!(workspace.roots.len(), 1);
        let files = entries(&workspace.resolve(&root).unwrap()).unwrap();
        assert_eq!(
            files.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["sub", "a.markdown", "B.MD", "other.txt"]
        );
        assert!(workspace.resolve(&root.join("loop")).is_err());
        workspace.remove(&fs::canonicalize(&root).unwrap()).unwrap();
        assert!(workspace.resolve(&root).is_err());
        assert!(root.join("sub/nested.md").is_file());
        fs::remove_dir_all(data).unwrap();
    }
}
