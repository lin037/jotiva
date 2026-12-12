//! Use the same document groups as the installer. The webview can select a
//! declared group, never supply an application path, UTI or MIME type.
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Association {
    pub extensions: Vec<String>,
    pub current: Option<String>,
    pub is_default: bool,
    pub available: bool,
}

#[cfg(any(not(windows), test))]
pub(super) fn groups() -> Vec<tauri::utils::config::FileAssociation> {
    // Tauri omits bundle.fileAssociations from the generated runtime config.
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../tauri.conf.json")).expect("valid Tauri manifest");
    serde_json::from_value(manifest["bundle"]["fileAssociations"].clone())
        .expect("valid file associations")
}

#[cfg(any(not(windows), test))]
pub(super) fn group_to_change(
    groups: &[tauri::utils::config::FileAssociation],
    extension: Option<&str>,
) -> Result<Option<usize>, String> {
    extension
        .map(|ext| {
            groups
                .iter()
                .position(|group| group.ext.iter().any(|item| item.0 == ext))
                .ok_or_else(|| "Unsupported file type".to_owned())
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn associations_match_document_types_and_are_independent() {
        let groups = groups();
        for ext in crate::library::workspace::DOCUMENT_EXTENSIONS {
            let index = group_to_change(&groups, Some(ext)).unwrap().unwrap();
            assert!(groups[index].mime_type.is_some());
            assert!(
                groups[index]
                    .content_types
                    .as_ref()
                    .is_some_and(|types| types.len() == 1)
            );
        }
        let group = |ext| group_to_change(&groups, Some(ext));
        assert_eq!(group("md"), group("markdown"));
        assert_ne!(group("txt"), group("md"));
        assert!(group("public.data").is_err());
        assert_eq!(group_to_change(&groups, None), Ok(None));
    }
}
