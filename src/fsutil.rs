//! Safe saving: write a temp file, flush it to disk, then swap it in. On Windows the
//! swap can fail for a moment while another program (antivirus, OneDrive) has the
//! file open, so it is tried a few times.

use std::io::Write;
use std::path::Path;

pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let mut tmp_name = path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    let mut last = None;
    for attempt in 0..5 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(60 * (attempt + 1)));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(last.unwrap_or_else(|| std::io::Error::other("could not save")))
}

/// Can the app save files in this folder?
pub fn folder_is_writable(dir: &Path) -> bool {
    let probe = dir.join(".homebase-write-test.tmp");
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_replaces() {
        let d = std::env::temp_dir().join(format!("hb-fsutil-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.json");
        write_atomic(&p, "one").unwrap();
        write_atomic(&p, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        assert!(!d.join("a.json.tmp").exists());
        assert!(folder_is_writable(&d));
        assert!(!folder_is_writable(Path::new("/proc/hb-nope")));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
