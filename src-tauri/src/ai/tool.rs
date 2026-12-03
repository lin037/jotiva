use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub(crate) trait AiTool {
    type Arguments: DeserializeOwned;
    const NAME: &'static str;
    fn schema(criteria: &Value) -> Value;
}

macro_rules! define_ai_tool {
    ($tool:ident, $name:literal, $args:ty, $schema:expr) => {
        pub(crate) struct $tool;
        impl $crate::ai::tool::AiTool for $tool {
            type Arguments = $args;
            const NAME: &'static str = $name;
            fn schema(criteria: &serde_json::Value) -> serde_json::Value {
                ($schema)(criteria)
            }
        }
    };
}
pub(crate) use define_ai_tool;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StructuredMode {
    JsonSchema,
    NativeTool,
    JsonObject,
}

impl StructuredMode {
    pub fn next(self) -> Option<Self> {
        match self {
            Self::JsonSchema => Some(Self::NativeTool),
            Self::NativeTool => Some(Self::JsonObject),
            Self::JsonObject => None,
        }
    }
}

pub(crate) fn chat_request<T: AiTool>(
    model: &Value,
    instructions: &str,
    criteria: &Value,
    input: &str,
    mode: StructuredMode,
) -> Value {
    let schema = T::schema(criteria);
    let system = if mode != StructuredMode::JsonObject {
        instructions.to_owned()
    } else {
        format!(
            "{instructions}\n\n{}\n{schema}",
            include_str!("prompts/structured_output.md").trim()
        )
    };
    let mut body = json!({
        "model": model,
        "temperature": 0,
        "top_p": 1,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": input}
        ]
    });
    match mode {
        StructuredMode::JsonSchema => {
            body["response_format"] = json!({"type":"json_schema","json_schema":{"name":T::NAME,"strict":true,"schema":schema}});
        }
        StructuredMode::NativeTool => {
            body["tools"] = json!([{"type":"function","function":{"name":T::NAME,"strict":true,"parameters":schema}}]);
            body["tool_choice"] = json!({"type":"function","function":{"name":T::NAME}});
            body["parallel_tool_calls"] = json!(false);
        }
        StructuredMode::JsonObject => {
            body["response_format"] = json!({"type":"json_object"});
        }
    }
    body
}

pub(crate) fn arguments<T: AiTool>(message: &Value) -> Option<T::Arguments> {
    let text = match message.get("tool_calls") {
        None | Some(Value::Null) => message["content"].as_str()?,
        Some(calls) => match calls.as_array()?.as_slice() {
            [] => message["content"].as_str()?,
            [call] if call["function"]["name"] == T::NAME => {
                call["function"]["arguments"].as_str()?
            }
            _ => return None,
        },
    };
    let mut text = text.trim().trim_start_matches('\u{feff}').trim_start();
    while let Some(reasoning) = text.strip_prefix("<think>") {
        text = reasoning.split_once("</think>")?.1.trim();
    }

    parse_json(text).or_else(|| {
        let block = last_code_block(text).or_else(|| {
            // Also accept a single fence wrapped around inline JSON.
            let inline = text.strip_prefix("```")?.strip_suffix("```")?;
            Some(inline.strip_prefix("json").unwrap_or(inline))
        })?;
        parse_json(block)
    })
}

fn last_code_block(text: &str) -> Option<&str> {
    let mut start = None;
    let mut last = None;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let end = offset + line.len();
        let marker = line.trim();
        if let Some(begin) = start {
            if marker == "```" {
                last = Some(&text[begin..offset]);
                start = None;
            }
        } else if let Some(tag) = marker.strip_prefix("```")
            && tag.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            start = Some(end);
        }
        offset = end;
    }
    if start.is_some() { None } else { last }
}

fn parse_json<T: DeserializeOwned>(text: &str) -> Option<T> {
    let text = text.trim().trim_start_matches('\u{feff}');
    if let Ok(value) = serde_json::from_str(text) {
        return Some(value);
    }
    let mut repaired = String::with_capacity(text.len());
    let mut quoted = false;
    let mut escaped = false;
    for (offset, character) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if quoted && character == '\\' {
            escaped = true;
        } else if character == '"' {
            quoted = !quoted;
        } else if !quoted
            && character == ','
            && text[offset + 1..].trim_start().starts_with(['}', ']'])
        {
            continue;
        }
        repaired.push(character);
    }
    if repaired.len() == text.len() {
        return None;
    }
    serde_json::from_str(&repaired).ok()
}
