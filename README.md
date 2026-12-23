<p align="center"><img src="assets/icon.png" width="96" alt="The Home Base icon"></p>

<h1 align="center">Home Base</h1>

<p align="center">One window for all your projects, shared by you, Claude and ChatGPT.</p>

<p align="center"><a href="../../releases/latest"><b>Download the test version</b></a> · made by TeK (NerdyTeK)</p>

<p align="center"><img src="docs/window.png" width="88%" alt="The Home Base window with two AIs working on two made-up projects"></p>

<p align="center"><sub>Pictures show made-up projects.</sub></p>

> **This is a test version.** It works, but it has only been tried on one PC so far. If something is off, please [say so](../../issues/new/choose).

## Why

Start something with Claude, go on with ChatGPT, and the second one knows nothing about the first. Home Base keeps one set of plain notes for every project. Each AI reads where the last one stopped, and writes down where it stops.

## What it does

- **Live updates:** see which AI is on which project, and on what step. A check-in shows up in about 2 seconds.
- **Swap AIs any time:** every project has a hand-off note with what's done and one exact next step.
- **For you:** questions from every AI in one place.
- **Activity:** what every AI finished, newest first.
- **Today's focus:** one project and one next step at the top.
- **Works with normal chats too:** copy the catch-up into Claude or ChatGPT, then save its note with one button.
- **Ready layouts:** say what you're making (a game, a program, a website or videos) and it adds the right plan notes and folders.
- **Quick tour and Help:** a one-minute tour the first time (you can skip it), answers to common questions, and a report your own AI can use to find a fix.
- **Learn:** 16 short lessons for beginners, with messages to copy, a sample project and a check for private things before you share something. How to ask an AI for what you want, how to send it a sketch, chats and code chats, agents and swarms, best settings, your own AI at home, why AIs forget, rules files, and what all the words mean.
- **Back up:** one button zips a project's folder and notes.
- **Eleven looks:** from Emerald and Aurora to Ember and Frost.

<p align="center"><img src="docs/learn.png" width="88%" alt="The Learn page: a numbered sketch next to the game screen an AI could make from it"></p>

## Set it up

1. Download `Home-Base-1.0.0.zip` from [Releases](../../releases/latest) and unzip it anywhere, for example `D:\Home Base`.
2. Double-click **Home Base.exe**. It makes its notes folder by itself.
3. Press **Add a project**. Pick what you're making, type a name and paste the folder it lives in. New to AI? Open **Learn** first.
4. Connect your AIs on the **AIs** tab:
   - **Claude Code or Codex:** press *Copy start text* and paste it in. They check in and out by themselves.
   - **Claude chat or ChatGPT:** press *Copy catch-up for a chat* and paste it in. They can't open your files, so when they give you a hand-off note, press *Save an update* on the project and paste it.

For Windows 10 and 11, 64-bit. Tested on Windows 11. Nothing to install. To remove it, delete the folder.

## Is this safe?

Windows may say "Windows protected your PC", because the app isn't signed. All the source code is here, so you can read it or build it yourself. What it touches:

- **The internet:** nothing. It has no online features, no account and no tracking. The lessons are inside the app, and links in them are only copied.
- **Your files:** it reads the notes, folder names and dates of the projects you add. It writes its own files and the hand-off notes. When you pick a layout for a new project, it also makes that project's folder, plan notes and rules files, and never overwrites one that is already there. It keeps the old version of every note it changes in `backups`.
- **Backups:** the Back up button uses the zip tool that comes with Windows, on the project you pick.
- **The private check and the problem report:** both run on your PC. The report is only copied, nothing is sent.
- **Your programs:** it opens a folder, note or app only when you press its button.
- **Your AIs are separate.** Claude and ChatGPT read the notes you give them and send them to their own companies, like anything else you paste. Keep passwords and keys out of the notes.
- **Notes are instructions.** Your next AI follows what the hand-off says, so only save updates from your own chats.

The SHA-256 of the download is on the release page.

## Build it yourself

With [Rust](https://rustup.rs) installed: `cargo build --release`. The two programs land in `target\release`. Tests: `cargo test`.

## License

© 2026 TeK (NerdyTeK). All rights reserved. Free to download, use and share as the original zip; not to be sold, or republished as someone else's, without permission. See [LICENSE.txt](LICENSE.txt). The open source parts it uses are listed in [THIRD-PARTY.txt](THIRD-PARTY.txt).

Made with Claude. Claude, ChatGPT and Codex are trademarks of their owners; Home Base is not made or endorsed by them.
