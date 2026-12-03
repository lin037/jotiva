pub(crate) mod local_filing;
mod prompt;
pub(crate) mod provider;
pub(crate) mod tasks;
pub(crate) mod tool;

#[derive(Debug)]
pub(crate) enum AiError {
    ShortNote,
    TooManyFolders,
    InvalidJson,
    InvalidChoice,
    Rejected(String),
    Network(crate::net::NetError),
}

impl std::fmt::Display for AiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::ShortNote => "正文至少需要 20 个文字或数字，便于 AI 判断主题",
            Self::TooManyFolders => "AI 一次最多可比较 254 个归档文件夹，请手动选择",
            Self::InvalidJson => "AI 返回了无效的 JSON",
            Self::InvalidChoice => "AI 的回答不在归档候选项中，便签仍在原位置",
            Self::Rejected(reason) => reason,
            Self::Network(error) => return std::fmt::Display::fmt(error, f),
        };
        f.write_str(crate::i18n::t(message))
    }
}
