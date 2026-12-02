use super::ffi::{free, jot_filing_credential, jot_read_endpoint_key};
use crate::platform::{
    CredentialError, CredentialKind, CredentialStore, FILING_KEY_ACCOUNT, KeyAction, Native,
};
use std::ffi::{CStr, CString};

fn credential(
    service: &str,
    kind: CredentialKind,
    url: &str,
    action: KeyAction,
) -> Result<bool, CredentialError> {
    let labels = [
        if matches!(kind, CredentialKind::ImageUpload) {
            "保存图片上传密钥"
        } else {
            "保存 AI API 密钥"
        },
        if url == FILING_KEY_ACCOUNT {
            "此密钥将用于以下接口格式，并保存在 macOS 钥匙串中。"
        } else {
            "此密钥将用于以下地址，并保存在 macOS 钥匙串中。"
        },
        "API 密钥",
        "存入钥匙串",
        "取消",
        kind.prompt_target(url),
    ]
    .into_iter()
    .map(|text| super::ffi::to_cstring(crate::i18n::t(text)))
    .collect::<Result<Vec<_>, _>>()?;
    let pointers = labels
        .iter()
        .map(|label| label.as_ptr())
        .collect::<Vec<_>>();
    let scope = super::ffi::to_cstring(kind.scope())?;
    let service = CString::new(service).map_err(|_| CredentialError::InvalidFormat)?;
    let address = CString::new(url).map_err(|_| CredentialError::InvalidFormat)?;
    let has_key = match unsafe {
        jot_filing_credential(
            service.as_ptr(),
            scope.as_ptr(),
            address.as_ptr(),
            action as i32,
            pointers.as_ptr(),
        )
    } {
        0 => false,
        1 => true,
        -2 => return Err(CredentialError::Cancelled),
        -3 => return Err(CredentialError::InvalidFormat),
        _ => return Err("无法访问 macOS 钥匙串，请检查 Jotiva 的访问权限".into()),
    };
    Ok(has_key)
}
impl CredentialStore for Native {
    fn read_key(
        service: &str,
        kind: CredentialKind,
        url: &str,
    ) -> Result<Option<String>, CredentialError> {
        let scope = super::ffi::to_cstring(kind.scope())?;
        let service = CString::new(service).map_err(|e| e.to_string())?;
        let url = CString::new(url).map_err(|e| e.to_string())?;
        let mut out = std::ptr::null_mut();
        match unsafe {
            jot_read_endpoint_key(service.as_ptr(), scope.as_ptr(), url.as_ptr(), &mut out)
        } {
            0 => Ok(None),
            1 => {
                let token = unsafe { CStr::from_ptr(out) }
                    .to_string_lossy()
                    .into_owned();
                unsafe { free(out.cast()) };
                Ok(Some(token))
            }
            _ => Err("无法访问 macOS 钥匙串，请检查 Jotiva 的访问权限".into()),
        }
    }
    fn has_key(service: &str, kind: CredentialKind, url: &str) -> Result<bool, CredentialError> {
        credential(service, kind, url, KeyAction::Check)
    }
    fn prompt_and_save(
        service: &str,
        kind: CredentialKind,
        url: &str,
    ) -> Result<(), CredentialError> {
        credential(service, kind, url, KeyAction::Set).map(|_| ())
    }
    fn remove_key(service: &str, kind: CredentialKind, url: &str) -> Result<(), CredentialError> {
        credential(service, kind, url, KeyAction::Remove).map(|_| ())
    }
}
