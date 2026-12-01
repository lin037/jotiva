use super::AiError;
use crate::net::{NetError, endpoint};
use crate::platform::{CredentialKind, CredentialStore, Native};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AiProtocol {
    OpenAiChat,
    JevSystemOne,
    CustomEndpoint,
}

impl AiProtocol {
    pub(crate) fn service_url(self, address: &str) -> Result<String, String> {
        let mut url = endpoint(address)?;
        let suffix = match self {
            Self::OpenAiChat => "chat/completions",
            Self::JevSystemOne => "systemone",
            Self::CustomEndpoint => return Ok(url.into()),
        };
        let base = url.path().trim_end_matches('/');
        let version = if base.ends_with("/v1") { "" } else { "/v1" };
        url.set_path(&format!("{base}{version}/{suffix}"));
        Ok(url.into())
    }
}

// Check consent and the note revision again before retrying a transient failure.
pub(crate) fn send_request(
    mut send: impl FnMut() -> Result<Result<Vec<u8>, NetError>, String>,
    delay: impl FnOnce(),
) -> Result<Vec<u8>, AiError> {
    match send().map_err(AiError::Rejected)? {
        Err(error) if error.retryable() => {
            delay();
            send().map_err(AiError::Rejected)?
        }
        result => result,
    }
    .map_err(AiError::Network)
}

pub(crate) fn post(service: &str, url: &str, payload: &Value) -> Result<Vec<u8>, NetError> {
    let key = Native::read_key(service, CredentialKind::Ai, url)
        .map_err(|_| NetError::MissingKey)?
        .ok_or(NetError::MissingKey)?;
    crate::net::send(url, &key, payload)
}
