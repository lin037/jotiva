use super::endpoint;
use reqwest::blocking::Client;
use serde_json::Value;
use std::{fmt, io::Read, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NetError {
    MissingKey,
    Timeout,
    Connection,
    InvalidBody,
    Transport,
    Http(u16),
    UnsupportedSampling(u16, &'static str),
}

impl NetError {
    pub(crate) fn retryable(self) -> bool {
        matches!(
            self,
            Self::Timeout | Self::Connection | Self::Http(502..=504)
        )
    }
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::MissingKey => "此服务的 API 密钥不可用，请到「设置 → AI 智能归档」配置密钥",
            Self::Timeout => "AI 请求超时，可以重新归档",
            Self::Connection => "无法连接 AI，请检查网络后重试",
            Self::InvalidBody => "AI 响应过大或格式有误",
            Self::Transport => "无法建立安全连接，请检查接口地址和证书",
            Self::Http(401 | 403) => "AI 未接受此 API 密钥，请检查归档设置",
            Self::Http(429) => "AI 请求受限，请稍后重试",
            Self::Http(status) | Self::UnsupportedSampling(status, _) => {
                return f.write_str(
                    &crate::i18n::t("AI 智能归档未完成（HTTP {status}）")
                        .replace("{status}", &status.to_string()),
                );
            }
        };
        f.write_str(crate::i18n::t(message))
    }
}

pub(crate) fn client(url: &tauri::Url, timeout: Duration) -> Result<Client, reqwest::Error> {
    let mut builder = Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none());
    if matches!(url.host_str(), Some("127.0.0.1" | "[::1]")) {
        builder = builder.no_proxy();
    }
    builder.build()
}

pub(crate) fn send(url: &str, key: &str, payload: &Value) -> Result<Vec<u8>, NetError> {
    send_with_timeout(url, key, payload, Duration::from_secs(25))
}

fn send_with_timeout(
    url: &str,
    key: &str,
    payload: &Value,
    timeout: Duration,
) -> Result<Vec<u8>, NetError> {
    let url = endpoint(url).map_err(|_| NetError::Transport)?;
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(NetError::MissingKey);
    }
    let client = client(&url, timeout).map_err(|_| NetError::Transport)?;
    let response = client
        .post(url)
        .bearer_auth(key)
        .header("Content-Type", "application/json")
        .body(payload.to_string())
        .send()
        .map_err(|e| {
            if e.is_timeout() {
                NetError::Timeout
            } else if e.is_connect() {
                NetError::Connection
            } else {
                NetError::Transport
            }
        })?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(http_error(status, payload, response));
    }
    let mut body = Vec::new();
    response
        .take(131073)
        .read_to_end(&mut body)
        .map_err(|_| NetError::InvalidBody)?;
    if body.len() > 131072 || body.contains(&0) {
        return Err(NetError::InvalidBody);
    }
    Ok(body)
}

fn http_error(status: u16, payload: &Value, response: impl Read) -> NetError {
    if matches!(status, 400 | 422)
        && (payload.get("temperature").is_some() || payload.get("top_p").is_some())
    {
        let mut body = Vec::new();
        if response.take(8192).read_to_end(&mut body).is_ok()
            && let Ok(error) = serde_json::from_slice::<Value>(&body)
        {
            // Inspect only the structured parameter name. Provider error text stays private.
            let parameter = match error["error"]["param"].as_str() {
                Some("temperature") => Some("temperature"),
                Some("top_p") => Some("top_p"),
                _ => None,
            };
            if let Some(parameter) = parameter.filter(|name| payload.get(name).is_some()) {
                return NetError::UnsupportedSampling(status, parameter);
            }
        }
    }
    NetError::Http(status)
}

#[test]
fn chat_sampling_errors_only_use_rejected_parameters_sent_in_the_request() {
    let rejects_temperature = br#"{"error":{"code":"unsupported_value","param":"temperature","message":"provider details"}}"#;
    let rejects_top_p = br#"{"error":{"param":"top_p"}}"#;
    let payload = serde_json::json!({"temperature":0, "top_p":1});
    assert_eq!(
        http_error(400, &payload, rejects_temperature.as_slice()),
        NetError::UnsupportedSampling(400, "temperature")
    );
    assert_eq!(
        http_error(422, &payload, rejects_top_p.as_slice()),
        NetError::UnsupportedSampling(422, "top_p")
    );
    assert_eq!(
        http_error(401, &payload, rejects_temperature.as_slice()),
        NetError::Http(401)
    );
    assert_eq!(
        http_error(
            400,
            &serde_json::json!({"top_p":1}),
            rejects_temperature.as_slice()
        ),
        NetError::Http(400)
    );
    assert_eq!(
        http_error(
            400,
            &payload,
            br#"{"error":{"param":"response_format"}}"#.as_slice()
        ),
        NetError::Http(400)
    );
}

#[test]
#[ignore = "driven by the loopback HTTP fixture"]
fn loopback_transport() {
    let address = std::env::var("JOT_TEST_HTTP_URL").unwrap();
    let url = endpoint(&address).unwrap();
    assert!(matches!(url.host_str(), Some("127.0.0.1" | "[::1]")));
    let payload = serde_json::from_str(&std::env::var("JOT_TEST_HTTP_PAYLOAD").unwrap()).unwrap();
    let reply = send_with_timeout(&address, "qa-fixture-key", &payload, Duration::from_secs(1));
    let expected = std::env::var("JOT_TEST_HTTP_EXPECT").unwrap();
    match expected.as_str() {
        "ok" => assert_eq!(
            reply.unwrap(),
            br#"{"answers":{"destination":{"type":"choice","choice":"other"}}}"#
        ),
        "timeout" => assert_eq!(reply, Err(NetError::Timeout)),
        "invalid" => assert_eq!(reply, Err(NetError::InvalidBody)),
        "tls" => assert!(matches!(
            reply,
            Err(NetError::Transport | NetError::Connection)
        )),
        status => assert_eq!(reply, Err(NetError::Http(status.parse().unwrap()))),
    }
}
