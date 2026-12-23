//! Home Base: one window for every project. Where each project's folder is, what's
//! done, what's next, and a button to open it.
//!
//! Start it with a double-click. Command line (for Claude Code and other helpers):
//!   "Home Base.exe" --check        print every project and whether its paths exist
//!   "Home Base.exe" --dir <folder> keep projects.toml and the app's files in <folder>
//!   "Home Base.exe" --help

#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod launch;
mod theme;

// Shared with the `homebase` command (src/lib.rs); app.rs reaches them as crate::...
use home_base::{activity, config, feeds, fsutil, model, state};

use std::path::PathBuf;

const ICON_RGBA: &[u8] = include_bytes!("../assets/icon64.rgba");

struct Args {
    dir: Option<PathBuf>,
    check: bool,
    help: bool,
    /// Open without taking the keyboard (for testing a copy while the user works).
    no_focus: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        dir: None,
        check: false,
        help: false,
        no_focus: false,
    };
    let mut it = std::env::args_os().skip(1);
    while let Some(arg) = it.next() {
        match arg.to_string_lossy().as_ref() {
            "--check" => a.check = true,
            "--no-focus" => a.no_focus = true,
            "--help" | "-h" | "/?" => a.help = true,
            "--dir" => {
                a.dir = Some(PathBuf::from(
                    it.next().ok_or("--dir needs a folder after it")?,
                ))
            }
            // Anything else (a file dropped on the app, "Open with") is ignored, so the
            // window still opens.
            _ => {}
        }
    }
    Ok(a)
}

/// The folder that holds projects.toml: next to the app unless --dir says otherwise.
fn base_dir(args: &Args) -> PathBuf {
    if let Some(d) = &args.dir {
        return d.clone();
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// On Windows a window app has no console; borrow the one it was started from so
/// --check and --help can print.
fn attach_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: plain Win32 call with a constant; failure just means no console.
        unsafe {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

/// Only one Home Base window at a time, so two copies never overwrite each other's
/// notes. A second start brings the first window to the front and quits.
#[cfg(windows)]
fn already_running(test_copy: bool) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let name = wide("Local\\HomeBaseShare-one-window");
    // A copy started with --dir keeps its own files, so it may run next to the real one.
    if test_copy {
        return false;
    }
    // SAFETY: plain Win32 calls with NUL-terminated UTF-16 strings. The mutex handle is
    // kept open on purpose for as long as the app runs.
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if h.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let title = wide("Home Base");
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        }
    }
    true
}

#[cfg(not(windows))]
fn already_running(_: bool) -> bool {
    false
}

/// Write what went wrong to homebase-crash.txt, so a crash is never a silent vanish.
fn install_crash_note(base: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let text = format!(
            "Home Base stopped because of a bug.\nWhen: {}\nWhat: {info}\nYour notes are saved every few seconds, so at most the last few words are lost.\nSend this file to Claude so it can be fixed.\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
        let _ = std::fs::write(base.join("homebase-crash.txt"), text);
    }));
}

const HELP: &str = "Home Base: one window for every project.

Double-click to open the window. Options for Claude Code and other helpers:
  --check         Print every project, whether its folder, status note and app were
                  found, and its next step. Also saved as homebase-check.txt.
  --dir <folder>  Use projects.toml and the app's own files from <folder>.
  --no-focus      Open without taking the keyboard.
  --help          Show this.

Files next to the app:
  projects.toml            the project list (edit with Notepad)
  inbox\\                   news from other tools (.json or .txt)
  homebase-snapshot.json   every project's status, for other tools to read
  00 WHERE EVERYTHING STANDS.md   the same as a note
  homebase-state.json      today's focus and your notes
";

fn check_report(base: &std::path::Path) -> String {
    let w = model::load_world(base, None, true);
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    line(format!(
        "Home Base check: {}",
        model::projects_file(base).display()
    ));
    if w.first_run {
        line("projects.toml was missing, so the starting list was written.".into());
    }
    if let Some(e) = &w.list_error {
        line(format!("PROBLEM: {e}"));
    }
    let yn = |b: bool| if b { "found" } else { "NOT FOUND" };
    let mut missing = 0;
    for i in model::ordered(&w) {
        let p = &w.projects[i];
        line(String::new());
        line(format!("[{}] {}", p.cfg.state.label(), p.cfg.name));
        let mut place = |label: &str, pl: &model::Place| match &pl.path {
            Some(path) => {
                if !pl.found {
                    missing += 1;
                }
                line(format!(
                    "  {label:<12} {} ({})",
                    path.display(),
                    yn(pl.found)
                ))
            }
            None => line(format!("  {label:<12} not set")),
        };
        place("folder", &p.folder);
        place("notes folder", &p.notes_folder);
        place("app", &p.app);
        for (n, pl) in &p.links {
            place(n, pl);
        }
        match &p.handoff_path {
            Some(h) => {
                if !p.handoff_found {
                    missing += 1;
                }
                line(format!(
                    "  {:<12} {} ({})",
                    "hand-off",
                    h.display(),
                    yn(p.handoff_found)
                ));
                if p.handoff_stale {
                    line("  WARNING      files changed after the hand-off note was written".into());
                }
            }
            None => line(format!("  {:<12} none found", "hand-off")),
        }
        match &p.status_path {
            Some(s) => {
                if !p.status_found {
                    missing += 1;
                }
                line(format!(
                    "  {:<12} {} ({})",
                    "status note",
                    s.display(),
                    yn(p.status_found)
                ))
            }
            None => line(format!("  {:<12} none found", "status note")),
        }
        line(format!(
            "  {:<12} {}",
            "next",
            p.first_next().unwrap_or("(none written)")
        ));
    }
    line(String::new());
    line(format!("News files read: {}", w.news.len()));
    for prob in &w.problems {
        line(format!("PROBLEM: {prob}"));
    }
    line(format!("Paths not found: {missing}"));
    out
}

fn main() -> eframe::Result {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            attach_console();
            use std::io::Write;
            let _ = writeln!(std::io::stderr().lock(), "{e}");
            std::process::exit(2);
        }
    };
    if args.help {
        attach_console();
        use std::io::Write;
        let _ = writeln!(std::io::stdout().lock(), "{HELP}");
        return Ok(());
    }
    let base = base_dir(&args);
    if args.check {
        attach_console();
        let report = check_report(&base);
        let _ = std::fs::write(base.join("homebase-check.txt"), &report);
        use std::io::Write;
        let _ = writeln!(std::io::stdout().lock(), "{report}");
        return Ok(());
    }
    if already_running(args.dir.is_some()) {
        return Ok(());
    }
    install_crash_note(base.clone());

    let icon = egui::IconData {
        rgba: ICON_RGBA.to_vec(),
        width: 64,
        height: 64,
    };
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Home Base")
        .with_app_id("home-base")
        .with_inner_size([1180.0, 780.0])
        .with_min_inner_size([820.0, 560.0])
        .with_icon(std::sync::Arc::new(icon));
    // Open where it was closed, unless that monitor is gone. (Read only: the window itself
    // loads this file again and handles a damaged one.)
    let place = std::fs::read_to_string(state::state_path(&base))
        .ok()
        .and_then(|t| serde_json::from_str::<state::UiState>(&t).ok())
        .and_then(|s| s.window)
        .filter(launch::on_a_monitor);
    if let Some(p) = &place {
        viewport = viewport
            .with_position([p.x, p.y])
            .with_inner_size([p.w, p.h])
            .with_maximized(p.maximized);
    }
    if args.no_focus {
        viewport = viewport.with_active(false);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: place.is_none(),
        ..Default::default()
    };
    eframe::run_native(
        "Home Base",
        options,
        Box::new(move |cc| Ok(Box::new(app::HomeBase::new(cc, base.clone())))),
    )
}

use eframe::egui;

#[cfg(test)]
mod tests {
    #[test]
    fn icon_is_64_square_rgba() {
        assert_eq!(super::ICON_RGBA.len(), 64 * 64 * 4);
    }

    #[test]
    fn check_report_runs_on_a_fresh_folder() {
        let d = std::env::temp_dir().join(format!("hb-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let r = super::check_report(&d);
        assert!(d.join("projects.toml").exists());
        assert!(r.contains("Paths not found: 0"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
