use std::env;
use std::path::{Path, PathBuf};

fn candidate_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let home = env::var("HOME").ok();

    #[cfg(target_os = "macos")]
    {
        roots.push(PathBuf::from("/Applications/Spotify.app/Contents/Resources"));
        if let Some(h) = &home {
            roots.push(PathBuf::from(h).join("Applications/Spotify.app/Contents/Resources"));
        }
    }

    #[cfg(target_os = "linux")]
    {
        roots.push(PathBuf::from("/opt/spotify"));
        roots.push(PathBuf::from("/usr/share/spotify"));
        roots.push(PathBuf::from("/usr/lib64/spotify-client"));
        roots.push(PathBuf::from(
            "/var/lib/flatpak/app/com.spotify.Client/current/active/files/share/spotify",
        ));
        if let Some(h) = &home {
            roots.push(
                PathBuf::from(h)
                    .join(".local/share/flatpak/app/com.spotify.Client/current/active/files/share/spotify"),
            );
            roots.push(PathBuf::from(h).join("snap/spotify/current/usr/share/spotify"));
        }
    }

    roots
}

fn xpui_spa_in(root: &Path) -> Option<PathBuf> {
    let direct = root.join("Apps").join("xpui.spa");
    if direct.is_file() {
        Some(direct)
    } else {
        None
    }
}

/// Finds Spotify's `xpui.spa`. `custom` may point at the Spotify install
/// root, or directly at an `xpui.spa` file.
pub fn locate_xpui_spa(custom: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = custom {
        let path = PathBuf::from(p);
        if path.is_file() && path.file_name().map(|n| n == "xpui.spa").unwrap_or(false) {
            return Some(path);
        }
        return xpui_spa_in(&path);
    }

    candidate_roots().into_iter().find_map(|r| xpui_spa_in(&r))
}
