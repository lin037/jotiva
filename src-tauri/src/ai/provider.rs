use super::AiError;
use crate::net::{NetError, endpoint};
use crate::platform::{CredentialKind, CredentialStore, FILING_KEY_ACCOUNT, Native};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AiProtocol {
    OpenAiChat,
    JevSystemOne,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct PreviousCredential {
    pub address: String,
    pub untyped: bool,
}

impl AiProtocol {
    pub(crate) fn is_systemone(self) -> bool {
        self == Self::JevSystemOne
    }

    pub(crate) fn credential_kind(self) -> CredentialKind {
        match self {
            Self::OpenAiChat => CredentialKind::AiChat,
            Self::JevSystemOne => CredentialKind::AiJev,
        }
    }

    pub(crate) fn key_accounts(
        self,
        previous: Option<&PreviousCredential>,
    ) -> impl DoubleEndedIterator<Item = (CredentialKind, &str)> {
        let kind = self.credential_kind();
        [
            Some((kind, FILING_KEY_ACCOUNT)),
            previous.map(|key| (kind, key.address.as_str())),
            previous
                .filter(|key| key.untyped)
                .map(|key| (CredentialKind::Ai, key.address.as_str())),
        ]
        .into_iter()
        .flatten()
    }

    pub(crate) fn service_url(self, address: &str) -> Result<String, String> {
        let mut url = endpoint(address)?;
        let suffix = match self {
            Self::OpenAiChat => "chat/completions",
            Self::JevSystemOne => "systemone",
        };
        let base = url.path().trim_end_matches('/');
        if base.ends_with(&format!("/{suffix}")) {
            return Ok(url.into());
        }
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

pub(crate) fn post(
    service: &str,
    protocol: AiProtocol,
    url: &str,
    previous: Option<&PreviousCredential>,
    payload: &Value,
) -> Result<Vec<u8>, NetError> {
    for (kind, account) in protocol.key_accounts(previous) {
        if let Some(key) =
            Native::read_key(service, kind, account).map_err(|_| NetError::MissingKey)?
        {
            return crate::net::send(url, &key, payload);
        }
    }
    Err(NetError::MissingKey)
}
