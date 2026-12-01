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
    PromptJson,
}

impl StructuredMode {
    pub fn next(self) -> Option<Self> {
        match self {
            Self::JsonSchema => Some(Self::NativeTool),
            Self::NativeTool => Some(Self::PromptJson),
            Self::PromptJson => None,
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
    let system = if mode != StructuredMode::PromptJson {
        instructions.to_owned()
    } else {
        format!(
            "{instructions}\n\n{}\n{schema}",
            include_str!("prompts/structured_output.md").trim()
        )
    };
    let mut body = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": input}
        ]
    });
    if mode == StructuredMode::JsonSchema {
        body["response_format"] = json!({"type":"json_schema","json_schema":{"name":T::NAME,"strict":true,"schema":schema}});
    } else if mode == StructuredMode::NativeTool {
        body["tools"] =
            json!([{"type":"function","function":{"name":T::NAME,"parameters":schema}}]);
        body["tool_choice"] = json!({"type":"function","function":{"name":T::NAME}});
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
    let mut text = text.trim();
    while let Some(reasoning) = text.strip_prefix("<think>") {
        text = reasoning.split_once("</think>")?.1.trim();
    }
    if let Some(fenced) = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
    {
        text = fenced.strip_suffix("```")?.trim();
    }
    serde_json::from_str(text).ok()
}
