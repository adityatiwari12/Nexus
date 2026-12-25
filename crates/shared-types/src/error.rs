use std::io;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Stable, machine-readable failure categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ErrorCode {
    InvalidPath,
    NotFound,
    NotADirectory,
    AccessDenied,
    StaleEntry,
    Offline,
    /// Opening the file would download it from a cloud provider.
    HydrationRequired,
    Unsupported,
    /// Another item already has this name.
    Conflict,
    /// Another program has the item open.
    InUse,
    DiskFull,
    /// Windows would delete the item for good instead of recycling it.
    RecycleUnavailable,
    Cancelled,
    IoError,
}

/// A failure that is safe to show to the user. Messages never contain paths.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, Serialize, Deserialize, TS)]
#[error("{message}")]
#[ts(export)]
pub struct NexusError {
    pub code: ErrorCode,
    pub message: String,
}

impl NexusError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Maps an operating system error to a category and a readable message.
    pub fn from_io(error: &io::Error) -> Self {
        // Windows codes come first: `ErrorKind` folds several of them together.
        let code = match error.raw_os_error() {
            Some(2 | 3) => ErrorCode::NotFound,
            Some(5) => ErrorCode::AccessDenied,
            // Not ready, unreachable network path or name, device removed.
            Some(21 | 53 | 55 | 59 | 64 | 67 | 1167 | 1231) => ErrorCode::Offline,
            Some(32 | 33) => ErrorCode::InUse,
            Some(39 | 112 | 1295) => ErrorCode::DiskFull,
            Some(80 | 183) => ErrorCode::Conflict,
            Some(123 | 161) => ErrorCode::InvalidPath,
            Some(267) => ErrorCode::NotADirectory,
            _ => match error.kind() {
                io::ErrorKind::NotFound => ErrorCode::NotFound,
                io::ErrorKind::PermissionDenied => ErrorCode::AccessDenied,
                io::ErrorKind::NotADirectory => ErrorCode::NotADirectory,
                _ => ErrorCode::IoError,
            },
        };
        let message = match code {
            ErrorCode::NotFound => "It may have been moved, renamed or deleted.",
            ErrorCode::AccessDenied => "Your Windows account does not have permission.",
            ErrorCode::Offline => "Reconnect the drive or network location, then try again.",
            ErrorCode::InvalidPath => "Windows does not accept this path.",
            ErrorCode::InUse => "Close the program that has it open, then try again.",
            ErrorCode::DiskFull => "There is not enough free space.",
            ErrorCode::Conflict => "An item with this name already exists.",
            ErrorCode::NotADirectory => "This path does not lead to a folder.",
            _ => {
                return Self::new(
                    code,
                    match error.raw_os_error() {
                        Some(raw) => format!("Windows reported error {raw}."),
                        None => "Windows reported an unknown error.".to_owned(),
                    },
                );
            }
        };
        Self::new(code, message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(raw: i32) -> ErrorCode {
        NexusError::from_io(&io::Error::from_raw_os_error(raw)).code
    }

    #[test]
    fn maps_windows_errors_to_recoverable_categories() {
        assert_eq!(code(2), ErrorCode::NotFound); // ERROR_FILE_NOT_FOUND
        assert_eq!(code(3), ErrorCode::NotFound); // ERROR_PATH_NOT_FOUND
        assert_eq!(code(5), ErrorCode::AccessDenied); // ERROR_ACCESS_DENIED
        assert_eq!(code(21), ErrorCode::Offline); // ERROR_NOT_READY
        assert_eq!(code(53), ErrorCode::Offline); // ERROR_BAD_NETPATH
        assert_eq!(code(67), ErrorCode::Offline); // ERROR_BAD_NET_NAME
        assert_eq!(code(32), ErrorCode::InUse); // ERROR_SHARING_VIOLATION
        assert_eq!(code(112), ErrorCode::DiskFull); // ERROR_DISK_FULL
        assert_eq!(code(123), ErrorCode::InvalidPath); // ERROR_INVALID_NAME
        assert_eq!(code(183), ErrorCode::Conflict); // ERROR_ALREADY_EXISTS
        assert_eq!(code(267), ErrorCode::NotADirectory); // ERROR_DIRECTORY
    }

    #[test]
    fn unknown_errors_keep_the_os_code_for_diagnosis() {
        let error = NexusError::from_io(&io::Error::from_raw_os_error(1392));
        assert_eq!(error.code, ErrorCode::IoError);
        assert!(error.message.contains("1392"), "{}", error.message);
    }

    #[test]
    fn codes_serialize_as_the_documented_constants() {
        assert_eq!(
            serde_json::to_string(&ErrorCode::AccessDenied).unwrap(),
            "\"ACCESS_DENIED\""
        );
    }
}
