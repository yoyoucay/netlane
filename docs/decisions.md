# Decisions

What was decided, when and why, newest first. "Owner" is Arif Febriana. "Agent" means that the owner asked the AI agent to choose and to write it down here. Every one of them can be changed later.

| Date | Decision | Why | By |
|---|---|---|---|
| 2027-01-01 | Windows 10 is the oldest Windows | Rust and the window toolkit dropped older ones. Supporting Windows 7 would need an unsupported compiler, and Microsoft no longer fixes its security holes | Agent |
| 2027-01-01 | Linux gets one file with an install script, built for GLIBC 2.17 | One file for all distributions. A package for each of them would be a lot of work, and Flatpak does not let a program see the others | Agent |
| 2027-01-01 | netlane asks to close the same programs again, and never closes them by itself | The player may need a program this time, and only they know. Here the switches are on in advance, because the player picked these programs before | Agent |
| 2027-01-01 | The question shows file names instead of window titles | The title of a browser is the page that is open. That can be private, and it changes | Agent |
| 2026-12-31 | The agent opens the pull request for 0.12.0, the owner merges it | The owner asked the agent to decide open questions. What gets into `master` stays in the owner's hands, best after a try on real Windows | Agent |
| 2026-12-31 | Licence: Apache 2.0 with a `NOTICE` file | The owner wants that others may change netlane, but have to name them as the first creator. Apache 2.0 demands that a `NOTICE` file is passed on. MIT only protects the licence text, and GPL would also force others to publish their changes | Agent |
| 2026-12-31 | The name is also in the window, the programs, the setup and the README | Then it is seen, and not only in a file | Agent |
| 2026-12-31 | Repository and releases stay private | The owner's wish | Owner |
| 2026-12-31 | "Look for updates once a day" is off at first | It finds nothing in a private repository. New versions come as a setup, which updates in place | Agent |
| 2026-12-31 | netlane does not take a setup from the download folder by itself | A website could place a false setup there, and netlane would make it look trustworthy | Agent |
| 2026-12-31 | No "memory cleaner" button | It moves programs to the slow disk, and the game stutters when they come back. Closing programs frees memory for real, and netlane shows how much | Agent |
| 2026-12-31 | The page GPU became PC, with processor, memory and graphics card side by side | One place answers "what slows me down". A seventh page would not fit into a small window | Agent |
| 2026-12-31 | Programs are ticked by the player, none is ticked in advance | Only the player knows whether voice chat or a guide is needed. Ticking and then clicking "Close 2 programs" is the confirmation | Agent |
| 2026-12-31 | Programs without a window are only shown, with a button to Windows' own startup settings | Without a window they can only be ended by force, which loses data and alarms anti-cheat systems | Agent |
| 2026-12-31 | Usage is read with one call for all programs | It opens no process. Anti-cheat systems watch who opens the game | Agent |
| 2026-12-31 | Short README for players, details in `docs/reference.md` | Players need three steps, not every option | Agent |
| 2026-12-31 | No frame limit through AMD's driver | AMD supports it only up to DirectX 11 in full screen | Agent |
| 2026-12-29 | Large changes go into one pull request | The owner's wish | Owner |
| 2026-12-29 | No automatic checks on GitHub, `./init.sh` instead | The account has no billing for them | Owner |
| 2026-12-29 | No servers of our own | They cost money every month | Agent |
