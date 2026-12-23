//! Opening folders, files and apps. Home Base only asks Windows to open things, the
//! same as a double-click. It never runs anything hidden and never keeps anything
//! running after it closes.

use std::path::Path;

/// Open a folder in File Explorer, or a file or app as if it was double-clicked.
/// Programs start in their own folder.
pub fn open(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!(
            "Can't find {}. Check the path in projects.toml.",
            path.display()
        ));
    }
    imp::shell_open(path)
}

/// Open a text file in Notepad (used for projects.toml and notes with no app set).
pub fn open_in_notepad(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Can't find {}.", path.display()));
    }
    imp::notepad(path)
}

/// Are small movements on in Windows (Settings, Accessibility, Visual effects)?
pub fn animations_on() -> bool {
    imp::animations_on()
}

/// Does this place (in points, at the scale it was saved with) still land on a monitor?
pub fn on_a_monitor(p: &crate::state::WindowPlace) -> bool {
    p.is_sane() && imp::on_a_monitor(p)
}

#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// "No program is set to open this kind of file."
    const SE_ERR_NOASSOC: isize = 31;
    const SE_ERR_ASSOCINCOMPLETE: isize = 27;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn shell(
        file: &std::ffi::OsStr,
        params: Option<&std::ffi::OsStr>,
        dir: Option<&Path>,
    ) -> isize {
        let file_w = wide(file);
        let params_w = params.map(wide);
        let dir_w = dir.map(|d| wide(d.as_os_str()));
        // SAFETY: every pointer is a NUL-terminated UTF-16 buffer that lives until the
        // call returns; a null window handle is allowed.
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                // No verb: do exactly what a double-click does.
                std::ptr::null(),
                file_w.as_ptr(),
                params_w.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                dir_w.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
                SW_SHOWNORMAL,
            )
        };
        r as isize
    }

    pub fn shell_open(path: &Path) -> Result<(), String> {
        let dir = if path.is_dir() { None } else { path.parent() };
        let r = shell(path.as_os_str(), None, dir);
        if r > 32 {
            return Ok(());
        }
        if (r == SE_ERR_NOASSOC || r == SE_ERR_ASSOCINCOMPLETE) && path.is_file() {
            return notepad(path);
        }
        Err(format!(
            "Windows could not open {} (code {r}).",
            path.display()
        ))
    }

    pub fn animations_on() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut on: i32 = 1;
        // SAFETY: this call writes one BOOL to the pointer it is given.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                std::ptr::from_mut(&mut on).cast(),
                0,
            )
        };
        ok == 0 || on != 0
    }

    pub fn on_a_monitor(p: &crate::state::WindowPlace) -> bool {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
        // Two spots on the title bar: both must be reachable with the mouse.
        [0.2, 0.8].iter().all(|part| {
            let at = POINT {
                x: ((p.x + p.w * part) * p.scale) as i32,
                y: ((p.y + 12.0) * p.scale) as i32,
            };
            // SAFETY: plain call with values only.
            !unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONULL) }.is_null()
        })
    }

    pub fn notepad(path: &Path) -> Result<(), String> {
        let mut quoted = std::ffi::OsString::from("\"");
        quoted.push(path.as_os_str());
        quoted.push("\"");
        // The full path, so only Windows' own Notepad can start.
        let exe = std::env::var_os("SystemRoot").map_or_else(
            || std::ffi::OsString::from("notepad.exe"),
            |r| Path::new(&r).join("System32").join("notepad.exe").into(),
        );
        let r = shell(&exe, Some(&quoted), None);
        if r > 32 {
            Ok(())
        } else {
            Err(format!(
                "Notepad could not open {} (code {r}).",
                path.display()
            ))
        }
    }
}

#[cfg(not(windows))]
mod imp {
    //! Linux and Mac, for testing only.
    use std::path::Path;

    pub fn shell_open(path: &Path) -> Result<(), String> {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(opener)
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open {}: {e}", path.display()))
    }

    pub fn animations_on() -> bool {
        true
    }

    pub fn on_a_monitor(_: &crate::state::WindowPlace) -> bool {
        true
    }

    pub fn notepad(path: &Path) -> Result<(), String> {
        shell_open(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_path_is_a_plain_error() {
        let e = open(Path::new("/no/such/place/hb")).unwrap_err();
        assert!(e.contains("Can't find"));
        assert!(open_in_notepad(Path::new("/no/such/hb.toml")).is_err());
    }
}
