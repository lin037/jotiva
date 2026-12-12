use super::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RendererInput {
    #[serde(flatten)]
    input: Arc<ExportInput>,
    preview: bool,
    prepared_pdf: bool,
}

#[tauri::command]
pub fn read_document_export(window: WebviewWindow) -> Result<RendererInput, String> {
    let id = id_for(&window)?;
    let exports = window.state::<Exports>();
    let prepared = exports.previews.work(id);
    let preview = prepared.is_some();
    let work = prepared.map_or_else(|| exports.work(id), Ok)?;
    if work.claimed.swap(true, Ordering::AcqRel) || !work.active() {
        return Err(crate::i18n::t("导出任务已结束").into());
    }
    Ok(RendererInput {
        input: work.input.clone(),
        preview,
        prepared_pdf: work.prepared_pdf,
    })
}

#[tauri::command]
pub async fn render_document_export_pdf(
    window: WebviewWindow,
    continuous_height: Option<f64>,
) -> Result<(), String> {
    let id = id_for(&window)?;
    if let Some(work) = window.state::<Exports>().previews.work(id) {
        return write_pdf(&window, &work, None, false).await;
    }
    let (work, repeating) = {
        let exports = window.state::<Exports>();
        let mut state = exports.state.lock().unwrap();
        let entry = state
            .tasks
            .iter_mut()
            .find(|entry| entry.task.id == id)
            .ok_or(crate::i18n::t("导出任务已结束"))?;
        let repeating = entry.task.stage == Stage::Rendering
            && entry.task.format == Format::Long
            && continuous_height.is_some();
        if entry.task.stage != Stage::Layout && !repeating {
            return Err(crate::i18n::t("导出任务已结束").into());
        }
        entry.task.stage = Stage::Rendering;
        (
            entry.work.clone().ok_or(crate::i18n::t("导出任务已结束"))?,
            repeating,
        )
    };
    publish(window.app_handle());
    write_pdf(&window, &work, continuous_height, repeating).await
}

async fn write_pdf(
    window: &WebviewWindow,
    work: &Work,
    continuous_height: Option<f64>,
    repeating: bool,
) -> Result<(), String> {
    let _printing = work
        .printing
        .try_lock()
        .map_err(|_| "PDF renderer is busy")?;
    let mut layout = work.input.layout;
    if let Some(height) = continuous_height {
        if work.input.format != Format::Long || !(25.4..=MAX_CONTINUOUS_HEIGHT_MM).contains(&height)
        {
            return Err("Invalid continuous export height".into());
        }
        layout.height = height;
    }
    if repeating {
        fs::remove_file(work.pdf()).map_err(|error| error.to_string())?;
    }
    let outcome = tokio::time::timeout(
        PDF_RENDER_TIMEOUT,
        pdf::write(window, work.pdf(), layout, &work.cancelled),
    )
    .await
    .map_err(|_| "PDF renderer timed out".to_owned())?;
    outcome?;
    if !work.active() {
        return Err(crate::i18n::t("导出任务已结束").into());
    }
    if !work.pdf().is_file() {
        return Err("PDF file was not generated".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn read_document_export_pdf(window: WebviewWindow) -> Result<Response, String> {
    let work = window.state::<Exports>().work(id_for(&window)?)?;
    if work.input.format == Format::Pdf || !work.active() {
        return Err(crate::i18n::t("导出任务已结束").into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        fs::read(work.pdf())
            .map(Response::new)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn write_document_export_image(
    window: WebviewWindow,
    request: Request<'_>,
) -> Result<(), String> {
    let id = id_for(&window)?.to_owned();
    let header = |name| {
        request
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<u32>().ok())
            .ok_or("Invalid image page metadata")
    };
    let page = header("x-jot-export-page")?;
    let total = header("x-jot-export-total")?;
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("Missing PNG data".into());
    };
    if page == 0 || page > total || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Invalid PNG page".into());
    }
    let work = window.state::<Exports>().work(&id)?;
    let path = match work.input.format {
        Format::Pages => work.page_image(page, total),
        Format::Long if total == 1 => work.long_image(),
        _ => return Err("Unexpected PNG data".into()),
    };
    if !work.active() {
        return Err(crate::i18n::t("导出任务已结束").into());
    }
    let bytes = bytes.clone();
    tauri::async_runtime::spawn_blocking({
        let work = work.clone();
        move || {
            if !work.active() {
                return Err(std::io::Error::other("Export cancelled"));
            }
            storage::create_file(&path, &bytes)
        }
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|error| error.to_string())?;
    if work.input.format == Format::Pages {
        {
            let exports = window.state::<Exports>();
            if let Some(entry) = exports
                .state
                .lock()
                .unwrap()
                .tasks
                .iter_mut()
                .find(|entry| entry.task.id == id && entry.task.stage == Stage::Rendering)
            {
                entry.task.pages = Some((page, total));
            }
        }
        publish(window.app_handle());
    }
    Ok(())
}

#[tauri::command]
pub async fn finish_document_export(
    window: WebviewWindow,
    failure: Option<Failure>,
) -> Result<(), String> {
    let id = id_for(&window)?.to_owned();
    let app = window.app_handle();
    if preview::finish(app, &id, failure) {
        close_renderer(app, &id);
        return Ok(());
    }
    if let Some(failure) = failure {
        if app
            .state::<Exports>()
            .work(&id)
            .is_ok_and(|work| work.committing.load(Ordering::Acquire))
        {
            return Ok(());
        }
        finish(app, &id, Err(failure));
    } else {
        let (work, pages) = {
            let exports = app.state::<Exports>();
            let mut state = exports.state.lock().unwrap();
            let entry = state
                .tasks
                .iter_mut()
                .find(|entry| entry.task.id == id)
                .ok_or(crate::i18n::t("导出任务已结束"))?;
            let work = entry.work.clone().ok_or(crate::i18n::t("导出任务已结束"))?;
            if work.committing.swap(true, Ordering::AcqRel) {
                return Ok(());
            }
            if entry.task.stage != Stage::Cancelling {
                entry.task.stage = Stage::Saving;
            }
            (work, entry.task.pages)
        };
        publish(app);
        let result = tauri::async_runtime::spawn_blocking(move || commit(&work, pages)).await;
        let result = match result {
            Ok(Ok(path)) => Ok(path),
            Ok(Err(error)) => {
                eprintln!("Jotiva export save: {error}");
                Err(Failure::Save)
            }
            Err(error) => {
                eprintln!("Jotiva export save task: {error}");
                Err(Failure::Save)
            }
        };
        finish(app, &id, result);
    }
    close_renderer(app, &id);
    Ok(())
}
