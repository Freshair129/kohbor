//! Minimal local copy of the atomic replace used by the desktop host
//! (apps/desktop/src-tauri/src/atomic.rs, same behavior): write a sibling
//! temporary file, fsync, rename over the target; on failure remove the
//! temporary file and leave the previous target intact.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(crate) fn tmp_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

pub(crate) fn write(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = tmp_path(target);
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, target)
    })();
    if result.is_err() {
        // Cleanup is best effort so the original I/O error remains the reported failure.
        let _ = fs::remove_file(&tmp);
    }
    result
}
