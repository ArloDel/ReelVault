use std::path::{Component, Path, PathBuf, Prefix};

use windows::{
    Win32::{
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW},
        System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode},
    },
    core::HSTRING,
};

use crate::error::{AppError, AppResult};

/// `GetDriveTypeW` result for a mapped network drive.
const DRIVE_REMOTE: u32 = 4;

/// Finds drives by volume serial, which stays the same when Windows gives the drive another letter.
pub trait Volumes: Sync {
    /// Volume id of the drive that holds `path`.
    fn id_of(&self, path: &Path) -> AppResult<String>;
    /// Current root of a volume, e.g. `E:\`. `None` while the drive is away.
    fn root_of(&self, volume_id: &str) -> Option<PathBuf>;
}

/// Current absolute path of something stored as volume id + path relative to the drive root.
pub fn resolve(volumes: &dyn Volumes, volume_id: &str, rel_path: &str) -> Option<PathBuf> {
    Some(volumes.root_of(volume_id)?.join(rel_path))
}

/// Checks a folder picked by the user and returns its real path on a local drive.
pub fn local_dir(path: &Path) -> AppResult<PathBuf> {
    local_path(path, Path::is_dir, "FOLDER_NOT_FOUND", "Folder")
}

/// Checks a file picked by the user and returns its real path on a local drive.
pub fn local_file(path: &Path) -> AppResult<PathBuf> {
    local_path(path, Path::is_file, "FILE_NOT_FOUND", "File")
}

fn local_path(
    path: &Path,
    wanted: fn(&Path) -> bool,
    code: &'static str,
    kind: &str,
) -> AppResult<PathBuf> {
    // Before touching the disk: an unreachable server would block for a long time.
    reject_network(path)?;
    // Real casing, and the real drive behind `subst`, junctions, and mapped network drives.
    let real = path
        .canonicalize()
        .ok()
        .filter(|real| wanted(real))
        .ok_or_else(|| AppError::Known {
            code,
            message: format!("{kind} not found: {}", path.display()),
        })?;
    reject_network(&real)?;
    Ok(match real.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            // \\?\E:\Movies -> E:\Movies
            Prefix::VerbatimDisk(letter) => {
                let rest: PathBuf = real.components().skip(2).collect();
                drive_root(letter).join(rest)
            }
            _ => real,
        },
        _ => real,
    })
}

fn reject_network(path: &Path) -> AppResult<()> {
    match path.components().next() {
        Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)) =>
        {
            Err(AppError::Known {
                code: "NETWORK_FOLDER_UNSUPPORTED",
                message: format!("Network folders are not supported: {}", path.display()),
            })
        }
        _ => Ok(()),
    }
}

fn drive_root(letter: u8) -> PathBuf {
    PathBuf::from(format!("{}:\\", letter as char))
}

/// Volume serial as 8 hex digits.
fn serial(root: &Path) -> windows::core::Result<String> {
    let mut serial = 0;
    unsafe {
        // Keep Windows from showing "insert a disk" for an empty card reader.
        let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, None);
        GetVolumeInformationW(
            &HSTRING::from(root),
            None,
            Some(&mut serial),
            None,
            None,
            None,
        )?;
    }
    Ok(format!("{serial:08X}"))
}

pub struct WindowsVolumes;

impl Volumes for WindowsVolumes {
    fn id_of(&self, path: &Path) -> AppResult<String> {
        let root: PathBuf = path.components().take(2).collect();
        serial(&root).map_err(|error| AppError::Internal(format!("{}: {error}", root.display())))
    }

    // ponytail: first match wins, so a cloned disk with the same serial can shadow the original.
    // Add the volume size to the id if that ever happens.
    fn root_of(&self, volume_id: &str) -> Option<PathBuf> {
        let drives = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| drives & (1 << i) != 0)
            .map(|i| drive_root(b'A' + i))
            // A disconnected network drive would block for a long time.
            .filter(|root| unsafe { GetDriveTypeW(&HSTRING::from(root.as_path())) } != DRIVE_REMOTE)
            .find(|root| serial(root).is_ok_and(|id| id == volume_id))
    }
}

/// Drives as (volume id, root) pairs, e.g. `("AAAA0001", "E:\\")`.
#[cfg(test)]
pub struct FakeVolumes(pub Vec<(&'static str, &'static str)>);

#[cfg(test)]
impl Volumes for FakeVolumes {
    fn id_of(&self, path: &Path) -> AppResult<String> {
        let drive = self.0.iter().find(|(_, root)| path.starts_with(root));
        Ok(drive.expect("path is on a fake drive").0.into())
    }

    fn root_of(&self, volume_id: &str) -> Option<PathBuf> {
        let drive = self.0.iter().find(|(id, _)| *id == volume_id)?;
        Some(drive.1.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_after_drive_letter_changes() {
        let id = FakeVolumes(vec![("AAAA0001", "E:\\")])
            .id_of(Path::new("E:\\Movies"))
            .unwrap();
        let later = FakeVolumes(vec![("BBBB0002", "E:\\"), ("AAAA0001", "F:\\")]);
        assert_eq!(
            resolve(&later, &id, "Movies"),
            Some(PathBuf::from("F:\\Movies"))
        );
    }

    #[test]
    fn resolve_returns_none_when_drive_absent() {
        let volumes = FakeVolumes(vec![("BBBB0002", "E:\\")]);
        assert_eq!(resolve(&volumes, "AAAA0001", "Movies"), None);
    }

    #[test]
    fn real_drive_is_found_again_by_its_id() {
        let dir = local_dir(tempfile::tempdir().unwrap().path()).unwrap();
        let id = WindowsVolumes.id_of(&dir).unwrap();
        assert_eq!(id.len(), 8);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        let root = WindowsVolumes.root_of(&id).unwrap();
        assert!(dir.starts_with(&root), "{dir:?} is not under {root:?}");
        assert_eq!(WindowsVolumes.root_of("not-a-drive"), None);
    }

    #[test]
    fn network_path_is_rejected() {
        for path in ["\\\\server\\film", "\\\\?\\UNC\\server\\film"] {
            let error = local_dir(Path::new(path)).unwrap_err();
            assert_eq!(error.code(), "NETWORK_FOLDER_UNSUPPORTED");
        }
    }

    #[test]
    fn missing_folder_and_plain_file_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Dune.mkv");
        std::fs::write(&file, "").unwrap();
        for path in [dir.path().join("gone"), file] {
            assert_eq!(local_dir(&path).unwrap_err().code(), "FOLDER_NOT_FOUND");
        }
    }

    #[test]
    fn file_is_checked_like_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Dune.mkv");
        std::fs::write(&file, "").unwrap();
        assert!(
            local_file(&dir.path().join("DUNE.MKV"))
                .unwrap()
                .ends_with("Dune.mkv")
        );
        for path in [dir.path().to_owned(), dir.path().join("gone.mkv")] {
            assert_eq!(local_file(&path).unwrap_err().code(), "FILE_NOT_FOUND");
        }
        let error = local_file(Path::new("\\\\server\\film\\Dune.mkv")).unwrap_err();
        assert_eq!(error.code(), "NETWORK_FOLDER_UNSUPPORTED");
    }

    #[test]
    fn real_path_is_returned_in_plain_form() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Movies")).unwrap();
        let path = local_dir(&dir.path().join("MOVIES")).unwrap();
        assert!(path.ends_with("Movies"), "{path:?}");
        assert!(!path.to_str().unwrap().starts_with("\\\\"), "{path:?}");
    }
}
