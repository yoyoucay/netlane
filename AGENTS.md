# Working on netlane

netlane finds where game lag comes from and applies reversible network tuning. Rust, Windows and Linux, one engine with a window and a command line. How it works: `docs/architecture.md`. How to use it: `README.md`. How people work together: `CONTRIBUTING.md`. What was decided and why: `docs/decisions.md`.

## Routine

1. Read `progress.md`, then `git log --oneline -10`.
2. Run `./init.sh`. If it fails before you changed anything, fix that first, in its own commit.
3. Take one task: the one you were given, or the first `todo` in `docs/roadmap.md` that this machine can verify.
4. Change only what that task needs. Write other finds under "Next" in `progress.md`.
5. Run `./init.sh` and the scenarios in `docs/testing.md` that the change touches. Update their results there. For changes to the window, also open it and look: `cargo run --bin netlane-gui`.
6. Commit as described below.
7. Write down a decision that somebody could question later in `docs/decisions.md`.
8. Update `feature_list.json` and `progress.md` when the state changed.

A task is done when `./init.sh` passes, the changed behaviour was run once, and README or docs match it. Set `done` only for behaviour that was run, and name how in `evidence`.

## Branches

New work starts on its own branch from `origin/master`, named `feature|fix|docs|refactor|perf|test|chore/short-topic`, for example `feature/close-again`. No `claude/...` or other names of tools. Details: `CONTRIBUTING.md`.

## One pull request per version

- Collect changes on the branch of the next version, as separate commits. Do not ask the owner for a pull request or a test after each one.
- Test everything that runs here or under Wine yourself.
- When the version is complete, give the owner one setup and one short list: only what changed and needs a real PC. Changes of documents need no test.
- After the owner confirms it, open the pull request with the results already in it.
- Only a serious mistake in a released version gets a pull request of its own.

## Commits

- One purpose per commit: a feature, a fix, a refactor or docs. Tests and docs of a feature go with it.
- Every commit passes `./init.sh` and can be reverted alone.
- Stage files by name, not `git add .`, and read `git diff --staged` first.
- Subject: `feat|fix|refactor|docs|test|chore|perf: what changes`, up to 72 characters. The body says why, if that is not obvious.
- The author and committer are the person who answers for the change. No AI agent as author, committer or co-author, and no session links. `./init.sh` checks this.
- An agent commits as the person it works for, with an address that this person wants to be public. For the owner, in this clone only, and without the agent's signing key:

```
git config --local user.name  "Arif Febriana"
git config --local user.email "44655602+yoyoucay@users.noreply.github.com"
git config --local commit.gpgsign false
```

## Rules

- netlane reads process names, window titles, the TCP table, log files, and the moments at which Windows gets a picture from a game. Never read game memory, inject code or change packets: anti-cheat systems ban players for that.
- Livestream takes the picture of the game's window from Windows, like other recording programs. It never records the whole screen, begins only after the player has confirmed it, and keeps the stream key out of messages, logs and files.
- Every system change is a `tune::Change` with a working `revert`, and is in the journal before it is applied.
- The exception are settings that Windows drops together with the program, such as game mode. They need a guard type whose `Drop` undoes them.
- "Start with Windows" is the one lasting setting without a journal: it belongs to the player, is visible in Task Manager, and is removed by its switch and by the uninstaller.
- The graphics card's power limit only goes down from normal and stays in the driver's range. Never change fans, voltage or clock speeds: a mistake there can damage the card.
- Read what programs use only through `sys::process_use`, which opens no process.
- netlane closes a program only after the player confirmed it, by asking its windows. Never end a process, and never offer it for games: some anti-cheat systems watch for that.
- The overlay is a window of netlane's own that lets clicks through. It never takes the focus from a game, and never becomes part of one.
- netlane never installs an update by itself, only after a click. Addresses for updates are fixed in release builds.
- Names that reach PowerShell pass `profile::check_executable`. Journal entries pass `Change::is_ours`.
- System calls live in `src/sys`. A function used by shared code exists in both `linux.rs` and `windows.rs`.
- `src/cli` and `src/bin/netlane-gui` only show results. Measuring and judging belong in the engine.
- Errors are variants of `error::Error` with a message that tells the user what to do. `unwrap` is denied outside tests, and every `unsafe` block needs a `SAFETY` comment.
- Every text for players follows `docs/ui-text.md`: plain words, "we" and "you", a next step for every error, and both languages. Put it in `tr(...)` and its translation in `locales/id.toml`.
- Do not run `tune --apply`, `restore` or `diagnose --load` on someone's machine without asking. The first two change the system, the last uses a lot of data.
