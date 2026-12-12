use super::*;

fn work(format: Format, destination: PathBuf) -> Work {
    Work {
        input: Arc::new(ExportInput {
            note_id: 7,
            source: "# A document".into(),
            title: "A document".into(),
            appearance: None,
            layout: Layout {
                width: 210.0,
                height: 297.0,
                margin: 17.0,
                leading: 1.55,
                heading: 1.0,
                font_size: 11.0,
                columns: 1,
                long_scale: None,
                paper_style: false,
            },
            format,
            reference_doc: None,
        }),
        destination,
        replace: false,
        scratch: tempfile::tempdir().unwrap(),
        cancelled: false.into(),
        claimed: false.into(),
        committing: false.into(),
        printing: tokio::sync::Mutex::new(()),
        prepared_pdf: false,
    }
}

fn enqueue(manager: &Exports, id: &str, work: Arc<Work>) {
    manager.state.lock().unwrap().tasks.push_front(Entry {
        task: Task {
            id: id.into(),
            title: work.input.title.clone(),
            format: work.input.format,
            stage: Stage::Layout,
            pages: None,
            failure: None,
        },
        work: Some(work),
        retry: None,
        output: None,
    });
}

#[test]
fn cancellation_releases_only_its_own_job_and_success_remembers_the_parent() {
    let files = tempfile::tempdir().unwrap();
    let parent = files.path().canonicalize().unwrap();
    let directory = parent.join("export-directory.json");
    let first = Arc::new(work(Format::Long, parent.join("a.png")));
    let second = Arc::new(work(Format::Pdf, parent.join("a.pdf")));
    let manager = Exports::load(directory.clone());
    enqueue(&manager, "first", first.clone());
    enqueue(&manager, "second", second.clone());
    first.cancelled.store(true, Ordering::Release);
    assert!(manager.finish("first", Err(Failure::Render)));
    assert!(manager.work("first").is_err());
    assert!(manager.work("second").is_ok());
    assert_eq!(manager.tasks()[1].stage, Stage::Cancelled);
    assert!(!directory.exists());

    fs::write(second.pdf(), b"%PDF-1.7").unwrap();
    assert!(manager.finish("second", Ok(commit(&second, None).unwrap())));
    assert_eq!(manager.tasks()[0].stage, Stage::Done);
    assert_eq!(
        Exports::load(directory).state.lock().unwrap().directory,
        Some(parent)
    );
}

#[test]
fn the_latest_result_stays_available_when_an_older_job_finishes() {
    let files = tempfile::tempdir().unwrap();
    let parent = files.path();
    let manager = Exports::load(parent.join("export-directory.json"));
    let slow = Arc::new(work(Format::Pdf, parent.join("slow.pdf")));
    enqueue(&manager, "slow", slow);
    for seq in 0..=RECENT_RESULTS_LIMIT {
        let id = seq.to_string();
        enqueue(
            &manager,
            &id,
            Arc::new(work(Format::Pdf, parent.join(format!("{seq}.pdf")))),
        );
        assert!(manager.finish(&id, Err(Failure::Save)));
    }
    assert_eq!(manager.tasks().len(), RECENT_RESULTS_LIMIT + 1);
    assert!(manager.finish("slow", Err(Failure::Save)));
    let tasks = manager.tasks();
    assert_eq!(tasks.len(), RECENT_RESULTS_LIMIT);
    assert_eq!(tasks[0].id, "slow");
    assert_eq!(tasks[0].stage, Stage::Failed);
}

#[test]
fn page_filenames_keep_lexical_order_for_long_exports() {
    let pages = work(Format::Pages, "pages".into());
    let names: Vec<_> = [1, 12, 99, 100, 101]
        .into_iter()
        .map(|page| pages.page_image(page, 101))
        .collect();
    assert_eq!(names[0].file_name().unwrap(), "001.png");
    assert!(names.is_sorted());
}

#[test]
fn cancelled_or_incomplete_exports_do_not_publish_or_replace_files() {
    let files = tempfile::tempdir().unwrap();
    let parent = files.path().canonicalize().unwrap();
    let destination = parent.join("existing.pdf");
    fs::write(&destination, b"old").unwrap();
    let pdf = work(Format::Pdf, destination.clone());
    fs::write(pdf.pdf(), b"%PDF-1.7").unwrap();
    assert!(commit(&pdf, None).is_err());
    assert_eq!(fs::read(destination).unwrap(), b"old");

    let images = work(Format::Pages, parent.join("pages"));
    fs::create_dir(images.images()).unwrap();
    fs::write(images.images().join("01.png"), b"page 1").unwrap();
    assert!(commit(&images, Some((2, 2))).is_err());
    assert!(!images.destination.exists());
    fs::write(images.images().join("02.png"), b"page 2").unwrap();
    images.cancelled.store(true, Ordering::Release);
    assert!(commit(&images, Some((2, 2))).is_err());
    assert!(!images.destination.exists());
    images.cancelled.store(false, Ordering::Release);
    let output = commit(&images, Some((2, 2))).unwrap();
    assert_eq!(fs::read(output.join("01.png")).unwrap(), b"page 1");
    assert_eq!(fs::read(output.join("02.png")).unwrap(), b"page 2");
}

#[test]
#[ignore = "requires a local Pandoc installation"]
fn pandoc_preserves_editable_equations_and_embeds_assets() {
    use std::io::Read;
    let pandoc = semantic::pandoc().expect("Pandoc");
    let files = tempfile::tempdir().unwrap();
    let destination = files.path().canonicalize().unwrap();
    let html = r#"<h1>中文论文</h1><p>Equation \(x^2\).</p>
        <table><thead><tr><th>Title</th></tr></thead><tbody><tr><td>Cell</td></tr></tbody></table>"#;
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a61sAAAAASUVORK5CYII=";
    let word = work(Format::Docx, destination.join("output.docx"));
    semantic::render(
        &pandoc,
        &word,
        semantic::SemanticPayload {
            html: format!(r#"{html}<p><img src="data:image/png;base64,{png}" alt="Image" /></p>"#),
            media: vec![],
        },
    )
    .unwrap();
    let mut archive =
        zip::ZipArchive::new(fs::File::open(commit(&word, None).unwrap()).unwrap()).unwrap();
    let mut document = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    assert!(
        document.contains("<m:oMath>")
            && document.contains("<w:tbl>")
            && document.contains("中文论文")
    );
    assert!(
        archive
            .file_names()
            .any(|name| name.is_ok_and(|name| name.starts_with("word/media/")))
    );

    let latex = work(Format::Latex, destination.join("output.zip"));
    semantic::render(
        &pandoc,
        &latex,
        semantic::SemanticPayload {
            html: format!(r#"{html}<p><img src="media/1.png" alt="Image" /></p>"#),
            media: vec![png.into()],
        },
    )
    .unwrap();
    let mut archive =
        zip::ZipArchive::new(fs::File::open(commit(&latex, None).unwrap()).unwrap()).unwrap();
    let mut document = String::new();
    archive
        .by_name("main.tex")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    assert!(document.contains("{ctexart}") && document.contains("中文论文"));
    let mut body = String::new();
    archive
        .by_name("body.tex")
        .unwrap()
        .read_to_string(&mut body)
        .unwrap();
    assert!(body.contains("x^2") && body.contains("media/1.png") && body.contains("Cell"));
    let mut signature = [0; 8];
    archive
        .by_name("media/1.png")
        .unwrap()
        .read_exact(&mut signature)
        .unwrap();
    assert_eq!(&signature, b"\x89PNG\r\n\x1a\n");
}

#[test]
fn a3_and_four_columns_are_valid_in_both_orientations() {
    let mut layout = work(Format::Pdf, PathBuf::new()).input.layout;
    layout.height = 420.0;
    layout.width = 297.0;
    layout.columns = 4;
    assert!(layout.valid());
    std::mem::swap(&mut layout.width, &mut layout.height);
    assert!(layout.valid());
    layout.columns = 5;
    assert!(!layout.valid());
    layout.columns = 0;
    assert!(!layout.valid());
}
