use crate::platform::{CredentialError, CredentialKind, CredentialStore, Native};
use std::{
    io::Write,
    process::{Command, Stdio},
};
fn command(action: &str, service: &str, kind: CredentialKind, url: &str) -> Command {
    let mut c = Command::new("secret-tool");
    c.arg(action);
    if action == "store" {
        c.arg(format!("--label=Jotiva {}", kind.scope()));
    }
    c.args([
        "application",
        service,
        "scope",
        kind.scope(),
        "endpoint",
        url,
    ]);
    c
}
impl CredentialStore for Native {
    fn read_key(
        service: &str,
        kind: CredentialKind,
        url: &str,
    ) -> Result<Option<String>, CredentialError> {
        let out = command("lookup", service, kind, url)
            .output()
            .map_err(|e| format!("无法调用 Secret Service 的 secret-tool：{e}"))?;
        if out.status.success() {
            return String::from_utf8(out.stdout)
                .map(|s| Some(s.trim_end().to_owned()))
                .map_err(|e| e.to_string().into());
        }
        if out.status.code() == Some(1) && out.stderr.is_empty() {
            Ok(None)
        } else {
            Err("无法读取系统密码库".into())
        }
    }
    fn remove_key(service: &str, kind: CredentialKind, url: &str) -> Result<(), CredentialError> {
        if Self::read_key(service, kind, url)?.is_none() {
            return Ok(());
        }
        let status = command("clear", service, kind, url)
            .status()
            .map_err(|e| e.to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err("无法移除密钥".into())
        }
    }
    fn prompt_and_save(
        service: &str,
        kind: CredentialKind,
        url: &str,
    ) -> Result<(), CredentialError> {
        let title = format!("Jotiva · {}", kind.prompt_target(url));
        let out = Command::new("zenity")
            .args(["--password", "--title", &title])
            .output()
            .map_err(|e| format!("无法打开 zenity 密码输入框：{e}"))?;
        if !out.status.success() {
            return Err(CredentialError::Cancelled);
        }
        let raw = String::from_utf8(out.stdout).map_err(|e| e.to_string())?;
        let key = raw.trim_end_matches('\n');
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(CredentialError::InvalidFormat);
        }
        let mut child = command("store", service, kind, url)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(key.as_bytes())
            .map_err(|e| e.to_string())?;
        if child.wait().map_err(|e| e.to_string())?.success() {
            Ok(())
        } else {
            Err("系统密码库未能保存密钥".into())
        }
    }
}
