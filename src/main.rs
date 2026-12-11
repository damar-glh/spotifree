mod locate;
mod patches;
mod snap;
mod version;

use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, IsTerminal, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Mint-teal in place of Spotify's signature green — same vibe, different mark.
const BRAND_RGB: (u8, u8, u8) = (50, 224, 176);

fn colors_enabled() -> bool {
    std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal()
}

fn banner() -> String {
    if colors_enabled() {
        let (r, g, b) = BRAND_RGB;
        format!("\x1b[1m\x1b[38;2;{r};{g};{b}m♪ spotifree ♪\x1b[0m")
    } else {
        "spotifree".to_string()
    }
}

fn backup_path(spa: &Path) -> std::path::PathBuf {
    spa.with_extension("spa.bak")
}

fn backup(spa: &Path) -> std::io::Result<()> {
    let bak = backup_path(spa);
    if !bak.exists() {
        fs::copy(spa, &bak)?;
        println!("Backed up original to {}", bak.display());
    }
    Ok(())
}

fn restore(spa: &Path) -> std::io::Result<()> {
    let bak = backup_path(spa);
    if !bak.exists() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("no backup found at {}", bak.display()),
        ));
    }
    fs::copy(&bak, spa)?;
    println!("Restored original from {}", bak.display());
    Ok(())
}

/// Reads `src` (a zip archive, e.g. `xpui.spa`), patches every `.js`
/// entry, and writes the result to `dst` (which may be the same path as
/// `src`). Entries that aren't valid UTF-8 JS are passed through
/// unchanged.
///
/// `src` must always be a pristine, never-patched copy — patching an
/// already-patched file is not safe to repeat (e.g. `adsBillboard` would
/// match again on its own output) — so every call site reads from a
/// kept-untouched backup, never from the live file it last wrote.
fn patch_spa_file(
    src: &Path,
    dst: &Path,
    version: Option<&[u64]>,
) -> std::io::Result<HashMap<&'static str, usize>> {
    let data = fs::read(src)?;
    let mut zip = ZipArchive::new(Cursor::new(data))
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let mut out = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(&mut out);
    let mut totals: HashMap<&'static str, usize> = HashMap::new();

    for i in 0..zip.len() {
        let mut file = zip
            .by_index(i)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let name = file.name().to_string();
        let options = SimpleFileOptions::default().compression_method(file.compression());
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;

        if name.ends_with(".js") {
            if let Ok(text) = String::from_utf8(buf.clone()) {
                let (patched, report) = patches::patch_js(&text, version);
                for (patch_name, count) in report {
                    *totals.entry(patch_name).or_insert(0) += count;
                }
                writer
                    .start_file(name, options)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                writer.write_all(patched.as_bytes())?;
                continue;
            }
        }

        writer
            .start_file(name, options)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        writer.write_all(&buf)?;
    }
    writer
        .finish()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let tmp = dst.with_extension("spa.tmp");
    fs::write(&tmp, out.into_inner())?;
    fs::rename(&tmp, dst)?;

    if totals.is_empty() {
        println!("  no matching ad patterns found (already patched, or unsupported xpui.js version)");
    } else {
        for (name, count) in &totals {
            println!("  {name}: {count} occurrence(s) patched");
        }
    }
    Ok(totals)
}

fn print_help() {
    println!(
        "{} - ad remover for the Spotify desktop client (Linux/Mac)\n\n\
         Usage:\n\
         \u{20}\u{20}spotifree [--path <dir-or-xpui.spa>]   patch ads (default)\n\
         \u{20}\u{20}spotifree --restore [--path <...>]     restore the pre-patch backup\n\
         \u{20}\u{20}spotifree --help\n",
        banner()
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let mut custom_path: Option<String> = None;
    let mut do_restore = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-P" | "--path" => {
                i += 1;
                custom_path = args.get(i).cloned();
                if custom_path.is_none() {
                    eprintln!("--path requires a value");
                    return ExitCode::FAILURE;
                }
            }
            "-r" | "--restore" => do_restore = true,
            "-h" | "--help" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}");
                print_help();
                return ExitCode::FAILURE;
            }
        }
        i += 1;
    }

    println!("{}", banner());

    let detected_version = version::detect();
    match &detected_version {
        Some(v) => println!(
            "Detected Spotify client version: {}",
            v.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(".")
        ),
        None => println!(
            "Could not detect Spotify's version (is `spotify` on PATH?); applying all patches regardless of version."
        ),
    }

    if let Some(spa) = locate::locate_xpui_spa(custom_path.as_deref()) {
        println!("Spotify client file: {}", spa.display());

        if do_restore {
            return match restore(&spa) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("restore failed: {e}");
                    ExitCode::FAILURE
                }
            };
        }

        if let Err(e) = backup(&spa) {
            eprintln!("backup failed: {e}");
            return ExitCode::FAILURE;
        }
        if let Err(e) = patch_spa_file(&backup_path(&spa), &spa, detected_version.as_deref()) {
            eprintln!("patch failed: {e}");
            return ExitCode::FAILURE;
        }
        println!("Done — restart Spotify for changes to take effect.");
        return ExitCode::SUCCESS;
    }

    if let Some(root) = snap::detect_root() {
        println!("Spotify is installed as a snap (read-only); using `snap try` instead.");

        if do_restore {
            if !snap::try_is_active() {
                eprintln!("nothing to restore: no active `snap try` override for spotify");
                return ExitCode::FAILURE;
            }
            return match snap::snap_revert() {
                Ok(()) => {
                    println!("Reverted — Spotify is back to the stock snap.");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("restore failed: {e}");
                    ExitCode::FAILURE
                }
            };
        }

        let (pristine_spa, work_dir) = match snap::prepare(&root) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("failed to prepare a writable snap copy: {e}");
                return ExitCode::FAILURE;
            }
        };
        let work_spa = work_dir.join("usr/share/spotify/Apps/xpui.spa");
        if let Err(e) = patch_spa_file(&pristine_spa, &work_spa, detected_version.as_deref()) {
            eprintln!("patch failed: {e}");
            return ExitCode::FAILURE;
        }
        println!("Applying with `sudo snap try` (you may be prompted for your password)...");
        if let Err(e) = snap::snap_try(&work_dir) {
            eprintln!("snap try failed: {e}");
            return ExitCode::FAILURE;
        }
        println!("Done — restart Spotify for changes to take effect.");
        return ExitCode::SUCCESS;
    }

    eprintln!("Could not find Spotify's xpui.spa. Pass --path <spotify install dir or xpui.spa>.");
    ExitCode::FAILURE
}
