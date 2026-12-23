//! `homebase.exe`: how every AI (Claude Code, Codex) and script keeps the user Home
//! Base up to date. Plain command line; prints what it did and exits 0, or says what is
//! wrong and exits 1 (2 for a mistyped command).

use home_base::config::State;
use home_base::{model, update};
use std::path::PathBuf;

const HELP: &str = "homebase: keep Home Base up to date (for Claude Code, Codex and scripts)

  homebase list                       every project: state, who is on it, next step
  homebase show \"<project>\"            everything an AI needs to pick it up
  homebase recent                     the last 20 things done, by every AI
  homebase start  \"<project>\" --who \"<your name>\" --step \"<what you do now>\"
  homebase finish \"<project>\" --who \"<your name>\" --did \"<what is done and checked>\" --next \"<one exact next step>\"
  homebase snapshot                   rewrite the overview files

--step is one short line the user sees at the top of the window. New step, same project:
run start again with the new --step.

Extra for finish (left out = stays as it is):
  --doing \"...\"        the piece of work in progress
  --question \"...\"     open question for the user (repeat for more; --question none clears them)
  --dont \"...\"         a trap for the next AI
  --files \"...\"        files touched
  --state active|waiting|paused|idea|done
  --waiting-on \"...\"   what the project waits for

  --force              only when the user says so: go on although another AI is \"Working now\"
  --dir <folder>       use projects.toml from another folder

<project> is the name in projects.toml, or a part of it that fits only one project.
Use a name that tells your chat apart, like \"Claude Code (website)\" or \"ChatGPT\".
Don't put double quotes inside a value; use single quotes there.
start sets \"Working now\". finish rewrites the hand-off note's top lines, adds a history
line, updates projects.toml, and rewrites homebase-snapshot.json and
\"00 WHERE EVERYTHING STANDS.md\". Old versions go to backups\\homebase.
";

fn state(v: &str) -> Result<State, String> {
    State::ALL
        .into_iter()
        .find(|s| s.label().eq_ignore_ascii_case(v.trim()))
        .ok_or_else(|| {
            format!("--state must be active, waiting, paused, idea or done, not \"{v}\".")
        })
}

fn run() -> Result<String, (i32, String)> {
    let usage = |m: String| (2, format!("{m}\nRun homebase --help to see how it works."));
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let mut plain: Vec<String> = Vec::new();
    let mut f = update::Finish::default();
    let mut dir: Option<PathBuf> = None;
    let mut step: Option<String> = None;
    let mut finish_only: Option<String> = None;
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if !a.starts_with("--") {
            plain.push(a);
            continue;
        }
        match a.as_str() {
            "--help" => return Ok(HELP.to_owned()),
            "--force" => {
                f.force = true;
                continue;
            }
            _ => {}
        }
        let v = it
            .next()
            .filter(|v| !v.starts_with("--"))
            .ok_or_else(|| usage(format!("{a} needs a value after it.")))?;
        if !matches!(a.as_str(), "--who" | "--dir" | "--step") {
            finish_only = Some(a.clone());
        }
        match a.as_str() {
            "--dir" => dir = Some(PathBuf::from(v)),
            "--who" => f.who = v,
            "--step" => step = Some(v),
            "--did" => f.did = v,
            "--next" => f.next = v,
            "--doing" => f.doing = Some(v),
            "--dont" => f.dont = Some(v),
            "--files" => f.files = Some(v),
            "--waiting-on" => f.waiting_on = Some(v),
            "--state" => f.state = Some(state(&v).map_err(usage)?),
            "--question" => {
                let q = f.questions.get_or_insert_with(Vec::new);
                if !v.trim().eq_ignore_ascii_case("none") {
                    q.push(v);
                }
            }
            _ => return Err(usage(format!("Unknown option {a}."))),
        }
    }
    let base = dir
        .or_else(|| std::env::current_exe().ok()?.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let words: Vec<&str> = plain.iter().map(String::as_str).collect();
    if let (Some(o), false) = (&finish_only, words.first() == Some(&"finish")) {
        return Err(usage(format!("{o} only works with finish.")));
    }
    if step.is_some() && words.first() != Some(&"start") {
        return Err(usage("--step only works with start.".into()));
    }
    let bad = |m: String| (1, m);
    match words.as_slice() {
        [] | ["help"] => Ok(HELP.to_owned()),
        ["list"] => {
            let w = model::load_world(&base, None, false);
            if let Some(e) = w.list_error {
                return Err(bad(e));
            }
            let mut out = String::new();
            for i in model::ordered(&w) {
                let p = &w.projects[i];
                out.push_str(&format!("[{}] {}\n", p.state_text(), p.cfg.name));
                if p.forgot_check_out() {
                    out.push_str(&format!(
                        "    WENT QUIET: {} checked in and never checked out. Ask the user.\n",
                        p.handoff.working_now
                    ));
                } else if p.is_working() {
                    out.push_str(&format!("    WORKING NOW: {}\n", p.handoff.working_now));
                    if !p.handoff.step_now.is_empty() {
                        out.push_str(&format!("    step: {}\n", p.handoff.step_now));
                    }
                }
                out.push_str(&format!(
                    "    next: {}\n",
                    p.first_next().unwrap_or("(none written)")
                ));
            }
            Ok(out)
        }
        ["recent"] => {
            let w = model::load_world(&base, None, false);
            if let Some(e) = w.list_error {
                return Err(bad(e));
            }
            Ok(w.activity
                .iter()
                .take(20)
                .map(|e| format!("{} · {} · {}\n    {}\n", e.when, e.project, e.who, e.did))
                .collect())
        }
        ["show", p] => update::show(&base, p).map_err(bad),
        ["start", p] => update::start(&base, p, &f.who, step.as_deref(), f.force).map_err(bad),
        ["finish", p] => update::finish(&base, p, &f).map_err(bad),
        ["snapshot"] => update::snapshot(&base).map_err(bad).map(|changed| {
            if changed {
                "Snapshot updated."
            } else {
                "Snapshot was already up to date."
            }
            .to_owned()
        }),
        _ => Err(usage(format!(
            "Not understood: {}. Put the project name in quotes.",
            plain.join(" ")
        ))),
    }
}

fn main() {
    use std::io::Write;
    match run() {
        Ok(t) => {
            let _ = writeln!(std::io::stdout().lock(), "{}", t.trim_end());
        }
        Err((code, m)) => {
            let _ = writeln!(std::io::stderr().lock(), "{m}");
            std::process::exit(code);
        }
    }
}
