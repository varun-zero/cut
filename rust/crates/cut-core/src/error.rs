use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, Error, PartialEq, Eq)]
#[error("{code}: {message} (hint: {fix_hint})")]
pub struct StructuredError {
    pub code: String,
    pub message: String,
    pub fix_hint: String,
}

impl StructuredError {
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        fix_hint: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            fix_hint: fix_hint.into(),
        }
    }
}
