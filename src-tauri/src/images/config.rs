use super::local;
use crate::net::http_endpoint;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FolderRule {
    pub(super) path: PathBuf,
    pub(super) mode: Destination,
    #[serde(default)]
    pub(super) directory: PathBuf,
    #[serde(default)]
    pub(super) subfolder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) upload_profile: Option<String>,
}

impl FolderRule {
    // Keep the part that already exists separate from the subdirectories created on first use.
    pub(super) fn fixed_path(&self) -> Result<Option<(PathBuf, PathBuf)>, String> {
        if self.mode != Destination::Fixed || self.directory.as_os_str().is_empty() {
            return Ok(None);
        }
        if self.directory.is_absolute() {
            return Ok(Some((self.directory.clone(), PathBuf::new())));
        }
        let suffix = self
            .directory
            .strip_prefix("${ruleDir}")
            .map_err(|_| "请填写绝对路径或以 ${ruleDir} 开头的路径")?;
        let mut base = self.path.clone();
        let mut parts = PathBuf::new();
        for part in suffix.components() {
            match part {
                std::path::Component::Normal(name)
                    if name.to_str().is_some_and(|name| {
                        !name.contains([':', '\\']) && !name.chars().any(char::is_control)
                    }) =>
                {
                    parts.push(name)
                }
                std::path::Component::Normal(_) => return Err("相对路径包含无效字符。".into()),
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir if parts.pop() || base.pop() => {}
                _ => return Err("图片目录不能超出磁盘根目录".into()),
            }
        }
        Ok(Some((base, parts)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    #[default]
    Relative,
    Fixed,
    Http,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum UploadMethod {
    #[default]
    Multipart,
    Put,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UploadSettings {
    pub(super) name: String,
    pub(super) method: UploadMethod,
    pub(super) endpoint: String,
    pub(super) field: String,
    pub(super) response_pointer: String,
    pub(super) bearer: bool,
    pub(super) public_url: String,
}

impl Default for UploadSettings {
    fn default() -> Self {
        Self {
            name: String::new(),
            method: UploadMethod::Multipart,
            endpoint: String::new(),
            field: "file".into(),
            response_pointer: "/url".into(),
            bearer: false,
            public_url: String::new(),
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct UploadProfile {
    pub(super) id: String,
    #[serde(flatten)]
    pub(super) settings: UploadSettings,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    #[serde(alias = "mode")]
    pub(super) default_mode: Destination,
    pub(super) rules: Vec<FolderRule>,
    pub(super) subfolder: String,
    pub(super) directory: PathBuf,
    // While uploads are the default, remember which local path the settings field shows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) local_directory_absolute: Option<bool>,
    pub(super) group_by_document: bool,
    pub(super) compress: bool,
    pub(super) uploads: Vec<UploadProfile>,
    pub(super) default_upload: Option<String>,
    // Previously persisted settings had a single upload service at the root.
    #[serde(flatten, skip_serializing)]
    pub(super) legacy_upload: UploadSettings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            default_mode: Destination::Relative,
            rules: Vec::new(),
            subfolder: "_assets".into(),
            directory: PathBuf::new(),
            local_directory_absolute: None,
            group_by_document: false,
            compress: false,
            uploads: Vec::new(),
            default_upload: None,
            legacy_upload: UploadSettings::default(),
        }
    }
}

impl Destination {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Relative => "relative",
            Self::Fixed => "fixed",
            Self::Http => "http",
        }
    }
}

impl Config {
    pub(super) fn upgrade_upload(&mut self) {
        let mut settings = std::mem::take(&mut self.legacy_upload);
        if !settings.endpoint.is_empty() && self.uploads.is_empty() {
            settings.name = "默认上传配置".into();
            let id = "default".to_owned();
            self.default_upload = Some(id.clone());
            self.uploads.push(UploadProfile { id, settings });
        }
    }

    fn upload(&self, id: Option<&str>) -> Option<&UploadProfile> {
        let id = id.or(self.default_upload.as_deref())?;
        self.uploads.iter().find(|profile| profile.id == id)
    }

    pub(super) fn upload_for(&self, document: &Path) -> Option<&UploadProfile> {
        self.upload(
            self.rule_for(document)
                .and_then(|rule| rule.upload_profile.as_deref()),
        )
    }

    pub(super) fn rule_for(&self, document: &Path) -> Option<&FolderRule> {
        self.rule_at(document.parent()?)
    }

    pub(super) fn rule_at(&self, directory: &Path) -> Option<&FolderRule> {
        self.rules
            .iter()
            .filter(|rule| directory.starts_with(&rule.path))
            .max_by_key(|rule| rule.path.components().count())
    }

    pub(super) fn mode_for(&self, document: &Path) -> Destination {
        self.rule_for(document)
            .map_or(self.default_mode, |rule| rule.mode)
    }

    pub(super) fn set_rule(&mut self, path: &Path, rule: Option<FolderRule>) {
        let index = self.rules.iter().position(|item| item.path == path);
        if let Some(mut rule) = rule {
            rule.path = path.to_owned();
            if let Some(index) = index {
                self.rules[index] = rule;
            } else {
                self.rules.push(rule);
            }
        } else if let Some(index) = index {
            self.rules.remove(index);
        }
    }

    pub(super) fn validate(&mut self, previous: &Self) -> Result<(), String> {
        local::validate_folder(&self.subfolder)?;
        let mut paths = HashSet::new();
        for rule in &mut self.rules {
            if !previous.rules.iter().any(|old| old.path == rule.path) {
                rule.path = existing_directory(&rule.path)?;
            }
            if !paths.insert(rule.path.clone()) {
                return Err("每个目录只能指定一种图片保存方式".into());
            }
            if rule.mode == Destination::Relative && !rule.subfolder.is_empty() {
                local::validate_folder(&rule.subfolder)?;
            }
            if rule.mode == Destination::Fixed {
                if rule.directory.is_absolute()
                    && !previous
                        .rules
                        .iter()
                        .any(|old| old.path == rule.path && old.directory == rule.directory)
                {
                    rule.directory = existing_directory(&rule.directory)?;
                }
                rule.fixed_path()?;
            }
        }
        if self.directory.as_os_str().is_empty() {
            if self.default_mode == Destination::Fixed
                || self.local_directory_absolute == Some(true)
                || self
                    .rules
                    .iter()
                    .any(|r| r.mode == Destination::Fixed && r.directory.as_os_str().is_empty())
            {
                return Err("请先选择用于统一存放图片的文件夹".into());
            }
        } else if self.directory != previous.directory {
            self.directory = existing_directory(&self.directory)?;
        }
        if (self.default_mode == Destination::Http && self.upload(None).is_none())
            || (self.default_upload.is_some() && self.upload(None).is_none())
            || self.rules.iter().any(|rule| {
                rule.mode == Destination::Http
                    && self.upload(rule.upload_profile.as_deref()).is_none()
            })
        {
            return Err("请选择有效的图片上传配置。".into());
        }
        Ok(())
    }
}

impl UploadSettings {
    pub(super) fn validate(&mut self) -> Result<(), String> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty()
            || self.name.chars().count() > 80
            || self.name.chars().any(char::is_control)
        {
            return Err("请输入 1–80 字的配置名称。".into());
        }
        if self.method == UploadMethod::Put {
            super::upload::filename_url(&self.endpoint, "image.png")?;
            super::upload::filename_url(&self.public_url, "image.png")?;
            return Ok(());
        }
        self.endpoint = http_endpoint(&self.endpoint)?.into();
        if self.field.is_empty()
            || self.field.len() > 100
            || !self
                .field
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        {
            return Err("上传字段名仅支持字母、数字、下划线、点和连字符".into());
        }
        if !self.response_pointer.is_empty() && !self.response_pointer.starts_with('/') {
            return Err("请填写返回 JSON 中图片链接的路径，例如 /data/url".into());
        }
        Ok(())
    }
}

pub(super) fn existing_directory(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() || !path.is_dir() {
        return Err("请选择已有的目录".into());
    }
    path.canonicalize().map_err(|e| e.to_string())
}
