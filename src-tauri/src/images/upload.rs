use super::config::{UploadMethod, UploadSettings};
use reqwest::blocking::multipart;
use std::{io::Read, time::Duration};

use crate::net::http_endpoint;

const FILENAME: &str = "{filename}";
const KEY_SAMPLE: &str = "jotiva-image-filename";

pub(super) fn filename_url(template: &str, name: &str) -> Result<tauri::Url, String> {
    let (before, after) = template
        .split_once(FILENAME)
        .filter(|(before, after)| {
            !after.contains(FILENAME) && !before.contains(KEY_SAMPLE) && !after.contains(KEY_SAMPLE)
        })
        .ok_or("PUT 地址必须在路径中包含一个 {filename}。")?;
    let probe = http_endpoint(&format!("{before}{KEY_SAMPLE}{after}"))?;
    if !probe.path().contains(KEY_SAMPLE) {
        return Err("PUT 地址必须在路径中包含一个 {filename}。".into());
    }
    const SEGMENT: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS
        .add(b' ')
        .add(b'%')
        .add(b'?')
        .add(b'#')
        .add(b'/')
        .add(b'\\');
    let name = percent_encoding::utf8_percent_encode(name, SEGMENT);
    http_endpoint(&format!("{before}{name}{after}"))
}

pub(super) fn credential_address(
    method: UploadMethod,
    address: &str,
) -> Result<tauri::Url, String> {
    match method {
        UploadMethod::Multipart => http_endpoint(address),
        UploadMethod::Put => filename_url(address, KEY_SAMPLE),
    }
}

pub(super) fn credential(service: &str, address: &str) -> Result<String, String> {
    use crate::platform::{CredentialKind, CredentialStore, Native};
    let token = Native::read_key(service, CredentialKind::ImageUpload, address)
        .map_err(|e| e.to_string())?;
    token.ok_or_else(|| "请先为此上传地址设置密钥".into())
}

pub(super) fn send(
    config: &UploadSettings,
    name: &str,
    mime: &str,
    bytes: Vec<u8>,
    key: Option<&str>,
) -> Result<String, String> {
    let (url, public) = match config.method {
        UploadMethod::Multipart => (http_endpoint(&config.endpoint)?, None),
        UploadMethod::Put => (
            filename_url(&config.endpoint, name)?,
            Some(filename_url(&config.public_url, name)?),
        ),
    };
    let client = crate::net::client(&url, Duration::from_secs(45)).map_err(|e| e.to_string())?;
    let mut request = match config.method {
        UploadMethod::Multipart => {
            let part = multipart::Part::bytes(bytes)
                .file_name(name.to_owned())
                .mime_str(mime)
                .map_err(|e| e.to_string())?;
            client
                .post(url)
                .multipart(multipart::Form::new().part(config.field.clone(), part))
        }
        UploadMethod::Put => client
            .put(url)
            .header(reqwest::header::CONTENT_TYPE, mime)
            .body(bytes),
    };
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let reply = request.send().map_err(|e| e.without_url().to_string())?;
    if !reply.status().is_success() {
        return Err(format!(
            "{} (HTTP {})",
            crate::i18n::t("图片上传失败"),
            reply.status().as_u16()
        ));
    }
    if let Some(public) = public {
        return Ok(public.into());
    }
    const MAX_REPLY: usize = 64 * 1024;
    let mut body = Vec::new();
    reply
        .take(MAX_REPLY as u64 + 1)
        .read_to_end(&mut body)
        .map_err(|e| e.to_string())?;
    if body.len() > MAX_REPLY {
        return Err("上传响应过大".into());
    }
    let json: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| "上传服务未返回 JSON")?;
    let link = json
        .pointer(&config.response_pointer)
        .and_then(|v| v.as_str())
        .ok_or("响应中找不到图片地址")?;
    let link = tauri::Url::parse(link).map_err(|_| "无效的图片地址")?;
    if !matches!(link.scheme(), "http" | "https")
        || !link.has_host()
        || !link.username().is_empty()
        || link.password().is_some()
    {
        return Err("上传服务须返回 HTTP 或 HTTPS 图片地址".into());
    }
    Ok(link.into())
}
