use crate::library::LibraryAccess;
use crate::{
    desktop,
    i18n::t,
    library::{folders::FolderId, notes::NoteId},
    windows,
};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use std::{
    collections::HashMap,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc as channel,
    },
};
use tauri::{Manager, WebviewWindow, ipc::Response};
use tokio::sync::{Mutex as AsyncMutex, mpsc};

type Output = Arc<AsyncMutex<mpsc::Receiver<Vec<u8>>>>;
type Reply = tokio::sync::oneshot::Sender<Result<(), String>>;
type Input = mpsc::Sender<(String, Reply)>;

enum Control {
    Resize(PtySize, Reply),
    Stop(channel::SyncSender<()>),
}

struct Session {
    control: channel::Sender<Control>,
    input: Input,
    output: Output,
    running: Arc<AtomicBool>,
}

// Reserve the ID before spawning. Closing the workspace removes reservations as
// well as open sessions, so a late spawn cannot repopulate a closed registry.
#[derive(Default)]
pub struct Terminal(Mutex<HashMap<u32, Option<Session>>>);

impl Terminal {
    pub fn has_sessions(&self) -> bool {
        !self.0.lock().unwrap().is_empty()
    }

    pub fn shutdown(&self) {
        let sessions = std::mem::take(&mut *self.0.lock().unwrap());
        drop(sessions);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let (stopped, wait) = channel::sync_channel(1);
        if self.control.send(Control::Stop(stopped)).is_ok() {
            let _ = wait.recv();
        }
    }
}

fn shell() -> CommandBuilder {
    #[cfg(windows)]
    {
        let system = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| r"C:\Windows".into());
        let mut cmd =
            CommandBuilder::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
        cmd.arg("-NoLogo");
        cmd
    }
    #[cfg(unix)]
    {
        CommandBuilder::new_default_prog()
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        cols: cols.clamp(2, 1000),
        rows: rows.clamp(1, 500),
        ..Default::default()
    }
}

fn failure(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Session {
    fn start(
        mut cmd: CommandBuilder,
        directory: &Path,
        inbox: &Path,
        size: PtySize,
    ) -> Result<Self, String> {
        #[cfg(windows)]
        let (directory, inbox) = (dunce::simplified(directory), dunce::simplified(inbox));
        cmd.cwd(directory);
        cmd.env("TERM", "xterm-256color");
        cmd.env("JOTIVA_INBOX_DIR", inbox);
        let pair = native_pty_system().openpty(size).map_err(failure)?;
        let mut reader = pair.master.try_clone_reader().map_err(failure)?;
        let mut writer = pair.master.take_writer().map_err(failure)?;
        let mut child = pair.slave.spawn_command(cmd).map_err(failure)?;
        drop(pair.slave);
        let (send, recv) = mpsc::channel(8);
        tauri::async_runtime::spawn_blocking(move || {
            let mut bytes = [0; 8192];
            loop {
                match reader.read(&mut bytes) {
                    Ok(0) => break,
                    Ok(n) => {
                        if send.blocking_send(bytes[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
        });
        let (input, mut writes) = mpsc::channel::<(String, Reply)>(8);
        tauri::async_runtime::spawn_blocking(move || {
            while let Some((data, reply)) = writes.blocking_recv() {
                let _ = reply.send(writer.write_all(data.as_bytes()).map_err(failure));
            }
        });

        let master = pair.master;
        let (control, commands) = channel::channel();
        let running = Arc::new(AtomicBool::new(true));
        let live = running.clone();
        tauri::async_runtime::spawn_blocking(move || {
            while matches!(child.try_wait(), Ok(None)) {
                match commands.recv_timeout(std::time::Duration::from_millis(200)) {
                    Ok(Control::Resize(size, reply)) => {
                        let _ = reply.send(master.resize(size).map_err(failure));
                    }
                    Ok(Control::Stop(stopped)) => {
                        #[cfg(unix)]
                        if let Some(group) = master.process_group_leader().filter(|id| *id > 1) {
                            // Foreground jobs can have a separate process group from the shell.
                            unsafe {
                                libc::killpg(group, libc::SIGHUP);
                            }
                        }
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = stopped.send(());
                        break;
                    }
                    Err(channel::RecvTimeoutError::Timeout) => {}
                    Err(channel::RecvTimeoutError::Disconnected) => break,
                }
            }
            live.store(false, Ordering::Release);
            // Closing ConPTY after shell exit lets the output reader reach EOF.
        });
        Ok(Self {
            control,
            input,
            running,
            output: Arc::new(AsyncMutex::new(recv)),
        })
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Location {
    Document { id: Option<NoteId> },
    Workspace { path: PathBuf },
    Archive { folder: Option<FolderId> },
}

impl Location {
    fn resolve(self, app: &tauri::AppHandle) -> Result<(PathBuf, Option<String>), String> {
        let (origin, is_file) = match self {
            Self::Document { id } => {
                app.library(|data| match id.and_then(|id| data.notes.disk_path(id)) {
                    Some(file) => (file.to_owned(), true),
                    None => (data.notes.inbox_directory(), false),
                })
            }
            Self::Archive { folder: Some(id) } => (
                app.library(|data| data.folders.get(id).map(|folder| folder.path.clone()))?,
                false,
            ),
            Self::Archive { folder: None } => {
                (app.library(|data| data.notes.inbox_directory()), false)
            }
            Self::Workspace { path } => {
                let item = app.library(|data| data.workspace.resolve(&path))?;
                let is_file = !item.is_dir();
                (item, is_file)
            }
        };
        let (directory, file_name) = if is_file {
            (
                origin
                    .parent()
                    .ok_or_else(|| failure(origin.display()))?
                    .to_owned(),
                origin
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            )
        } else {
            (origin, None)
        };
        crate::storage::check_directory(&directory).map_err(failure)?;
        Ok((directory, file_name))
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    id: u32,
    shell: String,
    directory: PathBuf,
    file_name: Option<String>,
}

fn workspace_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == windows::MAIN {
        Ok(())
    } else {
        Err(t("请从主窗口打开终端").into())
    }
}

fn with_session<T>(
    window: &WebviewWindow,
    id: u32,
    f: impl FnOnce(&Session) -> T,
) -> Result<T, String> {
    workspace_only(window)?;
    let state = window.state::<Terminal>();
    let guard = state.0.lock().unwrap();
    guard
        .get(&id)
        .and_then(Option::as_ref)
        .map(f)
        .ok_or_else(|| t("终端已结束").into())
}

#[tauri::command]
pub async fn open_terminal(
    window: WebviewWindow,
    location: Location,
    cols: u16,
    rows: u16,
) -> Result<Started, String> {
    workspace_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<Terminal>();
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        state.0.lock().unwrap().insert(id, None);
        let start = || {
            if desktop::quitting(window.app_handle())
                || window.get_webview_window(windows::MAIN).is_none()
            {
                return Err(t("终端已结束").into());
            }
            let (directory, file_name) = location.resolve(window.app_handle())?;
            let inbox = window.library(|data| data.notes.inbox_directory());
            let cmd = shell();
            let program = cmd
                .get_argv()
                .first()
                .cloned()
                .unwrap_or_else(|| cmd.get_shell().into());
            let shell = Path::new(&program)
                .file_name()
                .unwrap_or(&program)
                .to_string_lossy()
                .trim_end_matches(".exe")
                .to_owned();
            let session = Session::start(cmd, &directory, &inbox, size(cols, rows))?;
            Ok((
                session,
                Started {
                    id,
                    shell,
                    directory,
                    file_name,
                },
            ))
        };
        match start() {
            Ok((session, started)) => {
                let mut sessions = state.0.lock().unwrap();
                if let Some(slot) = sessions.get_mut(&id) {
                    *slot = Some(session);
                    Ok(started)
                } else {
                    drop(sessions);
                    Err(t("终端已结束").into())
                }
            }
            Err(error) => {
                state.0.lock().unwrap().remove(&id);
                Err(error)
            }
        }
    })
    .await
    .map_err(failure)?
}

#[tauri::command]
pub fn live_terminals(window: WebviewWindow) -> Result<usize, String> {
    workspace_only(&window)?;
    Ok(window
        .state::<Terminal>()
        .0
        .lock()
        .unwrap()
        .values()
        .filter(|session| {
            session
                .as_ref()
                .is_none_or(|s| s.running.load(Ordering::Acquire))
        })
        .count())
}

#[tauri::command]
pub async fn read_terminal(window: WebviewWindow, id: u32) -> Result<Response, String> {
    let output = with_session(&window, id, |s| s.output.clone())?;
    let mut queue = output.lock().await;
    let mut bytes = queue.recv().await.unwrap_or_default();
    while bytes.len() < 65536 {
        let Ok(next) = queue.try_recv() else { break };
        bytes.extend(next);
    }
    Ok(Response::new(bytes))
}

#[tauri::command]
pub async fn write_terminal(window: WebviewWindow, id: u32, data: String) -> Result<(), String> {
    let input = with_session(&window, id, |s| s.input.clone())?;
    let (reply, wait) = tokio::sync::oneshot::channel();
    input
        .send((data, reply))
        .await
        .map_err(|_| t("终端已结束"))?;
    wait.await.map_err(failure)?
}

#[tauri::command]
pub async fn resize_terminal(
    window: WebviewWindow,
    id: u32,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let control = with_session(&window, id, |s| s.control.clone())?;
    let (reply, wait) = tokio::sync::oneshot::channel();
    if control
        .send(Control::Resize(size(cols, rows), reply))
        .is_err()
    {
        return Ok(());
    }
    // A shell may exit between lookup and delivery of a resize.
    wait.await.unwrap_or(Ok(()))
}

#[tauri::command]
pub fn close_terminal(window: WebviewWindow, id: u32) -> Result<(), String> {
    workspace_only(&window)?;
    let state = window.state::<Terminal>();
    let removed = state.0.lock().unwrap().remove(&id);
    drop(removed);
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn pty_accepts_input_and_resize_and_delivers_output_before_eof() {
        let mut cmd = CommandBuilder::new("/bin/sh");
        cmd.args(["-c", "read value && echo result-$value"]);
        let cwd = std::env::temp_dir();
        let session = Session::start(cmd, &cwd, &cwd, size(80, 24)).unwrap();
        let (reply, wait) = tokio::sync::oneshot::channel();
        session
            .control
            .send(Control::Resize(size(100, 40), reply))
            .unwrap();
        wait.blocking_recv().unwrap().unwrap();
        let (reply, wait) = tokio::sync::oneshot::channel();
        session
            .input
            .blocking_send(("hello\n".into(), reply))
            .unwrap();
        wait.blocking_recv().unwrap().unwrap();
        let mut bytes = Vec::new();
        let mut output = session.output.blocking_lock();
        while let Some(chunk) = output.blocking_recv() {
            bytes.extend(chunk);
        }
        assert!(String::from_utf8_lossy(&bytes).contains("result-hello"));
    }
}
