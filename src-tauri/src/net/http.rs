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
            Self::Http(status) => {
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
    if response.status().as_u16() != 200 {
        return Err(NetError::Http(response.status().as_u16()));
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
