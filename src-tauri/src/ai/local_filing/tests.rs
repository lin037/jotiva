use super::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn release(version: &str, archive: &[u8]) -> Release {
    let reply = json!({
        "tag_name": format!("v{version}"),
        "assets": [{
            "name": format!("jotiva-cascade-model-{version}.zip"),
            "size": archive.len(),
            "digest": format!("sha256:{}", hex::encode(Sha256::digest(archive))),
        }],
    });
    let asset = package::release_from_json("test/models", reply.to_string().as_bytes()).unwrap();
    assert_eq!(
        asset.url,
        format!(
            "https://github.com/test/models/releases/download/v{version}/jotiva-cascade-model-{version}.zip"
        )
    );
    asset
}

fn fixture_zip(version: &str, format: u32) -> Vec<u8> {
    // One token on the first axis and an identity projection are enough to
    // exercise loading, selection, and refusal without shipping real weights.
    let hash = |text: &str| {
        text.chars().fold(14695981039346656037_u64, |h, c| {
            (h ^ c as u64).wrapping_mul(1099511628211)
        })
    };
    let mut lex = Vec::new();
    lex.extend(hash("▁a").to_le_bytes());
    lex.extend((-1.0_f32).to_le_bytes());
    lex.extend(1.0_f32.to_le_bytes());
    lex.push(127);
    lex.resize(272, 0);
    let mut keys = [0_u64; 8];
    let mut ids = [0_u32; 8];
    for (token, id) in [("▁", 0), ("▁a", 1)] {
        let h = hash(token);
        let mut slot = h as usize & 7;
        while keys[slot] != 0 {
            slot = (slot + 1) & 7;
        }
        keys[slot] = h;
        ids[slot] = id;
    }
    let mut projection = vec![0_u8; 256 * 256 * 4];
    for axis in 0..256 {
        let offset = (axis * 256 + axis) * 4;
        projection[offset..offset + 4].copy_from_slice(&1.0_f32.to_le_bytes());
    }
    let contents = [
        ("lex.bin", lex),
        (
            "prefix.bin",
            keys.into_iter().flat_map(u64::to_le_bytes).collect(),
        ),
        (
            "ids.bin",
            ids.into_iter().flat_map(u32::to_le_bytes).collect(),
        ),
        ("center.bin", vec![0; 256 * 4]),
        ("whiten.bin", projection),
        (
            "policy.json",
            br#"{"rank":[1,2,1],"gate":[1,0.5],"threshold":2.5}"#.to_vec(),
        ),
        ("LICENSE-model2vec.txt", b"test fixture".to_vec()),
        ("THIRD_PARTY_NOTICES.md", b"test fixture".to_vec()),
    ];
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut files = serde_json::Map::new();
    for (name, bytes) in contents {
        zip.start_file(name, options).unwrap();
        zip.write_all(&bytes).unwrap();
        files.insert(
            name.to_owned(),
            json!({
                "bytes": bytes.len(), "sha256": hex::encode(Sha256::digest(&bytes)),
            }),
        );
    }
    let manifest = json!({"format_version":format,"model_version":version,"files":files});
    zip.start_file("manifest.json", options).unwrap();
    zip.write_all(manifest.to_string().as_bytes()).unwrap();
    zip.finish().unwrap().into_inner()
}

fn install(models: &Models, release: &Release, bytes: &[u8]) -> io::Result<()> {
    models.install(release, |path| {
        package::verify_download(bytes, path, release, |_| Ok(()))
    })
}

#[test]
fn download_install_reload_update_and_remove() {
    let data = tempfile::tempdir().unwrap();
    let store = Models::new(data.path().to_owned());
    let mut running = Models::new(data.path().to_owned());
    running.repository = None;
    assert!(!running.installed());
    let first = fixture_zip("0.1.0", 1);
    let asset = release("0.1.0", &first);
    assert!(store.record_release(asset.clone()).is_some());
    install(&store, &asset, &first).unwrap();
    assert!(store.record_release(asset).is_none());
    assert!(running.installed());
    assert!(!running.status().release_configured);

    let reopened = Models::new(data.path().to_owned());
    let mut request = Request {
        note: "a".into(),
        folders: vec!["Unrelated".into(), "A: a".into()],
        support: vec![vec![], vec!["a".into()]],
        ..Request::default()
    };
    assert_eq!(reopened.suggest(&request).unwrap(), Some(1));
    assert_eq!(running.suggest(&request).unwrap(), Some(1));
    request.note = "🦚".into();
    assert_eq!(reopened.suggest(&request).unwrap(), None);

    let incompatible = fixture_zip("0.2.0", 2);
    assert!(install(&reopened, &release("0.2.0", &incompatible), &incompatible).is_err());
    let second = fixture_zip("0.2.0", 1);
    let asset = release("0.2.0", &second);
    let mut damaged = second.clone();
    damaged[10] ^= 1;
    assert!(install(&reopened, &asset, &damaged).is_err());
    reopened.cancelled.store(true, Ordering::Relaxed);
    assert_eq!(
        install(&reopened, &asset, &second).unwrap_err().kind(),
        io::ErrorKind::Interrupted
    );
    reopened.cancelled.store(false, Ordering::Relaxed);
    assert_eq!(
        reopened.status().installed.unwrap().version,
        Version::new(0, 1, 0)
    );
    request.note = "a".into();
    assert_eq!(reopened.suggest(&request).unwrap(), Some(1));
    assert_eq!(fs::read_dir(&reopened.root).unwrap().count(), 2);

    install(&reopened, &asset, &second).unwrap();
    assert!(!model_directory(&reopened.root, &Version::new(0, 1, 0)).exists());
    assert_eq!(
        reopened.status().installed.unwrap().version,
        Version::new(0, 2, 0)
    );
    assert_eq!(
        running.status().installed.unwrap().version,
        Version::new(0, 2, 0)
    );
    reopened.remove().unwrap();
    assert!(!running.installed());
    assert!(!Models::new(data.path().to_owned()).installed());
    assert_eq!(fs::read_dir(&reopened.root).unwrap().count(), 0);
}

#[test]
fn reads_at_most_three_direct_unique_references_excluding_the_current_document() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path().canonicalize().unwrap();
    for (name, text) in [
        ("0.md", "original"),
        ("1.md", "first"),
        ("2.md", "first"),
        ("3.md", "second"),
        ("4.md", "third"),
        ("5.md", "ignored"),
        (".hidden.md", "hidden"),
    ] {
        fs::write(root.join(name), text).unwrap();
    }
    fs::create_dir(root.join("sub")).unwrap();
    fs::write(root.join("sub/another.md"), "not a direct child").unwrap();
    assert_eq!(
        references(&root, Some(&root.join("0.md"))),
        ["first", "second", "third"]
    );
}

#[test]
#[ignore = "downloads the public model or uses JOTIVA_FILING_TEST_ARCHIVE"]
fn packaged_model_suggests_a_destination_after_installation() {
    let data = tempfile::tempdir().unwrap();
    let store = Models::new(data.path().to_owned());
    if let Some(path) = std::env::var_os("JOTIVA_FILING_TEST_ARCHIVE") {
        let archive = fs::read(path).unwrap();
        install(&store, &release("0.1.1", &archive), &archive).unwrap();
    } else {
        let repository = store.repository.expect("model release repository");
        let asset = package::latest(repository).unwrap();
        store
            .install(&asset, |path| package::download(&asset, path, |_| Ok(())))
            .unwrap();
    }
    let installed = Models::new(data.path().to_owned());
    let request = Request {
        note: "接口返回 500，日志报数据库连接超时。".into(),
        folders: vec![
            "会议纪要：项目例会、讨论结论和待办".into(),
            "技术排查：代码、报错、接口和故障排查".into(),
        ],
        support: vec![
            vec![],
            vec![
                "网关访问接口返回 502，日志提示上游连接超时。".into(),
                "排查服务故障，数据库查询超时导致请求失败。".into(),
                "分析接口调用异常，核对日志、错误码和配置。".into(),
            ],
        ],
        ..Request::default()
    };
    assert_eq!(installed.suggest(&request).unwrap(), Some(1));
}
