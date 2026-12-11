use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const SNAP_NAME: &str = "spotify";

fn data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".local/share/spotifree/snap")
}

/// Resolves `/snap/spotify/current` to the real, numbered revision
/// directory snapd has mounted read-only, if Spotify is installed as a
/// snap.
pub fn detect_root() -> Option<PathBuf> {
    let current = PathBuf::from(format!("/snap/{SNAP_NAME}/current"));
    let real = fs::canonicalize(&current).ok()?;
    if real.join("meta/snap.yaml").is_file() && real.join("usr/share/spotify/Apps/xpui.spa").is_file() {
        Some(real)
    } else {
        None
    }
}

fn revision_of(root: &Path) -> String {
    root.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string()
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if file_type.is_symlink() {
            let target = fs::read_link(entry.path())?;
            #[cfg(unix)]
            std::os::unix::fs::symlink(target, &dst_path)?;
        } else if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            fs::copy(entry.path(), &dst_path)?;
        }
    }
    Ok(())
}

/// Ensures a writable pristine copy and a writable work copy of the
/// currently-mounted (read-only) snap revision exist on disk, copying the
/// mounted tree the first time this revision is seen. The pristine copy
/// is the patch source of truth (like `.bak` in the non-snap flow); the
/// work copy is what gets handed to `snap try`.
///
/// Returns `(pristine_xpui_spa, work_dir)`.
pub fn prepare(root: &Path) -> io::Result<(PathBuf, PathBuf)> {
    let rev = revision_of(root);
    let base = data_dir().join(&rev);
    let pristine = base.join("pristine");
    let work = base.join("work");

    if !pristine.join("meta/snap.yaml").is_file() {
        println!("Copying snap revision {rev} to a writable location (one-time, a few hundred MB)...");
        let _ = fs::remove_dir_all(&pristine);
        copy_dir_recursive(root, &pristine)?;
    }
    if !work.join("meta/snap.yaml").is_file() {
        copy_dir_recursive(&pristine, &work)?;
    }

    Ok((
        pristine.join("usr/share/spotify/Apps/xpui.spa"),
        work,
    ))
}

/// Points snapd at `work_dir` as the live Spotify snap. Requires root —
/// `sudo` will prompt interactively, which only works when spotifree is
/// run directly in a terminal (not piped through another tool).
pub fn snap_try(work_dir: &Path) -> io::Result<()> {
    let status = Command::new("sudo")
        .arg("snap")
        .arg("try")
        .arg(work_dir)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("`sudo snap try` failed"))
    }
}

/// Reverts the snap `try` override, putting the stock Spotify snap back.
pub fn snap_revert() -> io::Result<()> {
    let status = Command::new("sudo")
        .arg("snap")
        .arg("revert")
        .arg(SNAP_NAME)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("`sudo snap revert` failed"))
    }
}

/// True if `snap list --all spotify` shows a `try` revision, i.e. there's
/// something for `--restore` to revert.
pub fn try_is_active() -> bool {
    let output = Command::new("snap")
        .arg("list")
        .arg("--all")
        .arg(SNAP_NAME)
        .output();
    match output {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .lines()
            .any(|l| l.split_whitespace().last() == Some("try")),
        Err(_) => false,
    }
}
