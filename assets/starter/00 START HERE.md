# Start here (every AI reads this first)

This folder is the shared memory for every project. Claude, ChatGPT and any other AI read the same notes, so one can stop and another can pick up right where it left off.

## When you start

1. Read `01 RULES FOR EVERY AI.md`.
2. See every project, who is on it and its next step: run `homebase.exe list` in this folder.
3. Pick up one project: `homebase.exe show "<project>"`, then read its `HANDOFF.md`.
4. Check in, so the user sees it in the Home Base window:

   ```
   homebase.exe start "<project>" --who "<your name>" --step "<what you do now>"
   ```

   If it says STOP, another AI is on it. Ask the user first.

## After every finished step

```
homebase.exe finish "<project>" --who "<your name>" --did "<what is done and checked>" --next "<one exact next step>"
```

Need an answer from the user? Add `--question "<your question>"`. Going on? Run `start` again with the new step.

## Can't run programs or open files?

Give the user the whole hand-off note as text, in the format of `02 HANDOFF TEMPLATE.md`. They save it with the button "Save an update" in Home Base.
