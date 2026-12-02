use super::{CredentialStore, Native};
use serde::Deserialize;
use std::fmt;

pub(crate) const FILING_KEY_ACCOUNT: &str = "filing";

#[derive(Clone, Copy)]
pub(crate) enum CredentialKind {
    Ai,
    AiChat,
    AiJev,
    ImageUpload,
}
impl CredentialKind {
    pub(crate) fn scope(self) -> &'static str {
        match self {
            Self::Ai => "AI",
            Self::AiChat => "AI-Chat",
            Self::AiJev => "AI-Jev",
            Self::ImageUpload => "Images",
        }
    }

    pub(crate) fn prompt_target(self, account: &str) -> &str {
        match (self, account) {
            (Self::AiChat, FILING_KEY_ACCOUNT) => "OpenAI Chat",
            (Self::AiJev, FILING_KEY_ACCOUNT) => "Jev SystemOne",
            _ => account,
        }
    }
}
#[derive(Debug)]
pub(crate) enum CredentialError {
    Cancelled,
    InvalidFormat,
    AccessDenied(String),
}

impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(crate::i18n::t(match self {
            Self::Cancelled => "已取消配置密钥",
            Self::InvalidFormat => "请输入有效的 API 密钥",
            Self::AccessDenied(s) => s,
        }))
    }
}
impl From<String> for CredentialError {
    fn from(s: String) -> Self {
        Self::AccessDenied(s)
    }
}
impl From<&str> for CredentialError {
    fn from(s: &str) -> Self {
        Self::AccessDenied(s.into())
    }
}
#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
#[repr(i32)]
pub enum KeyAction {
    Check = 0,
    Set = 1,
    Remove = 2,
}

impl KeyAction {
    pub(crate) fn apply(
        self,
        service: &str,
        kind: CredentialKind,
        url: &str,
    ) -> Result<bool, CredentialError> {
        match self {
            Self::Check => Native::has_key(service, kind, url),
            Self::Set => Native::prompt_and_save(service, kind, url).map(|()| true),
            Self::Remove => Native::remove_key(service, kind, url).map(|()| false),
        }
    }
}
