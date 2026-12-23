//! What Home Base writes next to itself the first time it runs: an empty project list and
//! the notes every AI reads.

pub const DEFAULT_PROJECTS_TOML: &str = r#"# Home Base: your project list
#
# The easy way: press "Add a project" in the window. You can also edit this file.
#   * Write Windows paths in SINGLE quotes, like 'D:\Projects'.
#   * state can be: active, waiting, paused, idea, done
#   * Copy a whole [[project]] block to add a project. Delete a block to remove one.

[settings]
inbox = 'inbox'
refresh_seconds = 30
"#;

/// The notes, and what they are called.
pub const STARTER_NOTES: &[(&str, &str)] = &[
    (
        "00 START HERE.md",
        include_str!("../assets/starter/00 START HERE.md"),
    ),
    (
        "01 RULES FOR EVERY AI.md",
        include_str!("../assets/starter/01 RULES FOR EVERY AI.md"),
    ),
    (
        "02 HANDOFF TEMPLATE.md",
        include_str!("../assets/starter/02 HANDOFF TEMPLATE.md"),
    ),
    ("CLAUDE.md", include_str!("../assets/starter/CLAUDE.md")),
    ("AGENTS.md", include_str!("../assets/starter/AGENTS.md")),
];
