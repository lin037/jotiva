use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::{self, Write},
    process::{Command, Stdio},
    time::Instant,
};

const PAYLOAD_LIMIT: usize = 64 * 1024 * 1024;
const CONVERSION_TIMEOUT: Duration = Duration::from_secs(120);
const PANDOC_FORMAT: &str = "html+tex_math_single_backslash-raw_html";

#[derive(Deserialize)]
pub struct SemanticPayload {
    pub(super) html: String,
    pub(super) media: Vec<String>,
}

pub(super) fn pandoc() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "pandoc.exe"
    } else {
        "pandoc"
    };
    let fallback: &[&str] = if cfg!(target_os = "macos") {
        &["/opt/homebrew/bin", "/usr/local/bin"]
    } else if cfg!(target_os = "linux") {
        &["/usr/bin"]
    } else {
        &[]
    };
    let paths = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&paths)
        .chain(fallback.iter().map(PathBuf::from))
        .filter(|path| path.is_absolute())
        .map(|path| path.join(name))
        .find(|path| path.is_file())
}

#[tauri::command]
pub async fn choose_export_reference(window: WebviewWindow) -> Result<Option<String>, String> {
    if !can_export(&window) {
        return Err(crate::i18n::t("无法导出文档").into());
    }
    crate::platform::choose_docx().await
}

#[tauri::command]
pub async fn read_export_asset(
    window: WebviewWindow,
    destination: String,
) -> Result<Option<String>, String> {
    let work = window.state::<Exports>().work(id_for(&window)?)?;
    if !work.input.format.semantic() || !work.active() {
        return Ok(None);
    }
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::images::read_note_image(&app, work.input.note_id, &destination)
            .map(|(mime, data)| format!("data:{mime};base64,{}", STANDARD.encode(data)))
    })
    .await
    .map_err(|error| error.to_string())
}

#[derive(Debug)]
pub(super) enum ConversionError {
    Io(io::Error),
    MissingData,
}

impl From<io::Error> for ConversionError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn convert(
    executable: &Path,
    folder: &Path,
    args: &[&str],
    work: &Work,
) -> Result<(), ConversionError> {
    let mut command = Command::new(executable);
    command
        .current_dir(folder)
        .args(["--sandbox", "--from", PANDOC_FORMAT, "document.html"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            // Some distribution builds store the Word templates outside the sandbox.
            // Pandoc reports missing data files as exit code 97. Never retry without --sandbox.
            return match status.code() {
                Some(0) => Ok(()),
                Some(97) => Err(ConversionError::MissingData),
                _ => Err(io::Error::other(format!("Pandoc exited with {status}")).into()),
            };
        }
        if !work.active() || start.elapsed() > CONVERSION_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("Pandoc interrupted").into());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn write_project(work: &Work, folder: &Path, media: Vec<String>) -> io::Result<()> {
    let mut archive = zip::ZipWriter::new(fs::File::create(work.semantic_file())?);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for name in ["main.tex", "body.tex"] {
        archive.start_file(name, options)?;
        io::copy(&mut fs::File::open(folder.join(name))?, &mut archive)?;
    }
    for (index, image) in media.into_iter().enumerate() {
        if !work.active() {
            return Err(io::Error::other("Export cancelled"));
        }
        let data = STANDARD.decode(image).map_err(io::Error::other)?;
        if !data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(io::Error::other("Invalid export image"));
        }
        archive.start_file(format!("media/{}.png", index + 1), options)?;
        archive.write_all(&data)?;
    }
    archive.finish()?;
    Ok(())
}

pub(super) fn render(
    executable: &Path,
    work: &Work,
    payload: SemanticPayload,
) -> Result<(), ConversionError> {
    if payload
        .media
        .iter()
        .try_fold(payload.html.len(), |size, image| {
            size.checked_add(image.len())
        })
        .is_none_or(|size| size > PAYLOAD_LIMIT)
    {
        return Err(io::Error::other("Export content exceeds the size limit").into());
    }
    let folder = work.scratch.path();
    fs::write(folder.join("document.html"), payload.html)?;
    match work.input.format {
        Format::Docx => {
            let mut args = vec!["--to=docx", "--output=document.docx"];
            if let Some(template) = work.input.reference_doc.as_ref() {
                if !template
                    .extension()
                    .and_then(|value| value.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("docx"))
                    || !fs::metadata(template).is_ok_and(|metadata| {
                        metadata.is_file() && metadata.len() <= PAYLOAD_LIMIT as u64
                    })
                {
                    return Err(io::Error::other("Invalid Word reference document").into());
                }
                fs::copy(template, folder.join("reference.docx"))?;
                args.push("--reference-doc=reference.docx");
            }
            convert(executable, folder, &args, work)
        }
        Format::Latex => {
            convert(
                executable,
                folder,
                &["--to=latex", "--output=body.tex"],
                work,
            )?;
            let mut args = vec![
                "--to=latex",
                "--output=main.tex",
                "--standalone",
                "--variable=documentclass:ctexart",
                "--variable=classoption:fontset=fandol",
                "--variable=papersize:a4",
            ];
            if work.input.layout.paper_style {
                args.extend([
                    "--number-sections",
                    "--variable=geometry:margin=25mm",
                    "--variable=fontsize:11pt",
                    "--variable=linestretch:1.5",
                ]);
            }
            convert(executable, folder, &args, work)?;
            write_project(work, folder, payload.media).map_err(Into::into)
        }
        _ => Err(io::Error::other("Unexpected semantic export format").into()),
    }
}

#[tauri::command]
pub async fn write_semantic_export(
    window: WebviewWindow,
    payload: SemanticPayload,
) -> Result<(), Failure> {
    let id = id_for(&window).map_err(|_| Failure::Render)?;
    let work = window
        .state::<Exports>()
        .work(id)
        .map_err(|_| Failure::Render)?;
    if !work.input.format.semantic() || !work.active() {
        return Err(Failure::Render);
    }
    let executable = pandoc().ok_or(Failure::PandocMissing)?;
    {
        let exports = window.state::<Exports>();
        let mut state = exports.state.lock().unwrap();
        let entry = state
            .tasks
            .iter_mut()
            .find(|entry| entry.task.id == id && entry.task.stage == Stage::Layout)
            .ok_or(Failure::Render)?;
        entry.task.stage = Stage::Rendering;
    }
    publish(window.app_handle());
    tauri::async_runtime::spawn_blocking(move || render(&executable, &work, payload))
        .await
        .map_err(|_| Failure::Render)?
        .map_err(|error| match error {
            ConversionError::MissingData => Failure::PandocDataMissing,
            ConversionError::Io(error) => {
                eprintln!("Jotiva semantic export: {error}");
                Failure::Render
            }
        })
}
