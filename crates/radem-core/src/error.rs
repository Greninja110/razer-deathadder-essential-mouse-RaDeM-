use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("file is from a newer version of the app (version {found}, this build supports up to {supported})")]
    Newer { found: u32, supported: u32 },
    #[error("invalid: {}", .0.join("; "))]
    Invalid(Vec<String>),
}

/// Reads the `version` field and refuses files newer than `supported`.
pub(crate) fn check_version(value: &serde_json::Value, supported: u32) -> Result<(), CoreError> {
    let found = value.get("version").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    if found > supported {
        return Err(CoreError::Newer { found, supported });
    }
    Ok(())
}
