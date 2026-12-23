use serde::{Serialize, Serializer, ser::SerializeStruct};

pub type AppResult<T> = Result<T, AppError>;

/// Every command error reaches the UI as `{ code, message }`.
#[derive(Debug, Clone)]
pub enum AppError {
    /// A case the UI knows how to explain, e.g. `DRIVE_OFFLINE`.
    Known {
        code: &'static str,
        message: String,
    },
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Known { code, .. } => code,
            Self::Internal(_) => "INTERNAL",
        }
    }
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Known { message, .. } | Self::Internal(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for AppError {}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        Self::Internal(error.to_string())
    }
}

impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(error.to_string())
    }
}

impl From<sqlx::migrate::MigrateError> for AppError {
    fn from(error: sqlx::migrate::MigrateError) -> Self {
        Self::Internal(error.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("code", self.code())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serializes_to_code_and_message() {
        let known = AppError::Known {
            code: "DRIVE_OFFLINE",
            message: "Drive E: is gone".into(),
        };
        assert_eq!(
            serde_json::to_value(known).unwrap(),
            json!({ "code": "DRIVE_OFFLINE", "message": "Drive E: is gone" })
        );
        assert_eq!(
            serde_json::to_value(AppError::Internal("boom".into())).unwrap(),
            json!({ "code": "INTERNAL", "message": "boom" })
        );
    }
}
