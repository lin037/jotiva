use super::*;
use std::collections::HashMap;
use tokio::sync::oneshot;

const PREVIEW_TIMEOUT: Duration = Duration::from_secs(300);

struct Preview {
    owner: String,
    work: Arc<Work>,
    completion: Mutex<Option<oneshot::Sender<Result<(), Failure>>>>,
    ready: AtomicBool,
}

#[derive(Default)]
pub(super) struct Previews(Mutex<HashMap<String, Arc<Preview>>>);

impl Previews {
    pub(super) fn work(&self, token: &str) -> Option<Arc<Work>> {
        self.0
            .lock()
            .unwrap()
            .get(token)
            .map(|preview| preview.work.clone())
    }

    pub(super) fn prepared(
        &self,
        owner: &str,
        token: &str,
        input: &ExportInput,
    ) -> Option<Arc<Work>> {
        self.0
            .lock()
            .unwrap()
            .get(token)
            .filter(|preview| {
                preview.owner == owner
                    && preview.ready.load(Ordering::Acquire)
                    && preview.work.input.as_ref() == input
            })
            .map(|preview| preview.work.clone())
    }

    fn remove(&self, owner: &str, token: Option<&str>) -> Vec<(String, Arc<Preview>)> {
        let mut entries = self.0.lock().unwrap();
        let tokens = entries
            .iter()
            .filter(|(id, entry)| {
                entry.owner == owner && token.is_none_or(|token| id.as_str() == token)
            })
            .map(|(key, _)| key.clone())
            .collect::<Vec<_>>();
        tokens
            .into_iter()
            .filter_map(|token| entries.remove(&token).map(|entry| (token, entry)))
            .collect()
    }
}

pub(super) fn finish(app: &AppHandle, id: &str, failure: Option<Failure>) -> bool {
    let store = app.state::<Exports>();
    let preview = store.previews.0.lock().unwrap().get(id).cloned();
    let Some(preview) = preview else { return false };
    if let Some(done) = preview.completion.lock().unwrap().take() {
        let result = failure.or_else(|| {
            if preview.work.pdf().is_file() {
                None
            } else {
                Some(Failure::Render)
            }
        });
        preview.ready.store(result.is_none(), Ordering::Release);
        let _ = done.send(result.map_or(Ok(()), Err));
    }
    true
}

fn discard(app: &AppHandle, owner: &str, token: Option<&str>) {
    for (id, preview) in app.state::<Exports>().previews.remove(owner, token) {
        preview.work.cancelled.store(true, Ordering::Release);
        if let Some(done) = preview.completion.lock().unwrap().take() {
            let _ = done.send(Err(Failure::Interrupted));
        }
        close_renderer(app, &id);
    }
}

pub(super) fn window_destroyed(app: &AppHandle, label: &str) -> bool {
    if let Some(id) = label.strip_prefix(RENDERER_LABEL_PREFIX) {
        return finish(app, id, Some(Failure::Interrupted));
    }
    discard(app, label, None);
    false
}

#[tauri::command]
pub fn discard_document_export_preview(window: WebviewWindow, token: String) {
    if can_export(&window) {
        discard(window.app_handle(), window.label(), Some(&token));
    }
}

#[tauri::command]
pub async fn preview_document_export(
    window: WebviewWindow,
    input: ExportInput,
    token: String,
) -> Result<Response, String> {
    let failure = || crate::i18n::t("无法生成预览。").to_owned();
    if !can_export(&window)
        || !matches!(input.format, Format::Pdf | Format::Pages)
        || !input.layout.valid()
        || uuid::Uuid::parse_str(&token).is_err()
    {
        return Err(failure());
    }

    let app = window.app_handle();
    discard(app, window.label(), None);
    let scratch = tempfile::Builder::new()
        .prefix("jotiva-export-preview-")
        .tempdir()
        .map_err(|_| failure())?;
    let work = Arc::new(Work {
        input: Arc::new(input),
        destination: PathBuf::new(),
        replace: false,
        scratch,
        cancelled: false.into(),
        claimed: false.into(),
        committing: false.into(),
        printing: tokio::sync::Mutex::new(()),
        prepared_pdf: false,
    });
    let (send, result) = oneshot::channel();
    app.state::<Exports>().previews.0.lock().unwrap().insert(
        token.clone(),
        Arc::new(Preview {
            owner: window.label().into(),
            work: work.clone(),
            completion: Mutex::new(Some(send)),
            ready: false.into(),
        }),
    );
    let label = format!("{RENDERER_LABEL_PREFIX}{token}");
    let handle = app.clone();
    let started = windows::on_main_thread(move || {
        windows::export_renderer(&handle, &label).map_err(|error| error.to_string())
    })
    .await;
    if started.is_err()
        || !matches!(
            tokio::time::timeout(PREVIEW_TIMEOUT, result).await,
            Ok(Ok(Ok(())))
        )
    {
        discard(app, window.label(), Some(&token));
        return Err(failure());
    }
    tauri::async_runtime::spawn_blocking(move || fs::read(work.pdf()).map(Response::new))
        .await
        .map_err(|_| failure())?
        .map_err(|_| failure())
}
