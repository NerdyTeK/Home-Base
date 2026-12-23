//! The Learn page's lessons (plain text, read from `assets/learn/lessons.txt`) and the
//! ready-made project layouts. No drawing here.

use std::path::Path;

const TEXT: &str = include_str!("../assets/learn/lessons.txt");

/// One piece of a lesson, in the order it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    Heading(&'static str),
    Text(&'static str),
    Bullet(&'static str),
    Tip(&'static str),
    /// A word and what it means.
    Term(&'static str, &'static str),
    /// A message to copy: its name and the text.
    Prompt(&'static str, &'static str),
    /// A drawn picture.
    Picture(&'static str),
    Layout(Kind),
    /// The steps for a local AI.
    LocalAi,
    /// Every message to copy, with a search box.
    Prompts,
    /// Where the rules files are.
    Rules,
    /// The button for the sample project.
    Sample,
    /// The check for private things.
    Private,
    /// The button for the quick tour.
    Guide,
    /// The report for an AI when something is broken.
    Report,
}

pub struct Lesson {
    pub title: &'static str,
    pub blocks: Vec<Block>,
}

/// Every lesson, in order.
pub fn lessons() -> Vec<Lesson> {
    let mut all: Vec<Lesson> = Vec::new();
    let mut prompt: Option<(&'static str, usize)> = None;
    let mut at = 0;
    for raw in TEXT.split_inclusive('\n') {
        let start = at;
        at += raw.len();
        let line = raw.trim_end();
        if let Some((name, from)) = prompt {
            if line == "```" {
                prompt = None;
                if let Some(l) = all.last_mut() {
                    l.blocks
                        .push(Block::Prompt(name, TEXT[from..start].trim_end()));
                }
            }
            continue;
        }
        if let Some(title) = line.strip_prefix("# ") {
            all.push(Lesson {
                title,
                blocks: Vec::new(),
            });
            continue;
        }
        let Some(l) = all.last_mut() else { continue };
        let block = if let Some(name) = line.strip_prefix("```") {
            prompt = Some((name, at));
            continue;
        } else if let Some(t) = line.strip_prefix("## ") {
            Block::Heading(t)
        } else if let Some(t) = line.strip_prefix("- ") {
            Block::Bullet(t)
        } else if let Some(t) = line.strip_prefix("> ") {
            Block::Tip(t)
        } else if let Some((w, m)) = line.strip_prefix("| ").and_then(|t| t.split_once(" | ")) {
            Block::Term(w, m)
        } else if let Some(p) = line.strip_prefix("!pic ") {
            Block::Picture(p)
        } else if let Some(k) = line.strip_prefix("!layout ").and_then(Kind::from_key) {
            Block::Layout(k)
        } else if let Some(b) = special(line) {
            b
        } else if line.is_empty() {
            continue;
        } else {
            Block::Text(line)
        };
        l.blocks.push(block);
    }
    all
}

fn special(line: &str) -> Option<Block> {
    Some(match line {
        "!local" => Block::LocalAi,
        "!prompts" => Block::Prompts,
        "!rules" => Block::Rules,
        "!sample" => Block::Sample,
        "!private" => Block::Private,
        "!guide" => Block::Guide,
        "!report" => Block::Report,
        _ => return None,
    })
}

/// Words that get their meaning when the mouse is on them, longest first. Only words that
/// mean one thing in these lessons.
const HOVER: &[&str] = &[
    "hallucination",
    "open source",
    "embedding",
    "local AI",
    "terminal",
    "hand-off",
    "context",
    "API key",
    "GitHub",
    "commit",
    "prompt",
    "agent",
    "swarm",
    "token",
    "VRAM",
    "repo",
    "GDD",
    "MCP",
    "RAG",
    "Git",
];

/// The first place each known word is used in a text: where, how long, what it means.
pub fn known_words(text: &str) -> Vec<(std::ops::Range<usize>, &'static str)> {
    use std::sync::OnceLock;
    static MEAN: OnceLock<Vec<(&'static str, &'static str)>> = OnceLock::new();
    let mean = MEAN.get_or_init(|| {
        let all = lessons();
        let terms: Vec<(&str, &'static str)> = all
            .iter()
            .filter(|l| l.title == "Words to know")
            .flat_map(|l| &l.blocks)
            .filter_map(|b| match b {
                Block::Term(w, m) => Some((*w, *m)),
                _ => None,
            })
            .collect();
        HOVER
            .iter()
            .filter_map(|h| {
                let m = terms
                    .iter()
                    .find(|(w, _)| w.split(", ").any(|w| w.eq_ignore_ascii_case(h)))?;
                Some((*h, m.1))
            })
            .collect()
    });
    let low = text.to_ascii_lowercase();
    let mut out: Vec<(std::ops::Range<usize>, &'static str)> = Vec::new();
    for (w, m) in mean {
        let want = w.to_ascii_lowercase();
        let hit = low.match_indices(&want).find_map(|(i, _)| {
            let mut end = i + want.len();
            if low[end..].starts_with('s') {
                end += 1;
            }
            let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            let free = !letter(low[..i].chars().next_back())
                && !letter(low[end..].chars().next())
                && !out.iter().any(|(r, _)| i < r.end && r.start < end);
            free.then_some(i..end)
        });
        if let Some(r) = hit {
            out.push((r, *m));
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// The sample project: what it is, and its notes with everything filled in.
pub const SAMPLE_NAME: &str = "Sample - Coin Catcher";
pub const SAMPLE_WHAT: &str = "A finished example, so you can see what good notes look like.";
pub const SAMPLE_DID: &str =
    "The player can walk, jump and catch coins. Tested: level one can be finished in 40 seconds.";
pub const SAMPLE_NEXT: &str = "Add one bird that takes a coin away when it touches the player.";
pub const SAMPLE_ASK: &str = "Should the coins make a sound? This is only an example question.";
pub const SAMPLE_NOTES: &[(&str, &str)] = &[
    (
        "GAME PLAN.md",
        include_str!("../assets/learn/sample/GAME PLAN.md"),
    ),
    ("TASKS.md", include_str!("../assets/learn/sample/TASKS.md")),
    (
        "MY REQUESTS.md",
        include_str!("../assets/learn/sample/MY REQUESTS.md"),
    ),
    (
        "00 START HERE.md",
        include_str!("../assets/learn/sample/00 START HERE.md"),
    ),
];

/// Put the sample's notes in its folder. A note that is already there stays as it is.
pub fn write_sample(notes: &Path) -> std::io::Result<()> {
    for (name, text) in SAMPLE_NOTES {
        write_new(&notes.join(name), text)?;
    }
    Ok(())
}

/// What the local AI steps are: a title, what to do, and something to copy.
pub const LOCAL_AI: &[(&str, &str, &str)] = &[
    (
        "Look at your graphics card",
        "Task Manager, Performance, GPU: \"Dedicated GPU memory\" (VRAM). 8 GB runs a small AI, 16 GB a better one, 24 GB a good one. NVIDIA works, and many AMD cards do too.",
        "",
    ),
    (
        "Install Ollama",
        "It runs the AI on your PC. Free. Get it from its own site:",
        "https://ollama.com/download/windows",
    ),
    (
        "Get an AI model",
        "Open Terminal and paste one line. This one is about 3 GB and fits 8 GB of VRAM. With 16 GB try gemma4:12b, with 24 GB qwen3.8:27b. Type /bye to stop. Newer ones come out all the time: ollama.com/library lists them.",
        "ollama run qwen3.5:4b",
    ),
    (
        "Install AnythingLLM Desktop",
        "This is the window for your notes and chats. Free. In its settings, pick Ollama as the AI provider. It sends anonymous usage numbers unless you turn that off under Privacy.",
        "https://anythingllm.com/download",
    ),
    (
        "Add your notes",
        "Make a workspace. Press the upload button next to its name, drop your notes in, tick them, then **Move to Workspace** and **Save and Embed**. Buttons can change names in newer versions.",
        "",
    ),
    (
        "Want just one simple app?",
        "LM Studio finds, downloads and chats with local AIs in one window.",
        "https://lmstudio.ai/download",
    ),
];

/// What a new project is, so it starts with the right notes and folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Plain,
    Game,
    Program,
    Website,
    Videos,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Plain,
        Kind::Game,
        Kind::Program,
        Kind::Website,
        Kind::Videos,
    ];

    fn from_key(k: &str) -> Option<Kind> {
        match k {
            "game" => Some(Kind::Game),
            "program" => Some(Kind::Program),
            "website" => Some(Kind::Website),
            "videos" => Some(Kind::Videos),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Plain => "Just the hand-off note",
            Kind::Game => "Game",
            Kind::Program => "Program",
            Kind::Website => "Website",
            Kind::Videos => "Videos",
        }
    }

    /// The first step written in a new hand-off when none was typed.
    pub fn first_step(self) -> &'static str {
        match self {
            Kind::Plain => "",
            Kind::Game => "Fill in GAME PLAN.md together, then list the first five small steps.",
            Kind::Website => "Fill in SITE PLAN.md together, then list the first five small steps.",
            Kind::Videos => "Fill in VIDEO PLAN.md together, then list the first five small steps.",
            Kind::Program => "Fill in PLAN.md together, then list the first five small steps.",
        }
    }

    /// Folders for the project folder.
    pub fn folders(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Kind::Plain => &[],
            Kind::Game => &[
                ("Game", "the game itself (the engine's project)"),
                ("Art", "pictures and models you made"),
                ("Sound", "music and sound effects"),
                ("Reference pictures", "looks you like, and sketches"),
                ("Builds", "versions you can play"),
            ],
            Kind::Program => &[
                ("src", "the code"),
                ("tests", "checks that it still works"),
                ("docs", "help and pictures"),
                ("builds", "finished versions"),
            ],
            Kind::Website => &[
                ("site", "the pages"),
                ("site\\images", "pictures on the site"),
                ("Reference pictures", "sites and looks you like"),
            ],
            Kind::Videos => &[
                ("Raw", "recordings, never edited"),
                ("Edit", "the edit you are working on"),
                ("Music and sounds", "only what you may use"),
                ("Thumbnails", "pictures for the video"),
                ("Done", "finished videos"),
            ],
        }
    }

    /// Notes for the project's notes folder: the name, what it is for, the text.
    pub fn notes(self) -> &'static [(&'static str, &'static str, &'static str)] {
        const START: (&str, &str, &str) = (
            "00 START HERE.md",
            "which note is for what",
            "# {name}: start here\n\n1. `HANDOFF.md`: where we stopped and the one next step. Read it first.\n2. The plan note: what we are making.\n3. `TASKS.md`: the small steps, with a box to tick.\n4. `MY REQUESTS.md`: what I asked for, in my own words.\n\nWork on one step, test it, then update `HANDOFF.md` and `TASKS.md`.\n",
        );
        const ASKED: (&str, &str, &str) = (
            "MY REQUESTS.md",
            "what you asked for, in your words",
            "# My requests\n\nThe AI writes down what I asked for, in my own words, with the date. It never changes them.\nIt ticks a box only when the thing is made and tested.\n\n- [ ] \n",
        );
        const TASKS: (&str, &str, &str) = (
            "TASKS.md",
            "small steps, the next one on top",
            "# Tasks\n\nSmall steps. The next one is on top. Each one says how to check it.\n\n## To do\n- [ ] Fill in the plan\n\n## Done\n",
        );
        const LOOK: (&str, &str, &str) = (
            "LOOK AND SOUND.md",
            "colors, light, camera, music",
            include_str!("../assets/learn/LOOK AND SOUND.md"),
        );
        match self {
            Kind::Plain => &[],
            Kind::Game => {
                const N: &[(&str, &str, &str)] = &[
                    (
                        "GAME PLAN.md",
                        "the game design document (GDD)",
                        include_str!("../assets/learn/GAME PLAN.md"),
                    ),
                    LOOK,
                    TASKS,
                    ASKED,
                    START,
                ];
                N
            }
            Kind::Program => {
                const N: &[(&str, &str, &str)] = &[
                    (
                        "PLAN.md",
                        "what it does, every button",
                        include_str!("../assets/learn/PLAN.md"),
                    ),
                    (
                        "HOW IT WORKS.md",
                        "where things are in the code",
                        "# How it works\n\nThe AI that builds this keeps it up to date.\n\n- How to start it:\n- How to build it:\n- How to test it:\n- What each file does:\n- Known problems:\n",
                    ),
                    TASKS,
                    ASKED,
                    START,
                ];
                N
            }
            Kind::Website => {
                const N: &[(&str, &str, &str)] = &[
                    (
                        "SITE PLAN.md",
                        "every page and its goal",
                        include_str!("../assets/learn/SITE PLAN.md"),
                    ),
                    (
                        "WORDS AND PICTURES.md",
                        "the real text for each page",
                        "# Words and pictures\n\nThe real text for each page, and which picture goes where.\n\n## Home page\n- Title:\n- One line under it:\n- Text:\n- Button says:\n- Picture:\n",
                    ),
                    TASKS,
                    ASKED,
                    START,
                ];
                N
            }
            Kind::Videos => {
                const N: &[(&str, &str, &str)] = &[
                    (
                        "VIDEO PLAN.md",
                        "hook, parts, ending",
                        include_str!("../assets/learn/VIDEO PLAN.md"),
                    ),
                    TASKS,
                    ASKED,
                    START,
                ];
                N
            }
        }
    }

    /// Write this kind's notes and folders. Nothing that is already there is changed, and
    /// folders are only made in an empty project folder.
    pub fn write(self, name: &str, notes: &Path, folder: Option<&Path>) -> std::io::Result<()> {
        std::fs::create_dir_all(notes)?;
        for (file, _, text) in self.notes() {
            write_new(&notes.join(file), &text.replace("{name}", name))?;
        }
        let Some(folder) = folder.filter(|_| self != Kind::Plain) else {
            return Ok(());
        };
        if std::fs::read_dir(folder)?.next().is_some() {
            return Ok(());
        }
        for (sub, _) in self.folders() {
            std::fs::create_dir_all(folder.join(sub))?;
        }
        make_rules(name, notes, folder)
    }
}

/// AGENTS.md and CLAUDE.md for a project folder. One that is already there stays as it is.
pub fn make_rules(name: &str, notes: &Path, folder: &Path) -> std::io::Result<()> {
    let rules = format!(
        "# {name}\n\nThe notes for this project are in `{}`.\n\n1. Read `HANDOFF.md` there first, then the plan.\n2. Do one small step, then test it.\n3. Update `HANDOFF.md` after every finished step.\n4. Ask before deleting, moving or overwriting anything.\n5. Never put passwords or keys in a file.\n",
        notes.display()
    );
    write_new(&folder.join("AGENTS.md"), &rules)?;
    write_new(&folder.join("CLAUDE.md"), &rules)
}

fn write_new(p: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(p)
    {
        Ok(mut f) => f.write_all(text.as_bytes()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_of(all: &[Lesson], b: Block) -> usize {
        all.iter()
            .flat_map(|l| &l.blocks)
            .filter(|x| **x == b)
            .count()
    }

    #[test]
    fn known_words_are_whole_words_and_used_once() {
        let t = "Two agents and an agent. The Git repo, not the digit. An API key.";
        let got: Vec<&str> = known_words(t).iter().map(|(r, _)| &t[r.clone()]).collect();
        assert_eq!(got, ["agents", "Git", "repo", "API key"]);
        // Every word in the list has its meaning in "Words to know".
        for h in HOVER {
            assert_eq!(known_words(h).len(), 1, "{h}");
        }
    }

    #[test]
    fn every_lesson_reads() {
        let all = lessons();
        assert_eq!(
            all.len(),
            // Not the headings inside the texts to copy.
            TEXT.split("```")
                .step_by(2)
                .flat_map(str::lines)
                .filter(|l| l.starts_with("# "))
                .count()
        );
        // The library page is one big block, so it is short on purpose.
        for l in all.iter().filter(|l| !l.blocks.contains(&Block::Prompts)) {
            assert!(l.blocks.len() > 3, "{}", l.title);
        }
        let count =
            |f: fn(&Block) -> bool| all.iter().flat_map(|l| &l.blocks).filter(|b| f(b)).count();
        let fences = TEXT.lines().filter(|l| l.starts_with("```")).count();
        assert_eq!(count(|b| matches!(b, Block::Prompt(..))) * 2, fences);
        assert_eq!(count(|b| matches!(b, Block::Layout(_))), 4);
        for b in [
            Block::LocalAi,
            Block::Prompts,
            Block::Rules,
            Block::Sample,
            Block::Private,
            Block::Guide,
            Block::Report,
        ] {
            assert_eq!(count_of(&all, b), 1, "{b:?}");
        }
        assert!(!LOCAL_AI.is_empty());
        // A line that starts like a mark but wasn't understood would show as plain text.
        for b in all.iter().flat_map(|l| &l.blocks) {
            if let Block::Text(t) = b {
                assert!(!t.starts_with(['!', '|', '`', '#']), "{t}");
            }
        }
    }

    #[test]
    fn layouts_never_write_over_anything() {
        let d = std::env::temp_dir().join(format!("home-base-kind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (notes, folder) = (d.join("notes"), d.join("work"));
        std::fs::create_dir_all(&notes).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(notes.join("TASKS.md"), "mine").unwrap();
        Kind::Game.write("Moon", &notes, Some(&folder)).unwrap();
        assert_eq!(
            std::fs::read_to_string(notes.join("TASKS.md")).unwrap(),
            "mine"
        );
        assert!(
            std::fs::read_to_string(notes.join("GAME PLAN.md"))
                .unwrap()
                .contains("Moon")
        );
        assert!(folder.join("Reference pictures").is_dir() && folder.join("AGENTS.md").is_file());
        // A folder with something in it stays as it is.
        Kind::Program.write("Moon", &notes, Some(&folder)).unwrap();
        assert!(!folder.join("src").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
