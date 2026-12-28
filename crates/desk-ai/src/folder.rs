//! Folders for this user only.

use std::path::Path;

/// Makes a folder that only this user can enter. Fails if it belongs to somebody else.
pub(crate) fn own(folder: &Path) -> bool {
    if std::fs::create_dir_all(folder).is_err() || folder.is_symlink() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).is_ok()
    }
    #[cfg(not(unix))]
    true
}
