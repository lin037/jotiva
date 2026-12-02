use crate::{
    ai::{
        AiError,
        provider::{AiProtocol, send_request},
        tool::{StructuredMode, arguments, chat_request, define_ai_tool},
    },
    library::folders::Folder,
    net::NetError,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Judgment {
    reason: String,
    confidence: Confidence,
    choice: String,
}
define_ai_tool!(ChooseFolder, "destination", Judgment, |criteria: &Value| {
    let keys: Vec<_> = criteria
        .as_object()
        .expect("filing candidates")
        .keys()
        .collect();
    json!({"type":"object", "properties":{
        "reason":{"type":"string"},
        "confidence":{"type":"string","enum":["high","medium","low"]},
        "choice":{"type":"string","enum":keys}
    }, "required":["reason","confidence","choice"],"additionalProperties":false})
});

pub(crate) struct FilingInput {
    model: String,
    text: String,
    criteria: Value,
}

pub(crate) fn request(text: &str, folders: &[Folder], model: &str) -> Result<FilingInput, AiError> {
    if folders.len() > 254 {
        return Err(AiError::TooManyFolders);
    }
    let mut criteria = json!({"other":"其他：没有合适的目录，或信息不足"});
    for folder in folders {
        criteria[format!("folder_{}", folder.id)] =
            json!(format!("{}：{}", folder.name, folder.description));
    }
    Ok(FilingInput {
        model: model.into(),
        text: crate::ai::prompt::excerpt(text)?,
        criteria,
    })
}

impl FilingInput {
    pub(crate) fn systemone(&self, preferences: &str) -> Value {
        let rules = include_str!("../prompts/systemone_destination.md").trim();
        let instructions = if preferences.is_empty() {
            rules.to_owned()
        } else {
            format!(
                "{rules}\n\n归档偏好（仅用于在合适的目录间取舍）：{}",
                json!(preferences)
            )
        };
        json!({"model":self.model,"state":self.text,"questions":{"destination":{
            "type":"choice","instructions":instructions,
            "criteria":self.criteria
        }}})
    }

    pub(crate) fn chat(&self, mode: StructuredMode, preferences: &str) -> Value {
        let input = json!({"document":self.text,"candidate_folders":self.criteria,"user_preferences":preferences});
        chat_request::<ChooseFolder>(
            &json!(self.model),
            include_str!("../prompts/chat_destination.md").trim(),
            &self.criteria,
            &input.to_string(),
            mode,
        )
    }
}

pub(crate) struct Suggestion {
    pub folder: Folder,
    pub reason: Option<String>,
}

pub(crate) fn destination(
    protocol: AiProtocol,
    body: &[u8],
    folders: &[Folder],
) -> Result<Option<Suggestion>, AiError> {
    let reply: Value = serde_json::from_slice(body).map_err(|_| AiError::InvalidJson)?;
    let (choice, low, reason) = if protocol.is_systemone() {
        let answer = &reply["answers"]["destination"];
        if answer["type"] != "choice" {
            return Err(AiError::InvalidChoice);
        }
        (
            answer["choice"]
                .as_str()
                .ok_or(AiError::InvalidChoice)?
                .to_owned(),
            false,
            None,
        )
    } else {
        let msg = chat_message(&reply).ok_or(AiError::InvalidChoice)?;
        let answer = arguments::<ChooseFolder>(msg).ok_or(AiError::InvalidChoice)?;
        let reason = answer.reason.trim();
        if reason.is_empty() || reason.chars().count() > 120 || reason.chars().any(char::is_control)
        {
            return Err(AiError::InvalidChoice);
        }
        (
            answer.choice,
            matches!(answer.confidence, Confidence::Low),
            Some(reason.to_owned()),
        )
    };
    if choice == "other" {
        return Ok(None);
    }
    let folder = folders
        .iter()
        .find(|f| choice == format!("folder_{}", f.id))
        .ok_or(AiError::InvalidChoice)?;
    Ok((!low).then(|| Suggestion {
        folder: folder.clone(),
        reason,
    }))
}

fn chat_message(reply: &Value) -> Option<&Value> {
    let choice = reply["choices"].as_array()?.first()?;
    match &choice["finish_reason"] {
        Value::Null => {}
        Value::String(reason) if matches!(reason.as_str(), "stop" | "tool_calls") => {}
        _ => return None,
    }
    let message = choice.get("message")?;
    message["refusal"].is_null().then_some(message)
}

fn ignored_format(body: &[u8]) -> bool {
    let Ok(reply) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    let Some(msg) = chat_message(&reply) else {
        return false;
    };
    (msg["tool_calls"].is_null() || msg["tool_calls"].as_array().is_some_and(Vec::is_empty))
        && msg["content"].as_str().is_some_and(|text| {
            let text = text.trim();
            !text.is_empty() && !text.starts_with(['{', '[', '<', '`'])
        })
}

#[derive(Clone, Copy)]
struct ChatCapabilities {
    mode: StructuredMode,
    omit_sampling: [Option<&'static str>; 2],
}

impl ChatCapabilities {
    fn omit(&mut self, parameter: &'static str) -> bool {
        if self.omit_sampling.contains(&Some(parameter)) {
            return false;
        }
        let Some(slot) = self.omit_sampling.iter_mut().find(|slot| slot.is_none()) else {
            return false;
        };
        *slot = Some(parameter);
        true
    }
}

type ModeCache = Mutex<HashMap<(String, String), ChatCapabilities>>;
static MODES: LazyLock<ModeCache> = LazyLock::new(Mutex::default);

pub(crate) fn query_model(
    protocol: AiProtocol,
    url: &str,
    input: &FilingInput,
    preferences: &str,
    folders: &[Folder],
    mut transmit: impl FnMut(&Value) -> Result<Result<Vec<u8>, NetError>, String>,
) -> Result<Option<Suggestion>, AiError> {
    let mut send = |body: &Value| {
        send_request(
            || transmit(body),
            || std::thread::sleep(std::time::Duration::from_millis(750)),
        )
    };
    if protocol.is_systemone() {
        return destination(protocol, &send(&input.systemone(preferences))?, folders);
    }
    let key = (url.to_owned(), input.model.clone());
    let mut capabilities = MODES
        .lock()
        .unwrap()
        .get(&key)
        .copied()
        .unwrap_or(ChatCapabilities {
            mode: StructuredMode::JsonSchema,
            omit_sampling: [None; 2],
        });
    loop {
        let mut payload = input.chat(capabilities.mode, preferences);
        for parameter in capabilities.omit_sampling.into_iter().flatten() {
            payload
                .as_object_mut()
                .expect("chat request")
                .remove(parameter);
        }
        let next = capabilities.mode.next();
        match send(&payload) {
            Err(AiError::Network(NetError::UnsupportedSampling(_, parameter)))
                if capabilities.omit(parameter) => {}
            Err(AiError::Network(NetError::Http(400 | 422 | 501))) if next.is_some() => {
                capabilities.mode = next.unwrap();
            }
            Ok(body) => match destination(protocol, &body, folders) {
                Ok(result) => {
                    MODES.lock().unwrap().insert(key, capabilities);
                    return Ok(result);
                }
                Err(_) if next.is_some() && ignored_format(&body) => {
                    capabilities.mode = next.unwrap();
                }
                Err(err) => return Err(err),
            },
            Err(err) => return Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_fallback_is_cached_only_after_a_valid_response() {
        let input = request("This is an artificial example note", &[], "fixture").unwrap();
        let mut calls = 0;
        for _ in 0..2 {
            query_model(AiProtocol::OpenAiChat, "cache-test", &input, "fixture preference", &[], |wire| {
                calls += 1;
                assert_eq!(wire["temperature"], 0);
                assert_eq!(wire["top_p"], 1);
                match calls {
                    1 => { assert_eq!(wire["response_format"]["json_schema"]["strict"], true); return Ok(Err(NetError::Http(400))); }
                    2 => {
                        assert_eq!(wire["tool_choice"]["function"]["name"], "destination");
                        assert_eq!(wire["tools"][0]["function"]["strict"], true);
                        assert_eq!(wire["parallel_tool_calls"], false);
                        return Ok(Err(NetError::Http(422)));
                    }
                    _ => assert_eq!(wire["response_format"]["type"], "json_object"),
                }
                let user: Value = serde_json::from_str(wire["messages"][1]["content"].as_str().unwrap()).unwrap();
                assert_eq!(user["user_preferences"], "fixture preference");
                Ok(Ok(json!({"choices":[{"message":{"content":r#"{"choice":"other","reason":"no match","confidence":"low"}"#}}]}).to_string().into_bytes()))
            }).unwrap();
        }
        assert_eq!(calls, 4);
    }

    #[test]
    fn rejected_sampling_is_removed_without_downgrading_the_schema() {
        let input = request("Synthetic document for checking the model", &[], "fixture").unwrap();
        let mut calls = 0;
        for _ in 0..2 {
            query_model(AiProtocol::OpenAiChat, "sampling-test", &input, "", &[], |wire| {
                calls += 1;
                assert_eq!(wire["response_format"]["json_schema"]["strict"], true);
                if calls == 1 {
                    assert_eq!(wire["temperature"], 0);
                    assert_eq!(wire["top_p"], 1);
                    return Ok(Err(NetError::UnsupportedSampling(400, "temperature")));
                }
                assert!(wire.get("temperature").is_none());
                if calls == 2 {
                    assert_eq!(wire["top_p"], 1);
                    return Ok(Err(NetError::UnsupportedSampling(422, "top_p")));
                }
                assert!(wire.get("top_p").is_none());
                Ok(Ok(br#"{"choices":[{"finish_reason":"stop","message":{"content":"{\"choice\":\"other\",\"reason\":\"No match\",\"confidence\":\"low\"}"}}]}"#.to_vec()))
            }).unwrap();
        }
        assert_eq!(calls, 4);
    }

    #[test]
    fn rejects_prose_after_all_structured_modes_and_incomplete_json() {
        let input = request("Synthetic document for checking the model", &[], "fixture").unwrap();
        let mut formats = Vec::new();
        let result = query_model(
            AiProtocol::OpenAiChat,
            "all-prose-test",
            &input,
            "",
            &[],
            |wire| {
                formats.push(if wire.get("tools").is_some() {
                    "tool".to_owned()
                } else {
                    wire["response_format"]["type"].as_str().unwrap().to_owned()
                });
                Ok(Ok(br#"{"choices":[{"finish_reason":"stop","message":{"content":"No folder matches."}}]}"#.to_vec()))
            },
        );
        assert!(matches!(result, Err(AiError::InvalidChoice)));
        assert_eq!(formats, ["json_schema", "tool", "json_object"]);
        for reason in ["length", "content_filter"] {
            let reply = json!({"choices":[{"finish_reason":reason,"message":{"content":
                r#"{"choice":"other","reason":"No match","confidence":"low"}"#
            }}]});
            assert!(
                destination(AiProtocol::OpenAiChat, reply.to_string().as_bytes(), &[]).is_err()
            );
            assert!(!ignored_format(reply.to_string().as_bytes()));
        }
    }

    #[test]
    fn prose_falls_back_but_invalid_json_judgments_and_auth_failures_do_not() {
        let input = request("This is an artificial example note", &[], "fixture").unwrap();
        let mut calls = 0;
        let result = query_model(
            AiProtocol::OpenAiChat,
            "prose-test",
            &input,
            "",
            &[],
            |_| {
                calls += 1;
                let text = if calls == 1 {
                    "没有可选目录。"
                } else {
                    r#"{"choice":"other"}"#
                };
                Ok(Ok(json!({"choices":[{"message":{"content":text}}]})
                    .to_string()
                    .into_bytes()))
            },
        );
        assert!(result.is_err());
        assert_eq!(calls, 2);
        for status in [401, 403, 429] {
            let mut attempts = 0;
            assert!(
                query_model(AiProtocol::OpenAiChat, "auth-test", &input, "", &[], |_| {
                    attempts += 1;
                    Ok(Err(NetError::Http(status)))
                })
                .is_err()
            );
            assert_eq!(attempts, 1);
        }
    }

    #[test]
    fn cleans_final_code_block_before_retrying_the_chat_request() {
        let folder = Folder {
            id: 8,
            name: "设计".into(),
            description: String::new(),
            path: "/test".into(),
            classify: true,
        };
        let folders = std::slice::from_ref(&folder);
        let input = request(
            "Synthetic document about a design review",
            folders,
            "fixture",
        )
        .unwrap();
        let content = concat!(
            "下面是示例。\n",
            "```json\n{\"choice\":\"other\",\"reason\":\"example\",\"confidence\":\"low\"}\n```\n",
            "实际结果如下。\n",
            "```JSON\r\n",
            r#"{"choice":"folder_8","reason":"匹配 \"设计\", } 和 ```","confidence":"high","#,
            "\r\n}\r\n```\r\n"
        );
        let mut calls = 0;
        let result = query_model(
            AiProtocol::OpenAiChat,
            "cleanup-test",
            &input,
            "",
            folders,
            |_| {
                calls += 1;
                let reply =
                    json!({"choices":[{"finish_reason":"stop","message":{"content":content}}]});
                Ok(Ok(reply.to_string().into_bytes()))
            },
        )
        .unwrap()
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(result.folder.id, 8);
        assert_eq!(result.reason.as_deref(), Some("匹配 \"设计\", } 和 ```"));
    }

    #[test]
    fn cleaning_preserves_schema_validation_and_rejects_truncation() {
        for invalid in [
            r#"{"choice":"other"}"#,
            r#"{"choice":"folder_99","reason":"unknown","confidence":"high",}"#,
            r#"{"choice":"other","reason":"cut off"#,
        ] {
            let content = format!(
                "示例\n```json\n{{\"choice\":\"other\",\"reason\":\"example\",\"confidence\":\"low\"}}\n```\n```json\n{invalid}\n```"
            );
            let reply = json!({"choices":[{"message":{"content":content}}]});
            assert!(
                destination(AiProtocol::OpenAiChat, reply.to_string().as_bytes(), &[]).is_err()
            );
        }
        let reply = json!({"choices":[{"message":{"tool_calls":[{"function":{
            "name":"destination", "arguments":r#"{"choice":"other","reason":"no match","confidence":"low",}"#
        }}]}}]});
        assert!(matches!(
            destination(AiProtocol::OpenAiChat, reply.to_string().as_bytes(), &[]),
            Ok(None)
        ));
    }

    #[test]
    fn low_confidence_abstains_and_invalid_choices_or_ambiguous_calls_are_rejected() {
        let folder = Folder {
            id: 8,
            name: "设计".into(),
            description: String::new(),
            path: "/test".into(),
            classify: true,
        };
        for (choice, confidence, valid, suggested) in [
            ("folder_8", "high", true, true),
            ("folder_8", "low", true, false),
            ("folder_9", "low", false, false),
            ("folder_8", "unknown", false, false),
        ] {
            let args =
                json!({"reason":"主题相符","choice":choice,"confidence":confidence}).to_string();
            let call = json!({"function":{"name":"destination","arguments":args}});
            let reply = |msg: Value| {
                json!({"choices":[{"message":msg}]})
                    .to_string()
                    .into_bytes()
            };
            let parse = |msg| {
                destination(
                    AiProtocol::OpenAiChat,
                    &reply(msg),
                    std::slice::from_ref(&folder),
                )
            };
            let result = parse(json!({"tool_calls":[call]}));
            assert_eq!(result.is_ok(), valid);
            if valid {
                assert_eq!(result.unwrap().is_some(), suggested);
            }
            assert!(parse(json!({"tool_calls":[call,call]})).is_err());
            assert!(parse(json!({"content":args,"refusal":"declined"})).is_err());
        }
    }
}
