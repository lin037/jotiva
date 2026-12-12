use super::*;

#[cfg(windows)]
#[test]
fn markdown_headings_yield_usable_windows_filenames() {
    assert_eq!(note_name("LPT1"), Some("_LPT1".into()));
    assert_eq!(note_name("a?b<c"), Some("a-b-c".into()));
    assert_eq!(note_name("Console"), Some("Console".into()));
}

#[test]
fn card_excerpt_shows_the_opening_without_repeating_the_filename() {
    let mut note = Note {
        id: 1,
        source: String::new(),
        markdown: "# 议程\n\n时间待定\n稍后确认\n- [ ] 之后的待办".into(),
        version: 1,
        updated: 0,
        name: None,
        origin: None,
        location: None,
        file: Some("议程.md".into()),
    };
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        "时间待定\n稍后确认"
    );
    note.markdown = "# 工作任务待办\n- [x] GUI Agent的自定义图表需要优化 @志达哥".into();
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        "工作任务待办\n☑ GUI Agent的自定义图表需要优化 @志达哥"
    );
    note.markdown = "- [ ] 核对连接\n* [X] 更新配置".into();
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        "☐ 核对连接\n☑ 更新配置"
    );
    note.markdown = "PGSQL数据库配置信息\nDEV环境：".into();
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        note.markdown
    );
    note.markdown = "```sh\n- [x] literal".into();
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        note.markdown
    );
    note.file = Some("示例.txt".into());
    note.markdown = "# 示例标记\n- [x] 原文".into();
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        note.markdown
    );
    note.markdown = "独立的一行".into();
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        note.markdown
    );
    note.file = None;
    assert_eq!(
        Entry::unindexed(note.clone(), None).card.excerpt,
        note.markdown
    );
    note.markdown = "字".repeat(150);
    assert_eq!(Entry::unindexed(note, None).card.excerpt, "字".repeat(120));
}

#[test]
fn active_note_search_matches_text_beyond_the_excerpt() {
    let data = tempfile::tempdir().unwrap();
    let mut notes = Notes::load(data.path().to_path_buf()).unwrap();
    let id = notes.new_note(Some(11), "项目".into());
    notes
        .save(
            id,
            0,
            format!("# 纪要\n\n{}\n\n正文末尾的词", "原文".repeat(80)),
        )
        .unwrap();
    let card = notes.card_matching(id, "正文末尾的词").unwrap();
    assert!(!card.excerpt.contains("正文末尾的词"));
    assert!(notes.card_matching(id, "不存在的词").is_none());
    let draft = notes.new_note(None, "Jotiva".into());
    assert!(notes.card_matching(draft, "").is_some());
}

#[test]
fn search_pages_each_destination_without_duplicate_notes() {
    let data = std::env::temp_dir().join(format!(
        "jot-search-groups-{}-{}",
        std::process::id(),
        timestamp()
    ));
    let mut notes = Notes::load(data.clone()).unwrap();
    for host in [Some(11), Some(12), None] {
        for _ in 0..7 {
            let id = notes.new_note(host, "记录".into());
            notes.save(id, 0, format!("WeekLy {id}")).unwrap();
        }
    }
    let first = notes.search(" weekly ", Some(11), 0);
    let second = notes.search("weekly", Some(11), 1);
    assert_eq!(
        (
            first.current.len(),
            first.attached.len(),
            first.documents.len()
        ),
        (7, 5, 0)
    );
    assert!(first.more);
    assert!(!second.more);
    let mut ids = BTreeSet::new();
    for (expected, first, second) in [
        (Some(11), first.current, second.current),
        (Some(12), first.attached, second.attached),
        (None, first.documents, second.documents),
    ] {
        assert_eq!(first.len() + second.len(), 7);
        for card in first.into_iter().chain(second) {
            assert_eq!(notes.host(card.id), expected);
            assert!(ids.insert(card.id));
        }
    }
    assert_eq!(ids.len(), 21);
    assert!(notes.search("", None, 0).current.is_empty());
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn explicit_siblings_are_separate_archived_files_before_typing() {
    let directory = std::env::temp_dir().join(format!("jot-new-siblings-{}", std::process::id()));
    let mut notes = Notes::load(directory.clone()).unwrap();
    let create = |notes: &mut Notes| notes.create_window_note(Some(42), "会议".into()).unwrap();
    let first = create(&mut notes);
    let second = create(&mut notes);
    let first_path = notes.card(first).unwrap().archive_path.unwrap();
    let second_path = notes.card(second).unwrap().archive_path.unwrap();
    assert_ne!(first_path, second_path);
    for path in [&first_path, &second_path] {
        assert_eq!(path.parent(), Some(notes.inbox_directory().as_path()));
        assert_eq!(fs::read_to_string(path).unwrap(), "");
    }
    assert_eq!(
        notes.note(first).unwrap().origin,
        notes.note(second).unwrap().origin
    );
    assert_eq!(notes.host(second), Some(42));
    assert!(!notes.discard_empty(second));
    notes.save(first, 1, "# 会议日程".into()).unwrap();
    assert!(!first_path.exists());
    let renamed = notes.card(first).unwrap().archive_path.unwrap();
    assert_eq!(renamed.file_name().unwrap(), "会议日程.md");
    assert_eq!(fs::read_to_string(second_path).unwrap(), "");
    assert_eq!(notes.saved_on_host(42).count(), 2);
    let reloaded = Notes::load(directory.clone()).unwrap();
    assert_eq!(reloaded.card(first).unwrap().archive_path.unwrap(), renamed);
    assert_eq!(reloaded.card(second).unwrap().version, 1);
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn interrupted_source_close_finishes_on_restart_without_detaching_a_sibling_window() {
    let data = std::env::temp_dir().join(format!(
        "jot-close-interrupted-{}-{}",
        std::process::id(),
        timestamp()
    ));
    let mut notes = Notes::load(data.clone()).unwrap();
    notes.register_source(22, "会议".into()).unwrap();
    notes.register_source(23, "会议".into()).unwrap();
    let first = notes.new_note(Some(22), "会议".into());
    let second = notes.new_note(Some(22), "会议".into());
    let sibling = notes.new_note(Some(23), "会议".into());
    for id in [first, second, sibling] {
        notes.save(id, 0, format!("正文 {id}")).unwrap();
    }
    // Stop with one record committed and one still pointing at the closing source.
    let origin = notes.origin_for_host(22).unwrap();
    let directory = data.join("closing-sources");
    fs::create_dir_all(&directory).unwrap();
    let marker = directory.join(origin.to_string());
    write_json(&marker, &origin).unwrap();
    notes.detach(first).unwrap();
    drop(notes);

    for _ in 0..2 {
        let reopened = Notes::load(data.clone()).unwrap();
        assert!(!marker.exists());
        assert_eq!(reopened.sources()[0].windows.len(), 1);
        for id in [first, second] {
            let note = reopened.note(id).unwrap();
            assert!(note.origin.is_none());
            assert_eq!(note.markdown, format!("正文 {id}"));
        }
        assert!(reopened.note(sibling).unwrap().origin.is_some());
    }
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn closing_notes_and_sources_keeps_documents_and_removes_empty_sources() {
    let data = std::env::temp_dir().join(format!(
        "jot-close-source-{}-{}",
        std::process::id(),
        timestamp()
    ));
    let mut notes = Notes::load(data.clone()).unwrap();
    let key = notes.register_source(22, "会议".into()).unwrap();
    let a = notes.new_note(Some(22), "会议".into());
    let b = notes.new_note(Some(22), "会议".into());
    notes.save(a, 0, "A".into()).unwrap();
    notes.save(b, 0, "B".into()).unwrap();
    let scope = Scope::Source { key: key.clone() };
    let source_ids = |notes: &Notes| {
        notes
            .list("", 0, Some(&scope))
            .items
            .into_iter()
            .map(|c| c.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(source_ids(&notes), [b, a]);
    notes.save(a, 1, "A updated".into()).unwrap();
    // The same source index is rebuilt at startup, including timestamp ties.
    let reopened = Notes::load(data.clone()).unwrap();
    let expected: Vec<_> = notes
        .list("", 0, None)
        .items
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(source_ids(&notes), expected);
    assert_eq!(source_ids(&reopened), expected);
    notes.detach(a).unwrap();
    assert_eq!(source_ids(&notes), [b]);
    assert_eq!(notes.host(b), Some(22));
    assert!(notes.card(a).unwrap().source == "Jotiva");
    notes.close_source(&key).unwrap();
    let notes = Notes::load(data.clone()).unwrap();
    assert!(notes.sources().is_empty());
    assert!(source_ids(&notes).is_empty());
    assert_eq!(notes.note(a).unwrap().markdown, "A updated");
    assert_eq!(notes.note(b).unwrap().markdown, "B");
    assert!(notes.pending_bindings().is_empty());
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn relaunch_restores_only_a_unique_documentless_title() {
    let path = std::env::temp_dir().join(format!("jot-host-relaunch-{}", uuid::Uuid::new_v4()));
    let mut notes = Notes::load(path.clone()).unwrap();
    let first = notes
        .create_window_note(Some(11), "聊天 · 项目".into())
        .unwrap();
    let origin = notes.origin_for_host(11).unwrap();
    let mut candidate = WindowIdentity {
        app: "example.chat".into(),
        instance: Some("old".into()),
        session: Some("old/1".into()),
        document: None,
        ambiguous: false,
        title: None,
    };
    notes.remember(11, candidate.clone()).unwrap();
    let mut notes = Notes::load(path.clone()).unwrap();
    assert_eq!(
        notes.pending_bindings()[&origin].title.as_deref(),
        Some("项目")
    );
    candidate.title = Some("项目".into());
    candidate.session = Some("new/2".into());
    assert!(!notes.restore(origin, 22, &candidate)); // A sibling in the old process.
    candidate.instance = Some("new".into());
    candidate.ambiguous = true;
    assert!(!notes.restore(origin, 22, &candidate));
    candidate.ambiguous = false;
    candidate.document = Some("different document".into());
    assert!(!notes.restore(origin, 22, &candidate));
    candidate.document = None;
    candidate.app = "other.chat".into();
    assert!(!notes.restore(origin, 22, &candidate));
    candidate.app = "example.chat".into();
    assert!(notes.restore(origin, 22, &candidate));
    assert_eq!(notes.host(first), Some(22));
    notes.remember(22, candidate.clone()).unwrap();
    notes.return_to_main(22);
    notes.register_source(33, "聊天 · 项目".into()).unwrap();
    notes.remember(33, candidate.clone()).unwrap();
    assert!(notes.pending_bindings()[&origin].title.is_none());
    candidate.instance = Some("third".into());
    candidate.session = Some("third/4".into());
    assert!(!notes.restore(origin, 44, &candidate));
    fs::remove_dir_all(path).unwrap();
}

#[test]
fn sources_restore_after_restart_without_crossing_same_title_windows() {
    let data = std::env::temp_dir().join(format!(
        "jot-recovery-{}-{}",
        std::process::id(),
        timestamp()
    ));
    let mut notes = Notes::load(data.clone()).unwrap();
    let first = notes.new_note(Some(11), "编辑器 · 同名".into());
    let second = notes.new_note(Some(12), "编辑器 · 同名".into());
    let ordinary = notes.new_note(None, "Jotiva".into());
    for id in [first, second, ordinary] {
        notes.save(id, 0, "正文".into()).unwrap();
    }
    let identity = |session: &str| WindowIdentity {
        app: "test.editor".into(),
        instance: Some("owner".into()),
        session: Some(session.into()),
        document: Some("same-document".into()),
        title: None,
        ambiguous: false,
    };
    notes.remember(11, identity("old-1")).unwrap();
    notes.remember(12, identity("old-2")).unwrap();
    let mut notes = Notes::load(data.clone()).unwrap();
    assert_eq!(
        notes.sources().len(),
        1,
        "ordinary drafts have no window origin"
    );
    assert!(!notes.restore(first, 90, &identity("replacement")));
    assert!(notes.restore(second, 91, &identity("old-2")));
    assert_eq!(notes.host(first), None);
    assert!(notes.restore(first, 92, &identity("old-1")));
    let key = notes.attach_to_host(ordinary, 92, String::new()).unwrap();
    assert_eq!(notes.live_source(&key).unwrap(), 92);
    notes.detach(ordinary).unwrap();
    assert!(notes.host(ordinary).is_none());
    assert_eq!(notes.note(ordinary).unwrap().markdown, "正文");
    assert_eq!(notes.note(ordinary).unwrap().source, "Jotiva");
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn unique_document_restores_all_its_notes_and_never_binds_another_application() {
    let data = std::env::temp_dir().join(format!(
        "jot-document-{}-{}",
        std::process::id(),
        timestamp()
    ));
    let mut notes = Notes::load(data.clone()).unwrap();
    let first = notes.new_note(Some(11), "会议 · 文件".into());
    let second = notes.new_note(Some(11), "会议 · 文件".into());
    for id in [first, second] {
        notes.save(id, 0, "记录".into()).unwrap();
    }
    let mut identity = WindowIdentity {
        app: "test.meeting".into(),
        instance: Some("first-launch".into()),
        session: Some("original".into()),
        document: Some("document".into()),
        title: None,
        ambiguous: false,
    };
    notes.remember(11, identity.clone()).unwrap();
    notes.return_to_main(11);
    identity.session = Some("new".into());
    identity.instance = Some("next-launch".into());
    identity.app = "other".into();
    assert!(!notes.restore(first, 22, &identity));
    identity.app = "test.meeting".into();
    identity.ambiguous = true;
    assert!(!notes.restore(first, 22, &identity));
    identity.ambiguous = false;
    assert!(notes.restore(first, 22, &identity));
    assert_eq!(notes.host(first), Some(22));
    assert_eq!(notes.host(second), Some(22));
    assert_eq!(notes.saved_on_host(22).collect::<Vec<_>>(), [second, first]);
    assert!(notes.pending_bindings().is_empty());
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn many_bindings_keep_a_direct_host_index_and_search_page() {
    let folder = PathBuf::new();
    let mut notes = Notes {
        inbox: PathBuf::new(),
        restore_cache: None,
        recent_files: Some(Vec::new()),
        folder,
        sources_file: PathBuf::new(),
        saved_sources: BTreeMap::new(),
        bindings: BTreeMap::new(),
        source_hosts: HashMap::new(),
        records: HashMap::new(),
        by_path: BTreeMap::new(),
        recent: BTreeSet::new(),
        by_host: HashMap::new(),
        by_origin: HashMap::new(),
        next_id: 1,
        observed_files: HashMap::new(),
        unavailable: BTreeMap::new(),
        last_reconcile: None,
    };
    for id in 1..=10_000 {
        notes.next_id = id + 1;
        notes.insert(
            Note {
                id,
                source: "Test".into(),
                markdown: format!("# Note {id}\n- [ ] Item"),
                version: 1,
                updated: id,
                origin: None,
                name: None,
                location: None,
                file: None,
            },
            Some(id),
        );
    }
    assert_eq!(notes.latest(7_432), Some(7_432));
    assert_eq!(notes.list("", 0, None).items.len(), 40);
    assert!(notes.list("", 0, None).more);
    assert_eq!(notes.list("note 7432", 0, None).items[0].id, 7_432);
    assert_eq!(notes.search("note 7432", None, 0).attached[0].id, 7_432);
    assert!(notes.return_to_main(7_432));
    let offline = notes.search("note 7432", None, 0);
    assert!(offline.attached.is_empty());
    assert_eq!(offline.documents[0].id, 7_432);
    assert_eq!(notes.list("note 7432", 0, None).items[0].id, 7_432);
    assert_eq!(notes.latest(7_432), None);
    assert!(!notes.card(7_432).unwrap().attached);
    assert_eq!(notes.latest(7_433), Some(7_433));
}

#[test]
fn inbox_symlink_cannot_redirect_new_notes_at_runtime_or_on_restart() {
    let root = std::env::temp_dir().join(format!("jot-inbox-redirection-{}", std::process::id()));
    let library = root.join("notes");
    let redirection = root.join("temporary");
    fs::create_dir_all(&redirection).unwrap();
    let mut notes = Notes::load(library.clone()).unwrap();
    let id = notes.new_note(None, "Jotiva".into());
    let inbox = notes.inbox_directory();
    fs::rename(&inbox, root.join("original")).unwrap();
    crate::platform::test_links::directory(&redirection, &inbox).unwrap();
    assert!(notes.save(id, 0, "仍在编辑器".into()).is_err());
    assert!(!notes.metadata_path(id).exists());
    assert!(Notes::load(library).is_err());
    assert_eq!(fs::read_dir(redirection).unwrap().count(), 0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn damaged_note_record_preserves_its_id_and_other_documents_stay_available() {
    let base = std::env::temp_dir().join(format!("jot-damaged-record-{}", std::process::id()));
    let mut notes = Notes::load(base.clone()).unwrap();
    let good = notes.new_note(None, "Jotiva".into());
    notes.save(good, 0, "完好的文件".into()).unwrap();
    // Cross several restore batches with valid records on both sides of a damaged one.
    let mut fixture = notes.note(good).unwrap();
    for id in 2..=300 {
        fixture.id = id;
        fixture.file = Some(base.join(format!("{id}.md")));
        fixture.location = None;
        write_json(&notes.metadata_path(id), &fixture).unwrap();
    }
    fs::write(base.join("180.json"), b"broken").unwrap();
    fs::write(base.join("420.json"), b"broken").unwrap();
    let mut reopened = Notes::load(base.clone()).unwrap();
    assert_eq!(
        reopened.refresh_from_disk(good).unwrap().0.markdown,
        "完好的文件"
    );
    let new_id = reopened.new_note(None, "Jotiva".into());
    assert!(new_id > 420);
    assert_eq!(reopened.records.len(), 300);
    assert!(reopened.note(180).is_none());
    assert!(reopened.note(300).is_some());
    reopened.save(new_id, 0, "新文件".into()).unwrap();
    assert_eq!(fs::read(base.join("420.json")).unwrap(), b"broken");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn saved_draft_survives_restart_and_stale_write() {
    let folder =
        std::env::temp_dir().join(format!("jot-notes-{}-{}", std::process::id(), timestamp()));
    let mut notes = Notes::load(folder.clone()).unwrap();
    let id = notes.new_note(Some(42), "会议".into());
    assert_eq!(notes.save(id, 0, "# 会后\n- [ ] 核对".into()).unwrap(), 1);
    assert!(notes.save(id, 0, "旧内容".into()).is_err());
    notes.discard_empty(id);
    assert_eq!(notes.latest(42), Some(id));
    let restarted = Notes::load(folder.clone()).unwrap();
    assert_eq!(restarted.note(id).unwrap().markdown, "# 会后\n- [ ] 核对");
    assert_eq!(restarted.host(id), None);
    assert_eq!(restarted.card(id).unwrap().source, "会议");
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn discarded_empty_draft_releases_its_host_entry() {
    let mut notes = Notes {
        inbox: PathBuf::new(),
        restore_cache: None,
        recent_files: Some(Vec::new()),
        folder: PathBuf::new(),
        sources_file: PathBuf::new(),
        saved_sources: BTreeMap::new(),
        bindings: BTreeMap::new(),
        source_hosts: HashMap::new(),
        records: HashMap::new(),
        by_path: BTreeMap::new(),
        recent: BTreeSet::new(),
        by_host: HashMap::new(),
        by_origin: HashMap::new(),
        next_id: 1,
        observed_files: HashMap::new(),
        unavailable: BTreeMap::new(),
        last_reconcile: None,
    };
    let id = notes.new_note(Some(42), "会议".into());
    assert_eq!(notes.latest(42), Some(id));
    assert!(notes.discard_empty(id));
    assert!(notes.by_host.is_empty());
    assert!(notes.recent.is_empty());
    assert!(notes.note(id).is_none());
}

#[test]
fn moving_an_empty_quick_note_binds_the_same_draft_until_its_first_save() {
    let directory = std::env::temp_dir().join(format!("jot-empty-drag-{}", std::process::id()));
    let mut notes = Notes::load(directory.clone()).unwrap();
    let id = notes.new_note(Some(12), "会议 A".into());
    notes.attach_to_host(id, 24, "会议 B".into()).unwrap();
    assert_eq!(notes.latest(12), None);
    assert_eq!(notes.latest(24), Some(id));
    assert!(!notes.metadata_path(id).exists());
    assert_eq!(notes.disk_path(id), None);
    notes.save(id, 0, "改到 B 开会".into()).unwrap();
    let saved = Notes::load(directory.clone()).unwrap().note(id).unwrap();
    assert_eq!(saved.source, "会议 B");
    assert_eq!(
        fs::read_to_string(saved.disk_path().unwrap()).unwrap(),
        "改到 B 开会"
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn disk_document_keeps_its_identity_permissions_and_conflict_guard() {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    let data = std::env::temp_dir().join(format!("jot-original-{}", std::process::id()));
    let library = data.join("notes");
    let mut notes = Notes::load(library.clone()).unwrap();
    let path = data.join("meeting.md");
    fs::write(&path, "# 标题\r\n正文\r\n").unwrap();
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let id = notes.open_file(&path).unwrap();
    assert_eq!(notes.card(id).unwrap().title, "meeting.md");
    assert!(
        notes
            .list("", 0, Some(&Scope::Folder { id: None }))
            .items
            .is_empty()
    );
    notes.attach_to_host(id, 22, "会议 · 讨论".into()).unwrap();
    assert_eq!(notes.save(id, 1, "# 标题\n改动\n".into()).unwrap(), 2);
    assert_eq!(fs::read_to_string(&path).unwrap(), "# 标题\r\n改动\r\n");
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::write(&path, "外部修改").unwrap();
    assert!(notes.save(id, 2, "未保存编辑".into()).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "外部修改");
    let mut notes = Notes::load(library).unwrap();
    assert_eq!(notes.open_file(&data.join("./meeting.md")).unwrap(), id);
    assert_eq!(notes.note(id).unwrap().version, 3);
    let (note, changed) = notes.refresh_from_disk(id).unwrap();
    assert_eq!(note.markdown, "外部修改");
    assert!(!changed);
    fs::write(&path, "切回之前在别处修改").unwrap();
    let (note, changed) = notes.refresh_from_disk(id).unwrap();
    assert!(changed);
    assert_eq!(note.version, 4);
    assert_eq!(note.markdown, "切回之前在别处修改");
    assert!(!notes.refresh_from_disk(id).unwrap().1);
    assert!(notes.move_to(id, None).is_err());
    assert!(path.is_file());
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn opening_an_archived_path_reuses_the_archived_note() {
    let data = std::env::temp_dir().join(format!("jot-open-archive-{}", std::process::id()));
    let mut notes = Notes::load(data.join("notes")).unwrap();
    let id = notes.new_note(None, "Jotiva".into());
    notes.save(id, 0, "# 归档记录".into()).unwrap();
    let folder = Folder {
        id: 1,
        name: "归档".into(),
        classify: true,
        description: String::new(),
        path: fs::canonicalize(&data).unwrap(),
    };
    let file = notes.move_to(id, Some(&folder)).unwrap().path.unwrap();
    assert_eq!(notes.open_file(&file).unwrap(), id);
    assert!(notes.note(id).unwrap().file.is_none());
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn moving_and_editing_writes_markdown_without_overwriting_other_files() {
    let data =
        std::env::temp_dir().join(format!("jot-move-{}-{}", std::process::id(), timestamp()));
    let destination = data.join("研究");
    fs::create_dir_all(&destination).unwrap();
    let untouched = destination.join("任务.md");
    fs::write(&untouched, "已有的文件").unwrap();
    let folder = Folder {
        id: 1,
        name: "研究".into(),
        classify: true,
        description: "研究任务".into(),
        path: fs::canonicalize(destination).unwrap(),
    };
    let mut notes = Notes::load(data.join("notes")).unwrap();
    let id = notes.new_note(Some(5), "会议 · 总结".into());
    assert_eq!(notes.save(id, 0, "# 任务".into()).unwrap(), 1);
    assert_eq!(
        notes
            .list("", 0, Some(&Scope::Folder { id: None }))
            .items
            .len(),
        1
    );
    let saved = notes.move_to(id, Some(&folder)).unwrap().path.unwrap();
    assert_eq!(fs::read_to_string(&untouched).unwrap(), "已有的文件");
    assert_eq!(fs::read_to_string(&saved).unwrap(), "# 任务");
    assert_eq!(notes.save(id, 1, "# 任务\n更新".into()).unwrap(), 2);
    assert_eq!(fs::read_to_string(&saved).unwrap(), "# 任务\n更新");
    let mut notes = Notes::load(data.join("notes")).unwrap();
    assert_eq!(
        notes
            .list("", 0, Some(&Scope::Folder { id: Some(1) }))
            .items[0]
            .id,
        id
    );
    let moved = notes.move_to(id, None).unwrap();
    assert!(moved.warning.is_none() && !saved.exists());
    assert_eq!(notes.note(id).unwrap().markdown, "# 任务\n更新");
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn distinct_windows_keep_separate_sources_after_detaching() {
    let data = std::env::temp_dir().join(format!(
        "jot-sources-{}-{}",
        std::process::id(),
        timestamp()
    ));
    let mut notes = Notes::load(data.clone()).unwrap();
    let a = notes.new_note(Some(1), "浏览器 · 文档".into());
    let b = notes.new_note(Some(1), "浏览器 · 文档".into());
    let c = notes.new_note(Some(2), "浏览器 · 文档".into());
    for id in [a, b, c] {
        notes.save(id, 0, format!("# 记录 {id}")).unwrap();
    }
    notes.return_to_main(1);
    let sources = notes.sources();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].windows.len(), 2);
    let key = sources[0].windows[0].key.clone();
    let page = notes.list("", 0, Some(&Scope::Source { key }));
    assert_eq!(page.items.len(), 2);
    assert!(page.items.iter().all(|card| !card.attached));
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn registered_source_stays_available_without_a_live_window() {
    let data = std::env::temp_dir().join(format!(
        "jot-register-{}-{}",
        std::process::id(),
        timestamp()
    ));
    let mut notes = Notes::load(data.clone()).unwrap();
    let key = notes.register_source(22, "会议 · 项目评审".into()).unwrap();
    assert_eq!(notes.sources()[0].windows[0].key, key);
    assert_eq!(
        notes
            .register_source(22, "会议 · 修改后的标题".into())
            .unwrap(),
        key
    );
    let id = notes.new_at_source(&key).unwrap();
    assert_eq!(notes.host(id), Some(22));
    assert!(notes.return_to_main(22));
    assert!(notes.discard_empty(id));
    let mut notes = Notes::load(data.clone()).unwrap();
    let offline = notes.new_at_source(&key).unwrap();
    notes.save(offline, 0, "会后补记".into()).unwrap();
    assert_eq!(notes.host(offline), None);
    assert_eq!(notes.sources()[0].windows[0].key, key);
    let page = notes.list("", 0, Some(&Scope::Source { key }));
    assert_eq!(page.items[0].id, offline);
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn an_archived_note_can_follow_a_new_window_without_rewriting_the_file() {
    let data =
        std::env::temp_dir().join(format!("jot-attach-{}-{}", std::process::id(), timestamp()));
    let library = data.join("notes");
    let mut notes = Notes::load(library.clone()).unwrap();
    let first = notes.new_note(Some(21), "会议 · 朝会".into());
    notes.save(first, 0, "# 会后跟进".into()).unwrap();
    let sibling = notes.new_note(Some(21), "会议 · 朝会".into());
    notes.save(sibling, 0, "# 会议议程".into()).unwrap();
    let folder = Folder {
        id: 1,
        name: "会议".into(),
        classify: true,
        description: String::new(),
        path: fs::canonicalize(&data).unwrap(),
    };
    let path = notes.move_to(first, Some(&folder)).unwrap().path.unwrap();
    let original = notes.records[&first].source_key.clone();
    let target = notes.register_source(22, "浏览器 · 方案".into()).unwrap();

    assert_eq!(
        notes
            .attach_to_host(first, 22, "浏览器 · 新标题".into())
            .unwrap(),
        target
    );
    assert_eq!(notes.latest(21), Some(sibling));
    assert_eq!(notes.latest(22), Some(first));
    assert!(
        notes
            .list("", 0, Some(&Scope::Source { key: original }))
            .items
            .iter()
            .all(|card| card.id == sibling)
    );
    assert_eq!(notes.note(first).unwrap().version, 1);
    assert_eq!(fs::read_to_string(&path).unwrap(), "# 会后跟进");
    assert!(
        notes
            .sources()
            .iter()
            .all(|group| group.windows[0].attached)
    );

    assert!(notes.return_to_main(22));
    assert!(!notes.card(first).unwrap().attached);
    let mut notes = Notes::load(library).unwrap();
    assert_eq!(notes.card(first).unwrap().source, "浏览器 · 方案");
    assert_eq!(notes.note(first).unwrap().location.unwrap().path, path);
    assert!(
        notes
            .sources()
            .iter()
            .all(|group| !group.windows[0].attached)
    );
    let new_source = notes
        .attach_to_host(first, 31, "浏览器 · 方案".into())
        .unwrap();
    assert_ne!(target, new_source);
    assert_eq!(notes.host(first), Some(31));
    assert_eq!(notes.note(first).unwrap().markdown, "# 会后跟进");
    fs::remove_dir_all(data).unwrap();
}

#[test]
fn startup_finishes_an_interrupted_first_save_and_reuses_the_published_file() {
    let root = std::env::temp_dir().join(format!("jot-first-save-{}", uuid::Uuid::new_v4()));
    let mut notes = Notes::load(root.clone()).unwrap();
    let id = notes.new_note(None, "Jotiva".into());
    let mut draft = notes.note(id).unwrap();
    draft.markdown = "# First save\n\nBody".into();
    draft.version = 1;
    write_json(&notes.metadata_path(id), &draft).unwrap();
    let stage = root.join(format!(".{id}.inbox"));
    fs::write(&stage, &draft.markdown).unwrap();
    let path = notes.inbox_directory().join("First save.md");
    fs::hard_link(&stage, &path).unwrap();
    drop(notes);

    for _ in 0..2 {
        let notes = Notes::load(root.clone()).unwrap();
        assert_eq!(notes.disk_path(id), Some(path.as_path()));
        assert_eq!(fs::read_to_string(&path).unwrap(), draft.markdown);
        assert_eq!(fs::read_dir(notes.inbox_directory()).unwrap().count(), 1);
        assert!(!stage.exists());
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn startup_relinks_only_an_unclaimed_legacy_inbox_file_with_matching_content() {
    let root = std::env::temp_dir().join(format!("jot-legacy-inbox-{}", uuid::Uuid::new_v4()));
    let mut notes = Notes::load(root.clone()).unwrap();
    let inbox = notes.inbox_directory();
    let legacy = inbox.with_file_name("其他");
    fs::create_dir(&legacy).unwrap();
    let fixture = |notes: &mut Notes, name: &str| {
        let id = notes.new_note(None, "Jotiva".into());
        let mut note = notes.note(id).unwrap();
        note.markdown = format!("Body of {name}");
        note.version = 1;
        note.location = Some(NoteLocation {
            folder: None,
            path: legacy.join(name),
        });
        write_json(&notes.metadata_path(id), &note).unwrap();
        fs::write(inbox.join(name), &note.markdown).unwrap();
        id
    };
    let moved = fixture(&mut notes, "Moved.md");
    let old_duplicate = fixture(&mut notes, "Duplicate.md");
    let new_duplicate = notes.open_file(&inbox.join("Duplicate.md")).unwrap();
    let changed = fixture(&mut notes, "Changed.md");
    fs::write(inbox.join("Changed.md"), "Different file").unwrap();
    drop(notes);

    let mut notes = Notes::load(root.clone()).unwrap();
    assert_eq!(notes.open_file(&inbox.join("Moved.md")).unwrap(), moved);
    assert_eq!(
        notes.disk_path(new_duplicate),
        Some(inbox.join("Duplicate.md").as_path())
    );
    assert_eq!(
        notes.disk_path(old_duplicate),
        Some(legacy.join("Duplicate.md").as_path())
    );
    assert!(
        notes
            .recovery_notes()
            .iter()
            .any(|note| note.id == old_duplicate && note.matching_inbox_id == Some(new_duplicate))
    );
    assert_eq!(
        notes.disk_path(changed),
        Some(legacy.join("Changed.md").as_path())
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn file_backed_records_keep_metadata_and_index_current_markdown() {
    let root = std::env::temp_dir().join(format!("jot-file-records-{}", uuid::Uuid::new_v4()));
    let mut notes = Notes::load(root.clone()).unwrap();
    let path = root.join("external.md");
    fs::write(&path, "original body").unwrap();
    let id = notes.open_file(&path).unwrap();
    // Simulate the record format written by earlier versions.
    write_json(&notes.metadata_path(id), &notes.note(id).unwrap()).unwrap();
    drop(notes);

    let mut notes = Notes::load(root.clone()).unwrap();
    let record: record::StoredNote =
        serde_json::from_slice(&fs::read(notes.metadata_path(id)).unwrap()).unwrap();
    assert!(record.note.markdown.is_empty() && record.disk_hash.is_some());
    assert_eq!(notes.list("original body", 0, None).items[0].id, id);

    fs::write(&path, "changed outside").unwrap();
    assert!(notes.reconcile_disk());
    assert!(notes.list("original body", 0, None).items.is_empty());
    assert_eq!(notes.list("changed outside", 0, None).items[0].id, id);
    assert!(notes.save(id, 1, "stale editor".into()).is_err());
    assert_eq!(notes.save(id, 2, "saved in app".into()).unwrap(), 3);
    let record: record::StoredNote =
        serde_json::from_slice(&fs::read(notes.metadata_path(id)).unwrap()).unwrap();
    assert!(record.note.markdown.is_empty() && record.disk_hash.is_some());
    assert_eq!(fs::read_to_string(&path).unwrap(), "saved in app");

    fs::write(&path, "changed while closed").unwrap();
    drop(notes);
    let notes = Notes::load(root.clone()).unwrap();
    assert_eq!(notes.note(id).unwrap().version, 4);
    assert_eq!(notes.list("changed while closed", 0, None).items[0].id, id);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unavailable_records_can_preserve_text_relink_or_restore_and_are_not_searchable() {
    let root = std::env::temp_dir().join(format!("jot-recovery-{}", uuid::Uuid::new_v4()));
    let mut notes = Notes::load(root.clone()).unwrap();
    let original = root.join("external.md");
    let moved = root.join("moved.md");
    fs::write(&original, "recoverable text").unwrap();
    let id = notes.open_file(&original).unwrap();
    assert!(notes.forget_recovery(id).is_err());
    fs::rename(&original, &moved).unwrap();
    assert!(notes.reconcile_disk());
    assert!(!notes.reconcile_disk());
    assert!(notes.list("recoverable text", 0, None).items.is_empty());
    assert!(
        notes
            .search("recoverable text", None, 0)
            .documents
            .is_empty()
    );
    assert!(notes.recovery_notes()[0].has_snapshot);
    drop(notes);

    let mut notes = Notes::load(root.clone()).unwrap();
    assert!(notes.recovery_notes()[0].has_snapshot);
    let restored = notes.restore_recovery(id).unwrap();
    let restored_path = notes.disk_path(restored).unwrap();
    assert_eq!(
        fs::read_to_string(restored_path).unwrap(),
        "recoverable text"
    );
    assert_eq!(notes.recovery_notes()[0].id, id);
    let restored_path = restored_path.to_path_buf();
    assert!(notes.locate_recovery(id, &restored_path).is_err());
    notes.locate_recovery(id, &moved).unwrap();
    assert_eq!(notes.open_file(&moved).unwrap(), id);
    assert!(notes.recovery_notes().is_empty());
    assert!(!original.exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn offline_disappearance_without_a_snapshot_is_listed_and_forgetting_retires_id() {
    let root = std::env::temp_dir().join(format!("jot-missing-offline-{}", uuid::Uuid::new_v4()));
    let mut notes = Notes::load(root.clone()).unwrap();
    let original = root.join("offline.md");
    let moved = root.join("offline-moved.md");
    fs::write(&original, "original body").unwrap();
    let id = notes.open_file(&original).unwrap();
    drop(notes);

    fs::rename(&original, &moved).unwrap();
    let mut notes = Notes::load(root.clone()).unwrap();
    assert_eq!(notes.recovery_notes()[0].id, id);
    assert!(!notes.recovery_notes()[0].has_snapshot);
    assert!(notes.restore_recovery(id).is_err());
    notes.forget_recovery(id).unwrap();
    assert_eq!(fs::read_to_string(&moved).unwrap(), "original body");
    assert!(!notes.metadata_path(id).exists());
    drop(notes);
    let mut notes = Notes::load(root.clone()).unwrap();
    assert!(notes.open_file(&moved).unwrap() > id);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn deferred_compaction_preserves_newer_edits_and_recovery_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("notes");
    let mut notes = Notes::load(root.clone()).unwrap();
    let file = dir.path().join("external.md");
    fs::write(&file, "legacy copy").unwrap();
    let id = notes.open_file(&file).unwrap();
    let path = notes.metadata_path(id);
    write_json(&path, &notes.note(id).unwrap()).unwrap();
    drop(notes);
    let original = fs::read(&path).unwrap();

    // Closing immediately can abandon a queued job. A restart must discover it again.
    let (_, first) = Notes::load_cached(root.clone(), None).unwrap();
    assert_eq!(first.legacy.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), original);
    let (notes, pending) = Notes::load_cached(root.clone(), None).unwrap();
    let job = &pending.legacy[0];
    let stage = |notes: &Notes, job: &store::Compaction| {
        let (target, bytes) = job.prepare(notes).unwrap();
        assert_eq!(target, path);
        crate::storage::stage_atomic(&target, &bytes).unwrap()
    };
    let staged = stage(&notes, job);
    let temporary = staged.to_path_buf();
    fs::write(&file, "changed outside").unwrap();
    job.publish(&notes, staged).unwrap();
    assert!(!temporary.exists());
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read_to_string(&file).unwrap(), "changed outside");
    fs::write(&file, "legacy copy").unwrap();

    // Change just the JSON after staging. The writer must not undo that change.
    let (reopened, pending) = Notes::load_cached(root.clone(), None).unwrap();
    let staged = stage(&reopened, &pending.legacy[0]);
    fs::write(&path, "new metadata").unwrap();
    pending.legacy[0].publish(&reopened, staged).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new metadata");

    fs::write(&path, original).unwrap();
    let (mut fresh, pending) = Notes::load_cached(root.clone(), None).unwrap();
    let staged = stage(&fresh, &pending.legacy[0]);
    fresh.save(id, 1, "saved in editor".into()).unwrap();
    let saved = fs::read(&path).unwrap();
    pending.legacy[0].publish(&fresh, staged).unwrap();
    assert_eq!(fs::read(&path).unwrap(), saved);
    assert_eq!(fs::read_to_string(&file).unwrap(), "saved in editor");
}
