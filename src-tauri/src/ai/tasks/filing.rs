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
    pub(crate) fn systemone(&self) -> Value {
        json!({"model":self.model,"state":self.text,"questions":{"destination":{
            "type":"choice","instructions":include_str!("../prompts/systemone_destination.md").trim(),
            "criteria":self.criteria
        }}})
    }

    pub(crate) fn chat(&self, mode: StructuredMode, preferences: &str) -> Value {
        let input = json!({"note":self.text,"candidate_folders":self.criteria,"user_preferences":preferences});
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
    let (choice, low, reason) = if protocol == AiProtocol::JevSystemOne {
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
        let msg = &reply["choices"][0]["message"];
        if !msg["refusal"].is_null() {
            return Err(AiError::InvalidChoice);
        }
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

fn ignored_format(body: &[u8]) -> bool {
    let Ok(reply) = serde_json::from_slice::<Value>(body) else {
        return false;
    };
    let msg = &reply["choices"][0]["message"];
    msg["refusal"].is_null()
        && (msg["tool_calls"].is_null() || msg["tool_calls"].as_array().is_some_and(Vec::is_empty))
        && msg["content"].as_str().is_some_and(|text| {
            let text = text.trim();
            !text.is_empty() && !text.starts_with(['{', '[', '<', '`'])
        })
}

type ModeCache = Mutex<HashMap<(String, String), StructuredMode>>;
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
    if protocol == AiProtocol::JevSystemOne {
        return destination(protocol, &send(&input.systemone())?, folders);
    }
    let key = (url.to_owned(), input.model.clone());
    let mut mode = if protocol == AiProtocol::CustomEndpoint {
        StructuredMode::PromptJson
    } else {
        MODES
            .lock()
            .unwrap()
            .get(&key)
            .copied()
            .unwrap_or(StructuredMode::JsonSchema)
    };
    loop {
        match send(&input.chat(mode, preferences)) {
            Err(AiError::Network(NetError::Http(400 | 422 | 501))) if mode.next().is_some() => {
                mode = mode.next().unwrap();
            }
            Ok(body) if mode.next().is_some() && ignored_format(&body) => {
                mode = mode.next().unwrap()
            }
            Ok(body) => {
                let result = destination(protocol, &body, folders)?;
                if protocol == AiProtocol::OpenAiChat {
                    MODES.lock().unwrap().insert(key, mode);
                }
                return Ok(result);
            }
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
                match calls {
                    1 => { assert_eq!(wire["response_format"]["json_schema"]["strict"], true); return Ok(Err(NetError::Http(400))); }
                    2 => { assert_eq!(wire["tool_choice"]["function"]["name"], "destination"); return Ok(Err(NetError::Http(422))); }
                    _ => assert!(wire.get("tools").is_none() && wire.get("response_format").is_none())
                }
                let user: Value = serde_json::from_str(wire["messages"][1]["content"].as_str().unwrap()).unwrap();
                assert_eq!(user["user_preferences"], "fixture preference");
                Ok(Ok(json!({"choices":[{"message":{"content":r#"{"choice":"other","reason":"no match","confidence":"low"}"#}}]}).to_string().into_bytes()))
            }).unwrap();
        }
        assert_eq!(calls, 4);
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
