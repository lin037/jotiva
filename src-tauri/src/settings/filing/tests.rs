use super::*;
use crate::library::folders::Folders;
use crate::{
    ai::{provider::send_request, tasks::filing::destination, tool::StructuredMode},
    net::NetError,
};
use serde_json::{Value, json};

mod live;

#[test]
fn legacy_filing_configuration_preserves_request_format_and_address() {
    let file =
        std::env::temp_dir().join(format!("jot-legacy-filing-{}.json", uuid::Uuid::new_v4()));
    for (legacy, protocol, url) in [
        (
            json!({"enabled":false,"endpoint":"","addressKind":"base","model":"jev-latest"}),
            AiProtocol::JevSystemOne,
            None,
        ),
        (
            json!({"enabled":true,"endpoint":"https://service.example/team/v1","addressKind":"base"}),
            AiProtocol::JevSystemOne,
            Some("https://service.example/team/v1/systemone"),
        ),
        (
            json!({"enabled":true,"endpoint":"https://service.example/custom-route","addressKind":"endpoint"}),
            AiProtocol::JevSystemOne,
            Some("https://service.example/custom-route"),
        ),
        (
            json!({"enabled":true,"endpoint":"https://service.example/other-route"}),
            AiProtocol::JevSystemOne,
            Some("https://service.example/other-route"),
        ),
        (
            json!({"enabled":true,"endpoint":"https://service.example/classify","protocol":"customEndpoint","model":"chat-fixture"}),
            AiProtocol::OpenAiChat,
            Some("https://service.example/classify"),
        ),
    ] {
        let saved = legacy.to_string();
        fs::write(&file, &saved).unwrap();
        let filing = Filing::load(file.clone());
        assert!(!filing.configuration_unreadable);
        assert!(filing.config.protocol == protocol);
        assert_eq!(
            filing.config.target().ok(),
            url.map(|url| (url.to_owned(), true))
        );
        let other = if protocol.is_systemone() {
            AiProtocol::OpenAiChat
        } else {
            AiProtocol::JevSystemOne
        };
        let connection = filing.config.active();
        assert!(
            !filing
                .config
                .profiles
                .get(other)
                .target(other, &connection.endpoint)
                .is_ok_and(|(_, legacy)| legacy)
        );
        assert!(
            !connection
                .target(protocol, "https://new.example/v1")
                .unwrap()
                .1
        );
        assert_eq!(
            connection.model,
            legacy["model"].as_str().unwrap_or(DEFAULT_MODEL)
        );
        assert_eq!(filing.config.enabled, legacy["enabled"].as_bool().unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), saved);
    }
    fs::remove_file(file).unwrap();
}

#[test]
fn saving_profiles_keeps_protocols_and_preferences_independent() {
    let file =
        std::env::temp_dir().join(format!("jot-filing-profiles-{}.json", uuid::Uuid::new_v4()));
    let mut filing = Filing::load(file.clone());
    let mut config = filing.config.clone();
    config.enabled = true;
    config.protocol = AiProtocol::OpenAiChat;
    config.profiles.open_ai_chat = Connection {
        endpoint: "https://gateway.invalid/team/v1".into(),
        model: "chat-model".into(),
        custom_instructions: "Prefer team records".into(),
        ..Default::default()
    };
    config.profiles.jev_system_one.endpoint = config.profiles.open_ai_chat.endpoint.clone();
    config.profiles.jev_system_one.custom_instructions = "Prefer project records".into();
    config.validate().unwrap();
    filing.save(config).unwrap();
    let stored: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(stored["protocol"], "openAiChat");
    assert_eq!(stored["profiles"]["openAiChat"]["model"], "chat-model");
    assert_eq!(stored["profiles"]["jevSystemOne"]["model"], DEFAULT_MODEL);

    let mut config = Filing::load(file.clone()).config;
    assert_eq!(config.active().model, "chat-model");
    assert_eq!(config.active().custom_instructions, "Prefer team records");
    assert_eq!(
        config.target().unwrap(),
        (
            "https://gateway.invalid/team/v1/chat/completions".into(),
            false
        )
    );
    config.protocol = AiProtocol::JevSystemOne;
    assert_eq!(config.active().model, DEFAULT_MODEL);
    assert_eq!(
        config.active().custom_instructions,
        "Prefer project records"
    );
    assert_eq!(
        config.target().unwrap(),
        ("https://gateway.invalid/team/v1/systemone".into(), false)
    );
    assert_ne!(
        AiProtocol::OpenAiChat.credential_kind().scope(),
        AiProtocol::JevSystemOne.credential_kind().scope()
    );
    fs::remove_file(file).unwrap();
}

#[test]
fn clearing_an_address_preserves_its_previous_protocol_key() {
    let saved = Config::load(br#"{"enabled":true,"endpoint":"https://old.example/choose","protocol":"customEndpoint","model":"chat"}"#).unwrap();
    let mut edited = Config::default();
    edited.retain_legacy_connections(&saved);
    let edited = Config::load(&serde_json::to_vec(&edited).unwrap()).unwrap();
    let protocol = AiProtocol::OpenAiChat;
    let chat = edited.profiles.get(protocol);
    assert!(chat.endpoint.is_empty());
    let previous = chat.previous_key(protocol);
    let accounts: Vec<_> = protocol
        .key_accounts(previous.as_ref())
        .map(|(kind, account)| (kind.scope(), account))
        .collect();
    assert_eq!(
        accounts,
        [
            ("AI-Chat", FILING_KEY_ACCOUNT),
            ("AI-Chat", "https://old.example/choose"),
            ("AI", "https://old.example/choose"),
        ]
    );
    let jev = AiProtocol::JevSystemOne;
    assert!(edited.profiles.get(jev).previous_key(jev).is_none());
    assert_eq!(
        jev.key_accounts(None)
            .map(|(kind, account)| (kind.scope(), account))
            .collect::<Vec<_>>(),
        [("AI-Jev", FILING_KEY_ACCOUNT)]
    );
}

#[test]
fn invalid_configuration_is_reported_without_rewriting_it() {
    let file =
        std::env::temp_dir().join(format!("jot-disabled-filing-{}.json", std::process::id()));
    for json in [
        "true",
        "false",
        "{",
        r#"{"enabled":true,"endpoint":"http://insecure.invalid"}"#,
        r#"{"enabled":false,"endpoint":"","protocol":"unknown","addressKind":"base"}"#,
    ] {
        fs::write(&file, json).unwrap();
        let mut filing = Filing::load(file.clone());
        assert!(filing.configuration_unreadable);
        assert!(filing.begin(1, 1, None).is_none());
        assert_eq!(fs::read_to_string(&file).unwrap(), json);
        filing.save(Config::default()).unwrap();
        assert!(!filing.configuration_unreadable);
        assert!(!Filing::load(file.clone()).configuration_unreadable);
    }
    for url in [
        "file:///tmp",
        "http://localhost:8080",
        "http://127.1",
        "http://127.0.0.2",
        "http://192.168.3.9",
        "http://127.0.0.1@host.invalid",
        "http://[::1]@host.invalid",
        "http://[::ffff:127.0.0.1]",
        "http://example.test/path",
        "https://key@example.test",
        "https://example.test?key=secret",
        "https://example.test#key",
    ] {
        assert!(endpoint(url).is_err());
    }
    let url = "https://example.test/custom/path";
    write_json(
        &file,
        &json!({"enabled":true,"endpoint":url, "protocol":"customEndpoint"}),
    )
    .unwrap();
    let invalid = Filing::load(file.clone());
    assert!(invalid.configuration_unreadable);
    assert!(!invalid.config.enabled);
    write_json(
        &file,
        &json!({"enabled":true,"endpoint":url,"protocol":"customEndpoint","model":"chat-fixture"}),
    )
    .unwrap();
    let mut filing = Filing::load(file.clone());
    assert_eq!(filing.config.target().unwrap().0, url);
    assert_eq!(filing.config.active().model, "chat-fixture");
    assert!(filing.begin(1, 1, None).is_some());
    write_json(
        &file,
        &json!({"enabled":false, "endpoint":"", "model":"local-choice", "protocol":"jevSystemOne"}),
    )
    .unwrap();
    let filing = Filing::load(file.clone());
    assert!(!filing.config.enabled);
    assert_eq!(filing.config.active().model, "local-choice");
    assert!(matches!(filing.config.protocol, AiProtocol::JevSystemOne));
    fs::remove_file(file).unwrap();
}

#[test]
fn base_addresses_keep_the_gateway_prefix_and_full_endpoints_remain_exact() {
    for (address, suffix) in [
        ("https://gateway.invalid", "/v1/systemone"),
        ("https://gateway.invalid/", "/v1/systemone"),
        (
            "https://gateway.invalid:9443/custom%20path/",
            "/custom%20path/v1/systemone",
        ),
        ("https://gateway.invalid/v1", "/v1/systemone"),
        ("https://gateway.invalid/custom/v1/", "/custom/v1/systemone"),
        ("https://v1", "/v1/systemone"),
        ("http://127.0.0.1:8080/gateway/", "/gateway/v1/systemone"),
        ("http://[::1]:8080/v1/", "/v1/systemone"),
    ] {
        let got = AiProtocol::JevSystemOne.service_url(address).unwrap();
        let got = tauri::Url::parse(&got).unwrap();
        assert_eq!(got.path(), suffix);
        assert_eq!(got.origin(), endpoint(address).unwrap().origin());
    }
    assert_eq!(
        AiProtocol::OpenAiChat
            .service_url("https://gateway.invalid/v1")
            .unwrap(),
        "https://gateway.invalid/v1/chat/completions"
    );
    for (protocol, route) in [
        (AiProtocol::OpenAiChat, "chat/completions"),
        (AiProtocol::JevSystemOne, "systemone"),
    ] {
        let exact = format!("https://gateway.invalid/v1/{route}");
        assert_eq!(protocol.service_url(&exact).unwrap(), exact);
    }
    assert!(endpoint("https://example.test/split\npath").is_err());
    assert!(endpoint(r"https://example.test\route").is_err());
    assert_eq!(
        model_name("  local-choice ", AiProtocol::OpenAiChat).unwrap(),
        "local-choice"
    );
    assert_eq!(
        model_name(" ", AiProtocol::JevSystemOne).unwrap(),
        DEFAULT_MODEL
    );
    assert!(model_name("", AiProtocol::OpenAiChat).is_err());
    assert!(filing_preferences(&"字".repeat(501)).is_ok());
    assert!(filing_preferences("two\nlines").is_ok());
    assert!(filing_preferences("nul\0").is_err());
    assert!(model_name("local\nname", AiProtocol::OpenAiChat).is_err());
}

fn folder(path: PathBuf) -> Folder {
    Folder {
        id: 7,
        name: "研发".into(),
        classify: true,
        description: "项目设计与代码评审".into(),
        path,
    }
}

#[test]
fn choice_contract_contains_only_note_and_descriptions() {
    let mut second = folder("/never-send/second".into());
    second.name = "会议".into();
    second.id = 8;
    let folders = [folder("/never-send/private-folder".into()), second];
    let input_data = request(&"测".repeat(7000), &folders, DEFAULT_MODEL).unwrap();
    let preference = "多个目录都合适时，优先研发目录。";
    let body = input_data.systemone(preference);
    assert_eq!(body["state"].as_str().unwrap().chars().count(), 6000);
    assert_eq!(body["model"], "jev-latest");
    let chat = input_data.chat(StructuredMode::NativeTool, preference);
    assert_eq!(chat["tools"][0]["function"]["name"], "destination");
    let input = chat["messages"][1]["content"].as_str().unwrap();
    assert!(input.contains(body["state"].as_str().unwrap()));
    assert!(input.contains(r#""folder_7":"研发：项目设计与代码评审""#));
    let user: Value = serde_json::from_str(input).unwrap();
    assert_eq!(user["document"], body["state"]);
    assert_eq!(user["user_preferences"], preference);
    for mode in [
        StructuredMode::JsonSchema,
        StructuredMode::NativeTool,
        StructuredMode::JsonObject,
    ] {
        let chat = input_data.chat(mode, "");
        let system = chat["messages"][0]["content"].as_str().unwrap();
        assert!(!system.contains(&folders[0].description));
        assert_eq!(
            system.contains("JSON Schema"),
            mode == StructuredMode::JsonObject
        );
    }
    assert!(chat.get("questions").is_none());
    let reply = json!({"choices":[{"message":{"content":"<think>notes</think>
```json
{\"choice\":\"folder_7\",\"reason\":\"主要讨论研发\",\"confidence\":\"high\"}
```"}}]});
    assert_eq!(
        destination(
            AiProtocol::OpenAiChat,
            reply.to_string().as_bytes(),
            &folders
        )
        .unwrap()
        .map(|s| s.folder.id),
        Some(7)
    );
    assert!(
        destination(
            AiProtocol::JevSystemOne,
            reply.to_string().as_bytes(),
            &folders
        )
        .is_err()
    );
    let item = &body["questions"]["destination"];
    assert!(item["instructions"].as_str().unwrap().contains(preference));
    assert_eq!(item["type"], "choice");
    assert_eq!(item["criteria"]["folder_7"], "研发：项目设计与代码评审");
    assert!(item["criteria"]["other"].is_string());
    assert_eq!(item["criteria"].as_object().unwrap().len(), 3);
    assert!(!body.to_string().contains("never-send"));
    for (choice, expected) in [
        ("folder_7", Some(7)),
        ("folder_8", Some(8)),
        ("other", None),
    ] {
        let reply = json!({"answers":{"destination":{"type":"choice","choice":choice}}});
        assert!(
            destination(
                AiProtocol::OpenAiChat,
                reply.to_string().as_bytes(),
                &folders
            )
            .is_err()
        );
        assert_eq!(
            destination(
                AiProtocol::JevSystemOne,
                reply.to_string().as_bytes(),
                &folders
            )
            .unwrap()
            .map(|s| s.folder.id),
            expected
        );
    }
    assert!(
        destination(
            AiProtocol::JevSystemOne,
            br#"{"answers":{"destination":{"type":"choice","choice":"/tmp/elsewhere"}}}"#,
            &folders
        )
        .is_err()
    );
    for kind in ["score", "noul", "box"] {
        let reply = json!({"answers":{"destination":{"type":kind,"choice":"folder_7"}}});
        assert!(
            destination(
                AiProtocol::JevSystemOne,
                reply.to_string().as_bytes(),
                &folders
            )
            .is_err()
        );
    }
    assert!(destination(AiProtocol::JevSystemOne, b"{", &folders).is_err());
    assert!(request("文档", &vec![folders[0].clone(); 255], DEFAULT_MODEL).is_err());
    assert!(
        request(
            &format!("{}！ ## 🌈 ", "文".repeat(19)),
            &folders,
            DEFAULT_MODEL
        )
        .is_err()
    );
    assert!(
        request(
            &format!("{}{}", "#".repeat(6000), "文".repeat(20)),
            &folders,
            DEFAULT_MODEL
        )
        .is_err()
    );
    assert!(request(&"文".repeat(20), &folders, DEFAULT_MODEL).is_ok());
}

#[test]
fn one_attempt_per_saved_revision_and_manual_override_wins() {
    let mut state = Filing {
        config: Config::default(),
        configuration_unreadable: false,
        file: PathBuf::new(),
        sequence: 0,
        attempts: HashMap::new(),
    };
    assert!(state.begin(8, 1, None).is_none());
    state.config.enabled = true;
    let first = state.begin(8, 1, None).unwrap();
    assert!(state.begin(8, 1, None).is_none());
    let newer = state.begin(8, 2, None).unwrap();
    state.cancel(8, 1, first);
    assert_eq!(state.pending_for_edit(8, 2), Some(newer));
    state.manually_moved(8);
    assert_eq!(state.pending_for_edit(8, 2), None);
    // If a WebView closed without responding to a suggestion, a later manual request can replace it.
    let abandoned = state.begin(8, 2, None).unwrap();
    state.attempts.get_mut(&8).unwrap().suggestion = Some(folder(PathBuf::new()));
    let retry = state.begin(8, 2, None).unwrap();
    state.cancel(8, 2, abandoned);
    state.cancel(8, 2, newer);
    assert_eq!(state.pending_for_edit(8, 2), Some(retry));
    state.cancel(8, 2, retry);
    assert!(state.attempts.is_empty());
}

#[test]
fn retries_transient_failure_once_and_respects_cancellation() {
    for code in [
        NetError::Timeout,
        NetError::Connection,
        NetError::Http(502),
        NetError::Http(503),
        NetError::Http(504),
    ] {
        let mut calls = 0;
        let run = send_request(
            || {
                calls += 1;
                Ok(if calls == 1 {
                    Err(code)
                } else {
                    Ok(b"result".to_vec())
                })
            },
            || {},
        );
        assert_eq!(calls, 2);
        assert_eq!(run.unwrap(), b"result");
    }
    for code in [
        NetError::MissingKey,
        NetError::InvalidBody,
        NetError::Transport,
        NetError::Http(302),
        NetError::Http(400),
        NetError::Http(401),
        NetError::Http(403),
        NetError::Http(429),
    ] {
        assert!(send_request(|| Ok(Err(code)), || panic!("permanent failure retried")).is_err());
    }
    let mut calls = 0;
    assert!(
        send_request(
            || {
                calls += 1;
                Ok(Err(NetError::Http(503)))
            },
            || {}
        )
        .is_err()
    );
    assert_eq!(calls, 2);
    let active = std::cell::Cell::new(true);
    let mut sent = 0;
    assert!(
        send_request(
            || {
                if !active.get() {
                    return Err("cancelled".into());
                }
                sent += 1;
                Ok(Err(NetError::Http(503)))
            },
            || active.set(false)
        )
        .is_err()
    );
    assert_eq!(sent, 1);
}

#[test]
fn filing_moves_the_current_saved_document_and_preserves_existing_files() {
    let base = std::env::temp_dir().join(format!("jot-filing-{}", std::process::id()));
    let dest = base.join("managed");
    fs::create_dir_all(&dest).unwrap();
    let dest = folder(fs::canonicalize(dest).unwrap());
    let mut notes = Notes::load(base.join("notes")).unwrap();
    let id = notes.new_note(None, "private source window".into());
    assert!(notes.filing_note(id, 0).is_err());
    notes.save(id, 0, " \n ".into()).unwrap();
    assert_eq!(notes.filing_note(id, 1).err(), Some("请输入正文后再归档"));
    notes.save(id, 1, "# 设计".into()).unwrap();
    let location = notes.filing_note(id, 2).unwrap().location.clone();
    assert!(apply_destination(&mut notes, id, 1, location.as_ref(), &dest, &dest).is_err());
    let mut changed = dest.clone();
    changed.classify = false;
    assert!(apply_destination(&mut notes, id, 2, location.as_ref(), &dest, &changed).is_err());
    let source = notes.disk_path(id).unwrap().to_owned();
    fs::write(&source, "外部编辑").unwrap();
    assert!(verify_saved_note(notes.filing_note(id, 2).unwrap()).is_err());
    assert!(apply_destination(&mut notes, id, 2, location.as_ref(), &dest, &dest).is_err());
    assert_eq!(fs::read_to_string(&source).unwrap(), "外部编辑");
    fs::write(&source, "# 设计").unwrap();
    // A matching filename belongs to its creator and must never be overwritten.
    let existing = dest.path.join("设计.md");
    fs::write(&existing, "原有文件").unwrap();
    assert!(apply_destination(&mut notes, id, 2, location.as_ref(), &dest, &dest).is_ok());
    assert_eq!(fs::read_to_string(&existing).unwrap(), "原有文件");
    let assigned = dest.path.join("设计 (2).md");
    assert_eq!(
        notes.note(id).unwrap().disk_path(),
        Some(assigned.as_path())
    );
    assert_eq!(fs::read_to_string(&assigned).unwrap(), "# 设计");
    let archived = notes.filing_note(id, 2).unwrap().location.clone();
    let second = base.join("other");
    fs::create_dir(&second).unwrap();
    let mut second = folder(second.canonicalize().unwrap());
    second.id += 1;
    assert!(location != archived);
    assert!(apply_destination(&mut notes, id, 2, location.as_ref(), &second, &second).is_err());
    let version = notes
        .save(id, 2, "# 设计\n\n已改为测试计划".into())
        .unwrap();
    assert!(apply_destination(&mut notes, id, 2, archived.as_ref(), &second, &second).is_err());
    assert!(
        apply_destination(&mut notes, id, version, archived.as_ref(), &second, &second).is_ok()
    );
    assert!(!assigned.exists());
    let filed = notes.filing_note(id, version).unwrap();
    assert_eq!(filed.location.as_ref().unwrap().folder, Some(second.id));
    assert_eq!(
        fs::read_to_string(filed.disk_path().unwrap()).unwrap(),
        "# 设计\n\n已改为测试计划"
    );
    let external = notes.open_file(&existing).unwrap();
    assert!(notes.filing_note(external, 1).is_err());
    assert!(apply_destination(&mut notes, external, 1, None, &dest, &dest).is_err());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn matching_the_current_folder_does_not_create_a_move_ticket() {
    let mut filing = Filing::load(PathBuf::new());
    filing.config.enabled = true;
    let current = folder(PathBuf::from("archive"));
    let source = NoteLocation {
        folder: Some(current.id),
        path: current.path.join("document.md"),
    };
    let ticket = filing.begin(1, 1, Some(source)).unwrap();
    let reply = filing
        .propose(
            1,
            1,
            ticket,
            Ok(Some(Suggestion {
                folder: current,
                reason: None,
            })),
        )
        .unwrap();
    assert!(
        matches!(reply, Some(FilingReply::Message { message }) if message == "AI 更推荐留在当前目录")
    );
    assert!(filing.take_suggestion(1, 1, ticket).is_err());
}

use crate::net::send;

#[test]
#[ignore = "requires a local HTTP listener"]
fn loopback_choice_requires_confirmation_before_writing() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    const TEXT: &str = "# 周会记录\n本次会议集中讨论新版本的研发设计与代码评审计划。";
    const PREFERENCE: &str = "归入内容最具体的项目目录。";
    const MODEL: &str = "filing-fixture";
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base_url = format!("http://{}/gateway", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        for (route, key, reject_temperature) in [
            ("chat/completions", "chat-fixture", true),
            ("chat/completions", "chat-fixture", false),
            ("systemone", "jev-fixture", false),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line, format!("POST /gateway/v1/{route} HTTP/1.1\r\n"));
            let mut headers = HashMap::new();
            loop {
                line.clear();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
                let (name, value) = line.trim_end().split_once(':').unwrap();
                headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
            }
            assert_eq!(headers["authorization"], format!("Bearer {key}"));
            assert_eq!(headers["content-type"], "application/json");
            let mut body = vec![0; headers["content-length"].parse().unwrap()];
            reader.read_exact(&mut body).unwrap();
            let json: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(json["model"], MODEL);
            let criteria = json!({
                "folder_7":"研发：项目设计与代码评审",
                "other":"其他：没有合适的目录，或信息不足"
            });
            let (status, answer) = if route == "systemone" {
                assert_eq!(json.as_object().unwrap().len(), 3);
                assert_eq!(json["state"], TEXT);
                let questions = json["questions"].as_object().unwrap();
                assert_eq!(questions.len(), 1);
                let decision = &questions["destination"];
                assert_eq!(decision["type"], "choice");
                assert!(
                    decision["instructions"]
                        .as_str()
                        .unwrap()
                        .contains(PREFERENCE)
                );
                assert_eq!(decision["criteria"], criteria);
                (
                    "200 OK",
                    json!({"answers":{"destination":{"type":"choice","choice":"folder_7"}}}),
                )
            } else {
                assert_eq!(json["top_p"], 1);
                let format = &json["response_format"]["json_schema"];
                assert_eq!(format["strict"], true);
                assert_eq!(
                    format["schema"]["properties"]["choice"]["enum"],
                    json!(["folder_7", "other"])
                );
                let messages = json["messages"].as_array().unwrap();
                assert_eq!(messages[0]["role"], "system");
                assert!(
                    messages[0]["content"]
                        .as_str()
                        .unwrap()
                        .contains("归档助手")
                );
                let input: Value =
                    serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
                assert_eq!(
                    input,
                    json!({"document":TEXT,"candidate_folders":criteria,"user_preferences":PREFERENCE})
                );
                if reject_temperature {
                    assert_eq!(json["temperature"], 0);
                    (
                        "400 Bad Request",
                        json!({"error":{"param":"temperature","code":"unsupported_value"}}),
                    )
                } else {
                    assert!(json.get("temperature").is_none());
                    let result =
                        json!({"choice":"folder_7","confidence":"high","reason":"匹配研发设计"})
                            .to_string();
                    (
                        "200 OK",
                        json!({"choices":[{"finish_reason":"stop","message":{"content":result}}]}),
                    )
                }
            };
            let answer = answer.to_string();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                answer.len()
            )
            .unwrap();
            stream.write_all(answer.as_bytes()).unwrap();
        }
    });

    let base = std::env::temp_dir().join(format!("jot-loopback-filing-{}", std::process::id()));
    let archive = base.join("archive");
    fs::create_dir_all(&archive).unwrap();
    let archive = archive.canonicalize().unwrap();
    let config = base.join("folders.json");
    fs::create_dir(base.join("private")).unwrap();
    let mut private = folder(base.join("private").canonicalize().unwrap());
    private.id = 9;
    private.name = "excluded".into();
    private.classify = false;
    write_json(&config, &[folder(archive.clone()), private]).unwrap();
    let folders = Folders::load_fixture(config).unwrap();
    let candidates = folders.filing_candidates();
    let mut notes = Notes::load(base.join("notes")).unwrap();
    let id = notes.new_note(None, "local source window".into());
    let version = notes.save(id, 0, TEXT.into()).unwrap();
    let source = notes.disk_path(id).unwrap().to_owned();
    let mut filing = Filing::load(base.join("filing.json"));
    filing.config.enabled = true;
    let note = notes.filing_note(id, version).unwrap();
    let ticket = filing.begin(id, version, note.location.clone()).unwrap();
    verify_saved_note(note).unwrap();
    let payload = request(&note.markdown, &candidates, MODEL).unwrap();
    let query = |protocol: AiProtocol, key: &str| {
        let url = protocol.service_url(&base_url).unwrap();
        query_model(
            protocol,
            &url,
            &payload,
            PREFERENCE,
            &candidates,
            |payload| Ok(send(&url, key, payload)),
        )
    };
    let chat = query(AiProtocol::OpenAiChat, "chat-fixture")
        .unwrap()
        .unwrap();
    assert_eq!(chat.folder.id, 7);
    assert_eq!(chat.reason.as_deref(), Some("匹配研发设计"));
    let result = query(AiProtocol::JevSystemOne, "jev-fixture");
    server.join().unwrap();
    let proposal = filing
        .propose(id, version, ticket, result.map_err(|e| e.to_string()))
        .unwrap();
    assert!(
        matches!(proposal, Some(FilingReply::Suggestion { folder, ticket: expected, reason: None }) if folder == "研发" && expected == ticket)
    );
    assert_eq!(fs::read_dir(&archive).unwrap().count(), 0);
    assert_eq!(fs::read_to_string(&source).unwrap(), TEXT);
    assert!(filing.take_suggestion(id, version, ticket + 1).is_err());
    let (origin, chosen) = filing.take_suggestion(id, version, ticket).unwrap();
    apply_destination(
        &mut notes,
        id,
        version,
        origin.as_ref(),
        &chosen,
        folders.destination(chosen.id).unwrap(),
    )
    .unwrap();
    assert!(filing.take_suggestion(id, version, ticket).is_err());
    assert!(!source.exists());
    let moved = notes.disk_path(id).unwrap();
    assert_eq!(moved.parent().unwrap(), archive);
    assert_eq!(fs::read_to_string(moved).unwrap(), TEXT);
    fs::remove_dir_all(base).unwrap();
}
#[test]
fn local_mode_can_be_enabled_without_online_credentials_or_address() {
    let mut config = Config {
        enabled: true,
        mode: FilingMode::Local,
        ..Config::default()
    };
    assert!(config.validate().is_ok());
    let mut saved = serde_json::to_value(&config).unwrap();
    saved.as_object_mut().unwrap().remove("mode");
    let mut previous = Config::load(saved.to_string().as_bytes()).unwrap();
    assert!(previous.mode == FilingMode::Online);
    assert!(previous.validate().is_err());
}
