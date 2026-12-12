pub(crate) mod document_watch;
pub mod file_actions;
pub mod folders;
pub mod notes;
pub mod workspace;

use crate::{
    desktop::layouts::Layouts,
    settings::{appearance::Appearance, filing::Filing},
};
use rayon_core::{ThreadPool, ThreadPoolBuilder};
use std::cell::RefCell;
use tauri::{Manager, Wry};

pub(crate) struct LibraryData {
    pub notes: notes::Notes,
    pub workspace: workspace::Workspace,
    pub folders: folders::Folders,
    pub layouts: Layouts,
    pub appearance: Appearance,
    pub images: crate::images::Images,
    pub filing: Filing,
}

thread_local! {
    static STORE: RefCell<Option<LibraryData>> = const { RefCell::new(None) };
}

// The sole storage thread owns the mutable catalog. A command may borrow its caller's
// arguments for one synchronous transaction. Results must leave the store as owned values.
pub(crate) struct Library(ThreadPool);

impl Library {
    pub fn new(data: LibraryData) -> Result<Self, rayon_core::ThreadPoolBuildError> {
        let pool = ThreadPoolBuilder::new()
            .num_threads(1)
            .thread_name(|_| "jotiva-library".into())
            .build()?;
        pool.install(move || STORE.with_borrow_mut(|slot| *slot = Some(data)));
        Ok(Self(pool))
    }

    pub fn with<R: Send>(&self, task: impl FnOnce(&mut LibraryData) -> R + Send) -> R {
        self.0.install(|| {
            STORE.with_borrow_mut(|slot| task(slot.as_mut().expect("library initialized")))
        })
    }
}

pub(crate) trait LibraryAccess: Manager<Wry> {
    fn library<R: Send>(&self, task: impl FnOnce(&mut LibraryData) -> R + Send) -> R {
        self.state::<Library>().with(task)
    }
}
impl<T: Manager<Wry>> LibraryAccess for T {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn competing_saves_commit_one_revision_and_survive_reopen() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let notes = notes::Notes::load(root.join("notes")).unwrap();
        let library = Library::new(LibraryData {
            notes,
            workspace: workspace::Workspace::load(root.join("workspace.json")).unwrap(),
            folders: folders::Folders::load_fixture(root.join("folders.json")).unwrap(),
            layouts: Layouts::load(root.join("layouts.json")).unwrap(),
            filing: Filing::load(root.join("filing.json")),
            appearance: Appearance::load(root.join("appearance.json")).unwrap(),
            images: crate::images::Images::load(root.join("images.json")).unwrap(),
        })
        .unwrap();
        let (id, version) = library.with(|data| {
            let id = data.notes.new_note(None, "Jotiva".into());
            (id, data.notes.save(id, 0, "initial".into()).unwrap())
        });
        let save = |text: &str| library.with(|data| data.notes.save(id, version, text.into()));
        let (a, b) = std::thread::scope(|scope| {
            let a = scope.spawn(|| save("first edit"));
            let b = scope.spawn(|| save("second edit"));
            (a.join().unwrap(), b.join().unwrap())
        });
        assert_ne!(a.is_ok(), b.is_ok());
        let expected = if a.is_ok() {
            "first edit"
        } else {
            "second edit"
        };
        drop(library);
        let mut reopened = notes::Notes::load(root.join("notes")).unwrap();
        let (note, _) = reopened.refresh_from_disk(id).unwrap();
        assert_eq!(note.markdown, expected);
        std::fs::remove_dir_all(root).unwrap();
    }
}
