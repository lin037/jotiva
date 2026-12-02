use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
};

#[test]
fn svg_files_are_detected_and_read_without_changing_their_bytes() {
    let base = std::env::temp_dir().join(format!("jot-svg-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(&base).unwrap();
    let doc = base.join("会议.md");
    let data = br#"<?xml version="1.0" encoding="UTF-8"?>
<!-- exported by a drawing tool -->
<svg xmlns="http://www.w3.org/2000/svg" width="32" height="16">
  <rect width="32" height="16" fill="red"/>
</svg>"#;
    let link = local::save(
        &doc,
        &Config::default(),
        Destination::Relative,
        "diagram",
        "svg",
        data,
    )
    .unwrap();
    assert!(link.ends_with(".svg"));
    assert_eq!(
        local::read(&doc, &link, &[]),
        Some(("image/svg+xml", data.to_vec()))
    );
    for invalid in [
        b"<html><svg/></html>".as_slice(),
        b"<!DOCTYPE svg><svg xmlns='http://www.w3.org/2000/svg'/>",
        b"<svg xmlns='http://www.w3.org/2000/svg'><rect></svg>",
    ] {
        fs::write(base.join("fake.svg"), invalid).unwrap();
        assert!(local::read(&doc, "fake.svg", &[]).is_none());
    }
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn relative_fixed_and_grouped_images_remain_readable_without_overwrite() {
    let base = std::env::temp_dir().join(format!("jot-images-{}", uuid::Uuid::new_v4()));
    let docs = base.join("docs");
    let fixed = base.join("shared");
    fs::create_dir_all(&docs).unwrap();
    fs::create_dir(&fixed).unwrap();
    let doc = docs.join("会议纪要.md");
    let data = b"GIF89a fixture";
    let cfg = Config {
        group_by_document: true,
        ..Config::default()
    };
    let first = local::save(&doc, &cfg, Destination::Relative, "图 1", "gif", data).unwrap();
    assert!(first.starts_with("_assets/") && !first.contains(' '));
    let second = local::save(
        &doc,
        &cfg,
        Destination::Relative,
        "图 1",
        "gif",
        b"GIF89a second",
    )
    .unwrap();
    assert_ne!(first, second);
    assert_eq!(local::read(&doc, &first, &[]).unwrap().1, data);
    let fixed = fixed.canonicalize().unwrap();
    let cfg = Config {
        default_mode: Destination::Fixed,
        directory: fixed.clone(),
        ..cfg
    };
    let link = local::save(&doc, &cfg, Destination::Fixed, "图 1", "gif", data).unwrap();
    assert!(link.starts_with("file:///"));
    assert!(local::read(&doc, &link, &[]).is_none());
    assert_eq!(
        local::read(&doc, &link, std::slice::from_ref(&fixed))
            .unwrap()
            .1,
        data
    );
    assert!(local::validate_folder("../outside").is_err());
    assert!(local::read(&doc, "%2e%2e/shared/image.gif", &[]).is_none());
    fs::write(docs.join("fake.png"), b"not an image").unwrap();
    assert!(local::read(&doc, "fake.png", &[]).is_none());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&fixed, docs.join("link")).unwrap();
        assert!(
            local::save(
                &doc,
                &Config {
                    subfolder: "link/nested".into(),
                    ..Config::default()
                },
                Destination::Relative,
                "a",
                "gif",
                data
            )
            .is_err()
        );
        assert!(!fixed.join("nested").exists());
    }
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn relative_images_can_use_shared_assets_inside_the_documents_workspace() {
    let fixture =
        std::env::temp_dir().join(format!("jot-workspace-images-{}", uuid::Uuid::new_v4()));
    let project = fixture.join("project");
    let docs = project.join("评测方案");
    let assets = project.join("_assets");
    let other = fixture.join("other-workspace");
    for directory in [&docs, &assets, &other] {
        fs::create_dir_all(directory).unwrap();
    }
    let project = project.canonicalize().unwrap();
    let doc = docs.canonicalize().unwrap().join("流程.md");
    let roots = fixture.join("workspace.json");
    storage::write_json(&roots, &[project, other.canonicalize().unwrap()]).unwrap();
    let workspace = crate::library::workspace::Workspace::load(roots).unwrap();
    let images = Images::load(fixture.join("images.json")).unwrap();
    let bytes = b"\x89PNG\r\n\x1a\nfixture";
    let image = assets.join("七大维度架构图.png");
    fs::write(&image, bytes).unwrap();
    let absolute = tauri::Url::from_file_path(image.canonicalize().unwrap()).unwrap();
    let outside = other.join("outside.png");
    fs::write(&outside, bytes).unwrap();
    let read = |dest| local::read(&doc, dest, &images.read_roots(&workspace, &doc, dest));

    assert_eq!(
        read("../_assets/七大维度架构图.png"),
        Some(("image/png", bytes.to_vec()))
    );
    assert!(read("../../other-workspace/outside.png").is_none());
    assert!(read(absolute.as_str()).is_none());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside, assets.join("symlink.png")).unwrap();
        assert!(read("../_assets/symlink.png").is_none());
    }
    fs::remove_dir_all(fixture).unwrap();
}

#[test]
#[ignore = "uses a loopback HTTP listener"]
fn multipart_upload_sends_image_and_validates_returned_destination() {
    for (status, body, success) in [
        (
            "200 OK",
            r#"{"data":{"image":"https://images.example.test/a.png"}}"#,
            true,
        ),
        (
            "200 OK",
            r#"{"data":{"image":"http://images.example.test/a.png"}}"#,
            true,
        ),
        (
            "200 OK",
            r#"{"data":{"image":"file:///tmp/photo.png"}}"#,
            false,
        ),
        ("200 OK", r#"{"data":{}}"#, false),
        ("401 Unauthorized", "{}", false),
    ] {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let config = UploadSettings {
            endpoint: format!("http://{}/upload", server.local_addr().unwrap()),
            field: "photo".into(),
            response_pointer: "/data/image".into(),
            ..UploadSettings::default()
        };
        let handle = thread::spawn(move || {
            let (mut client, _) = server.accept().unwrap();
            let mut data = Vec::new();
            let mut buf = [0; 2048];
            loop {
                let count = client.read(&mut buf).unwrap();
                assert!(count > 0);
                data.extend_from_slice(&buf[..count]);
                if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = String::from_utf8_lossy(&data[..i]).to_ascii_lowercase();
                    let length: usize = headers
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length: "))
                        .unwrap()
                        .parse()
                        .unwrap();
                    if data.len() >= i + 4 + length {
                        break;
                    }
                }
            }
            let text = String::from_utf8(data).unwrap();
            assert!(text.starts_with("POST /upload "));
            assert!(
                text.to_ascii_lowercase()
                    .contains("authorization: bearer fixture")
            );
            assert!(
                text.contains("name=\"photo\"")
                    && text.contains("filename=\"a.gif\"")
                    && text.contains("GIF89a fixture")
            );
            write!(
                client,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let result = upload::send(
            &config,
            "a.gif",
            "image/gif",
            b"GIF89a fixture".to_vec(),
            Some("fixture"),
        );
        handle.join().unwrap();
        assert_eq!(result.is_ok(), success);
        if success {
            let json: serde_json::Value = serde_json::from_str(body).unwrap();
            assert_eq!(result.unwrap(), json["data"]["image"].as_str().unwrap());
        }
    }
}

#[test]
#[ignore = "uses a loopback HTTP listener"]
fn put_upload_sends_raw_image_and_builds_the_public_link() {
    use std::io::{BufRead, BufReader};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut config = UploadSettings {
        name: "Object gateway".into(),
        method: UploadMethod::Put,
        endpoint: format!(
            "http://{}/objects/{{filename}}",
            listener.local_addr().unwrap()
        ),
        public_url: "https://cdn.example.test/pictures/{filename}".into(),
        ..UploadSettings::default()
    };
    config.validate().unwrap();
    let handle = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(&mut socket);
        let mut request = String::new();
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if line == "\r\n" {
                break;
            }
            request.push_str(&line);
        }
        assert!(request.starts_with("PUT /objects/image%20one.png HTTP/1.1\r\n"));
        let headers = request.to_ascii_lowercase();
        assert!(headers.contains("content-type: image/png\r\n"));
        assert!(headers.contains("authorization: bearer fixture\r\n"));
        assert!(headers.contains("content-length: 4\r\n"));
        let mut body = [0; 4];
        reader.read_exact(&mut body).unwrap();
        assert_eq!(body, [0x89, b'P', b'N', b'G']);
        socket
            .write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .unwrap();
    });
    let result = upload::send(
        &config,
        "image one.png",
        "image/png",
        vec![0x89, b'P', b'N', b'G'],
        Some("fixture"),
    );
    handle.join().unwrap();
    assert_eq!(
        result.unwrap(),
        "https://cdn.example.test/pictures/image%20one.png"
    );
}

#[test]
fn folder_specific_image_paths_and_upload_protocols() {
    let fixture = std::env::temp_dir().join(format!("jot-blog-{}", uuid::Uuid::new_v4()));
    let posts = fixture.join("blog/posts");
    let private = posts.join("private");
    fs::create_dir_all(&private).unwrap();
    let base = fixture.canonicalize().unwrap();
    let config_json = serde_json::json!({
        "endpoint": "http://uploads.example.test/image",
        "rules": [
            {"path": base.join("blog"), "mode": "fixed", "directory": "${ruleDir}/../access"},
            {"path": private, "mode": "relative", "subfolder": "media/screenshots"}
        ]
    });
    let mut config: Config = serde_json::from_value(config_json).unwrap();
    config.upgrade_upload();
    config.validate(&Config::default()).unwrap();
    assert!(
        crate::net::endpoint(
            &config
                .upload_for(&base.join("test.md"))
                .unwrap()
                .settings
                .endpoint
        )
        .is_err()
    );
    let data = b"GIF89a fixture";
    for (doc, expected, saved) in [
        ("blog/posts/public.md", "../../access/a.gif", "access/a.gif"),
        (
            "blog/posts/private/n.md",
            "media/screenshots/a.gif",
            "blog/posts/private/media/screenshots/a.gif",
        ),
        ("blog-other.md", "_assets/a.gif", "_assets/a.gif"),
    ] {
        let doc = base.join(doc);
        let link = local::save(&doc, &config, config.mode_for(&doc), "a", "gif", data).unwrap();
        assert_eq!(link, expected);
        assert_eq!(fs::read(base.join(saved)).unwrap(), data);
        if link.starts_with("..") {
            assert!(local::read(&doc, &link, &[]).is_none());
        }
        assert_eq!(
            local::read(&doc, &link, &[base.join("access")]).unwrap().1,
            data
        );
    }
    let mut invalid = config.clone();
    invalid.rules[1].subfolder = "../private".into();
    assert!(invalid.validate(&config).is_err());
    invalid = config.clone();
    invalid.rules[0].directory = "unanchored".into();
    assert!(invalid.validate(&config).is_err());
    fs::remove_dir_all(fixture).unwrap();
}

#[test]
fn folder_upload_profile_is_the_camel_case_ipc_field_and_overrides_the_default() {
    let mut config: Config = serde_json::from_value(serde_json::json!({
        "defaultMode": "http",
        "defaultUpload": "team",
        "uploads": [
            {"id": "team", "name": "Team", "endpoint": "https://team.example.test/upload"},
            {"id": "private", "name": "Private", "endpoint": "https://private.example.test/upload"}
        ]
    }))
    .unwrap();
    let path = Path::new("private");
    let rule: FolderRule = serde_json::from_value(serde_json::json!({
        "path": path, "mode": "http", "uploadProfile": "private"
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&rule).unwrap()["uploadProfile"],
        "private"
    );
    config.set_rule(path, Some(rule));
    assert_eq!(
        config
            .upload_for(Path::new("private/posts/a.md"))
            .unwrap()
            .id,
        "private"
    );
    assert_eq!(
        config
            .upload_for(Path::new("private-archive/a.md"))
            .unwrap()
            .id,
        "team"
    );
}

#[test]
fn relative_route_preview_matches_written_link_and_encodes_special_path_segments() {
    let fixture = std::env::temp_dir().join(format!("jot-image-preview-{}", uuid::Uuid::new_v4()));
    fs::create_dir_all(fixture.join("posts/2026")).unwrap();
    let base = fixture.canonicalize().unwrap();
    let folder = base.join("posts");
    let doc = folder.join("2026/记录.md");
    let mut config = Config {
        group_by_document: true,
        rules: vec![FolderRule {
            path: folder,
            mode: Destination::Fixed,
            directory: PathBuf::from("${ruleDir}/../图 (草稿)#1"),
            subfolder: String::new(),
            upload_profile: None,
        }],
        ..Config::default()
    };
    config.validate(&Config::default()).unwrap();
    let route = local::route(&doc, &config, Destination::Fixed).unwrap();
    let directory = route.base.join(&route.parts);
    let link = route.link(&directory.join("diagram.png")).unwrap();
    assert!(!directory.exists(), "preview must not create a directory");
    assert!(link.starts_with("../../") && link.contains("%28") && link.contains("%23"));
    let bytes = b"\x89PNG\r\n\x1a\nfixture";
    let written = local::save(&doc, &config, Destination::Fixed, "diagram", "png", bytes).unwrap();
    assert_eq!(link, written);
    assert_eq!(
        local::read(&doc, &written, std::slice::from_ref(&directory)),
        Some(("image/png", bytes.to_vec())),
    );
    config.rules[0].directory = PathBuf::from("${ruleDir}/C:/images");
    assert!(config.rules[0].fixed_path().is_err());
    fs::remove_dir_all(fixture).unwrap();
}

#[test]
fn folder_rules_persist_match_components_and_inherit_the_nearest_parent() {
    use super::config::FolderRule;
    let base = std::env::temp_dir().join(format!("jot-image-rules-{}", uuid::Uuid::new_v4()));
    let workspace = base.join("work");
    let nested = workspace.join("docs");
    let archive = base.join("archive");
    let shared = base.join("assets");
    for folder in [&nested, &archive, &shared] {
        fs::create_dir_all(folder).unwrap();
    }
    let make_rule = |path: &Path, mode| FolderRule {
        path: path.to_owned(),
        mode,
        directory: PathBuf::new(),
        subfolder: String::new(),
        upload_profile: None,
    };
    let mut config = Config {
        default_mode: Destination::Relative,
        default_upload: Some("primary".into()),
        uploads: vec![UploadProfile {
            id: "primary".into(),
            settings: UploadSettings {
                name: "Primary".into(),
                endpoint: "https://example.test/upload".into(),
                ..UploadSettings::default()
            },
        }],
        directory: shared.clone(),
        rules: vec![
            make_rule(&nested, Destination::Http),
            make_rule(&archive, Destination::Fixed),
            make_rule(&workspace, Destination::Fixed),
        ],
        ..Config::default()
    };
    config.validate(&Config::default()).unwrap();
    let file = base.join("images.json");
    storage::write_json(
        &file,
        &Saved {
            config,
            directories: vec![shared],
        },
    )
    .unwrap();
    let mut config = Images::load(file.clone()).unwrap().saved.config;
    let base = base.canonicalize().unwrap();
    for (file, expected) in [
        ("work/n.md", Destination::Fixed),
        ("work/docs/deep/n.md", Destination::Http),
        ("archive/meeting.md", Destination::Fixed),
        ("work-other/n.md", Destination::Relative),
    ] {
        assert_eq!(config.mode_for(&base.join(file)), expected);
    }
    config.rules.remove(0);
    assert_eq!(
        config.mode_for(&base.join("work/docs/deep/n.md")),
        Destination::Fixed
    );
    let mut duplicate = config.clone();
    duplicate.rules.push(config.rules[0].clone());
    assert!(duplicate.validate(&config).is_err());
    let mut incomplete = config.clone();
    incomplete.directory = PathBuf::new();
    assert!(incomplete.validate(&config).is_err());
    incomplete = config.clone();
    incomplete.rules.push(make_rule(&base, Destination::Http));
    incomplete.default_upload = None;
    assert!(incomplete.validate(&config).is_err());

    fs::write(
        &file,
        br#"{"config":{"mode":"fixed","groupByDocument":true},"directories":[]}"#,
    )
    .unwrap();
    let previous = Images::load(file).unwrap().saved.config;
    assert_eq!(previous.default_mode, Destination::Fixed);
    assert!(previous.group_by_document && previous.rules.is_empty());
    fs::remove_dir_all(base).unwrap();
}
