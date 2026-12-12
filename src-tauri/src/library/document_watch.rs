use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, RwLock, mpsc},
    time::{Duration, Instant},
};

use notify::{Event, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter, Listener, Manager};

use super::{LibraryAccess, notes::NoteId};
use crate::{desktop, events};

enum Message {
    Retarget,
    Changed(Vec<PathBuf>),
    Rescan,
    Stop,
}

struct DocumentWatch(mpsc::Sender<Message>);

pub(crate) fn start(app: &AppHandle) {
    let (sender, receiver) = mpsc::channel();
    let targets = Arc::new(RwLock::new(HashSet::new()));
    let active_paths = targets.clone();
    let changes = sender.clone();
    let watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
        let message = match result {
            Ok(event) if !event.need_rescan() => {
                if event.kind.is_access() {
                    return;
                }
                let active = active_paths.read().unwrap();
                let paths = event
                    .paths
                    .into_iter()
                    .filter(|path| active.contains(path))
                    .collect::<Vec<_>>();
                if paths.is_empty() {
                    return;
                }
                Message::Changed(paths)
            }
            _ => Message::Rescan,
        };
        let _ = changes.send(message);
    });
    let watcher = match watcher {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("Cannot start document file watcher: {error}");
            return;
        }
    };
    app.manage(DocumentWatch(sender));
    let handle = app.clone();
    app.listen_any(events::FILES_CHANGED, move |_| retarget(&handle));
    let app = app.clone();
    std::thread::Builder::new()
        .name("jotiva-document-watch".into())
        .spawn(move || run(&app, watcher, receiver, targets))
        .expect("start document watcher");
}

pub(crate) fn retarget(app: &AppHandle) {
    if let Some(watch) = app.try_state::<DocumentWatch>() {
        let _ = watch.0.send(Message::Retarget);
    }
}

pub(crate) fn stop(app: &AppHandle) {
    if let Some(watch) = app.try_state::<DocumentWatch>() {
        let _ = watch.0.send(Message::Stop);
    }
}

fn run(
    app: &AppHandle,
    mut watcher: impl Watcher,
    receiver: mpsc::Receiver<Message>,
    targets: Arc<RwLock<HashSet<PathBuf>>>,
) {
    let mut tracked = HashMap::<NoteId, PathBuf>::new();
    let mut directories = HashSet::<PathBuf>::new();
    while let Ok(mut message) = receiver.recv() {
        let deadline = Instant::now() + Duration::from_millis(90);
        let mut changed = HashSet::new();
        let mut retarget = false;
        let mut rescan = false;
        loop {
            match message {
                Message::Retarget => retarget = true,
                Message::Changed(paths) => changed.extend(paths),
                Message::Rescan => rescan = true,
                Message::Stop => return,
            }
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let Ok(next) = receiver.recv_timeout(remaining) else {
                break;
            };
            message = next;
        }
        if retarget {
            let ids = desktop::open_editor_ids(app);
            let next: HashMap<_, _> = app.library(|data| {
                ids.into_iter()
                    .filter_map(|id| Some((id, data.notes.disk_path(id)?.to_owned())))
                    .collect()
            });
            if next != tracked {
                *targets.write().unwrap() = next.values().cloned().collect();
                let parents: HashSet<_> = next.values().filter_map(|path| path.parent()).collect();
                // Watch the directory so atomic saves keep reporting changes after replacing the inode.
                directories.retain(|directory| {
                    if parents.contains(directory.as_path()) {
                        return true;
                    }
                    let _ = watcher.unwatch(directory);
                    false
                });
                for directory in parents {
                    if directories.contains(directory) {
                        continue;
                    }
                    match watcher.watch(directory, RecursiveMode::NonRecursive) {
                        Ok(()) => {
                            directories.insert(directory.to_owned());
                        }
                        Err(error) => eprintln!("Cannot watch document directory: {error}"),
                    }
                }
                // Cover any write between opening a file and arming its directory watch.
                changed.extend(
                    next.iter()
                        .filter(|(id, path)| tracked.get(id) != Some(path))
                        .map(|(_, path)| path.clone()),
                );
                tracked = next;
            }
        }
        if !rescan && changed.is_empty() {
            continue;
        }
        let affected: Vec<_> = tracked
            .iter()
            .filter(|(_, path)| rescan || changed.contains(path.as_path()))
            .map(|(&id, path)| (id, path.as_path()))
            .collect();
        if affected.is_empty() {
            continue;
        }
        let updated: Vec<_> = app.library(|data| {
            affected
                .into_iter()
                .filter_map(|(id, path)| data.notes.refresh_watched_file(id, path).then_some(id))
                .collect()
        });
        for id in updated {
            let _ = app.emit(events::NOTES_CHANGED, id);
        }
    }
}
