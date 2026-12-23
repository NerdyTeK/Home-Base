//! "Back up": a project's folder and notes as zip files, made with Windows' own tar.

use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_BYTES: u64 = 4 << 30;
const MAX_FILES: usize = 200_000;
/// Made again by a build, so they only make the zip big.
const LEAVE_OUT: [&str; 2] = ["target", "node_modules"];

fn weigh(dir: &Path) -> Result<(), String> {
    let (mut bytes, mut files, mut todo) = (0u64, 0usize, vec![dir.to_path_buf()]);
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d)
            .map_err(|e| format!("Can't read {}: {e}", d.display()))?
            .flatten()
        {
            let Ok(m) = e.metadata() else { continue };
            if m.is_symlink() {
                continue;
            }
            if m.is_dir() {
                if !LEAVE_OUT.iter().any(|x| e.file_name() == *x) {
                    todo.push(e.path());
                }
            } else {
                bytes += m.len();
                files += 1;
            }
            if bytes > MAX_BYTES || files > MAX_FILES {
                return Err(format!(
                    "{} is too big for the backup button (over 4 GB). Copy that folder by hand.",
                    dir.display()
                ));
            }
        }
    }
    Ok(())
}

fn zip(dir: &Path, out: &Path) -> Result<(), String> {
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else {
        return Err(format!(
            "{} is a whole drive, not a project folder.",
            dir.display()
        ));
    };
    let tar = std::env::var_os("SystemRoot")
        .map(|r| Path::new(&r).join("System32").join("tar.exe"))
        .filter(|p| p.exists())
        .ok_or("This Windows has no tar.exe, so Home Base can't make a zip here.")?;
    let mut c = Command::new(tar);
    c.args(["-a", "-c", "-f"]).arg(out);
    for x in LEAVE_OUT {
        c.arg("--exclude").arg(x);
    }
    c.arg("-C").arg(parent).arg("--").arg(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    let r = c.output().map_err(|e| format!("Can't make the zip: {e}"))?;
    if r.status.success() && out.metadata().is_ok_and(|m| m.len() > 0) {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&r.stderr).trim().to_owned();
    Err(format!("The zip isn't complete: {why}"))
}

/// Zip the project's folder and its notes into a new folder. Returns that folder.
pub fn project(
    base: &Path,
    name: &str,
    folder: Option<&Path>,
    notes: Option<&Path>,
) -> Result<PathBuf, String> {
    let parts: Vec<(&str, &Path)> = [("files.zip", folder), ("notes.zip", notes)]
        .into_iter()
        .filter_map(|(n, d)| Some((n, d.filter(|d| d.is_dir())?)))
        .collect();
    if parts.is_empty() {
        return Err(format!("{name} has no folder and no notes to back up yet."));
    }
    for (_, d) in &parts {
        weigh(d)?;
    }
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let when = chrono::Local::now().format("%Y-%m-%d %H%M%S");
    let out = base
        .join("backups")
        .join("projects")
        .join(format!("{} {when}", safe.trim()));
    // A backup inside the folder being zipped would swallow itself.
    if parts.iter().any(|(_, d)| out.starts_with(d)) {
        return Err("That folder holds Home Base itself. Copy it by hand.".into());
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("Can't make {}: {e}", out.display()))?;
    for (file, d) in parts {
        zip(d, &out.join(file))?;
    }
    Ok(out)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_backup_has_the_files_and_leaves_them_alone() {
        let d = std::env::temp_dir().join(format!("home-base-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (work, notes) = (d.join("My game"), d.join("n/My game"));
        std::fs::create_dir_all(work.join("target")).unwrap();
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::write(work.join("a.txt"), "hello").unwrap();
        std::fs::write(work.join("target/big.bin"), "x").unwrap();
        std::fs::write(notes.join("HANDOFF.md"), "note").unwrap();
        let out = project(&d.join("base"), "My: game", Some(&work), Some(&notes)).unwrap();
        let zip = std::fs::read(out.join("files.zip")).unwrap();
        assert!(zip.starts_with(b"PK"));
        let has = |s: &[u8]| zip.windows(s.len()).any(|w| w == s);
        assert!(has(b"My game/a.txt") && !has(b"big.bin"));
        assert!(out.join("notes.zip").is_file() && work.join("a.txt").is_file());
        assert!(project(&d.join("base"), "Empty", None, None).is_err());
        assert!(project(&work, "Loop", Some(&work), None).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
