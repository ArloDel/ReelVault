use std::path::Path;

use windows_registry::Key;

use crate::{
    error::{AppError, AppResult},
    library::text,
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
/// The product name: Tauri's uninstaller removes the entry that is called this.
const NAME: &str = "ReelVault";

/// Whether Windows opens the app when the user signs in. `user` is the root of their registry.
pub fn is_on(user: &Key) -> bool {
    let has_entry = user.open(RUN).is_ok_and(|run| run.get_string(NAME).is_ok());
    // Task Manager keeps its own switch: an odd first byte means off.
    let refused = user
        .open(APPROVED)
        .and_then(|approved| approved.get_value(NAME))
        .is_ok_and(|value| value.first().is_some_and(|byte| byte % 2 == 1));
    has_entry && !refused
}

pub fn set(user: &Key, exe: &Path, on: bool) -> AppResult<()> {
    let run = user.create(RUN).map_err(failed)?;
    if on {
        run.set_string(NAME, format!("\"{}\"", text(exe)?))
            .map_err(failed)?;
        // The user just decided anew. There is often nothing to remove.
        if let Ok(approved) = user.create(APPROVED) {
            let _ = approved.remove_value(NAME);
        }
    } else if run.get_type(NAME).is_ok() {
        run.remove_value(NAME).map_err(failed)?;
    }
    Ok(())
}

fn failed(error: impl std::fmt::Display) -> AppError {
    AppError::Internal(error.to_string())
}

pub mod commands {
    use windows_registry::CURRENT_USER;

    use crate::error::AppResult;

    #[tauri::command]
    pub fn get_open_at_login() -> bool {
        super::is_on(CURRENT_USER)
    }

    #[tauri::command]
    pub fn set_open_at_login(on: bool) -> AppResult<()> {
        super::set(CURRENT_USER, &std::env::current_exe()?, on)
    }
}

#[cfg(test)]
mod tests {
    use windows_registry::{CURRENT_USER, Type};

    use super::*;

    /// A corner of the registry that Windows does not look at.
    struct Corner(String);

    impl Drop for Corner {
        fn drop(&mut self) {
            CURRENT_USER.remove_tree(&self.0).unwrap();
        }
    }

    #[test]
    fn turns_on_and_off() {
        let corner = Corner(format!("Software\\ReelVault test {}", uuid::Uuid::new_v4()));
        let user = CURRENT_USER.create(&corner.0).unwrap();
        let exe = Path::new("C:\\Program Files\\ReelVault\\reelvault.exe");
        assert!(!is_on(&user));
        set(&user, exe, false).unwrap();

        set(&user, exe, true).unwrap();
        assert!(is_on(&user));
        let run = user.open(RUN).unwrap();
        // The quotes keep Windows from starting C:\Program.exe.
        assert_eq!(
            run.get_string(NAME).unwrap(),
            "\"C:\\Program Files\\ReelVault\\reelvault.exe\""
        );

        // Task Manager turns an app off here and leaves the entry above alone.
        let approved = user.create(APPROVED).unwrap();
        approved
            .set_bytes(NAME, Type::Bytes, &[3, 0, 0, 0])
            .unwrap();
        assert!(!is_on(&user));
        set(&user, exe, true).unwrap();
        assert!(is_on(&user));

        set(&user, exe, false).unwrap();
        assert!(!is_on(&user));
    }
}
