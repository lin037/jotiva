use super::AiError;
pub(super) fn excerpt(text: &str) -> Result<String, AiError> {
    let excerpt = text.trim().chars().take(6000).collect::<String>();
    if excerpt
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(20)
        .count()
        < 20
    {
        return Err(AiError::ShortNote);
    }
    Ok(excerpt)
}
