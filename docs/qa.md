# QA review

What a review before production found, what was fixed, and what is still open. Newest review first. How to repeat the scenarios (C, W) is in [testing.md](testing.md).

## Version 0.22.0, 2 January 2027

**Result:** ready to release. No known mistake blocks it. On real Windows, the owner has tried the setup with the optional programs, a private stream to YouTube, and an iPhone with picture and sound. All of it works.

| Id | Weight | Problem | Now |
|---|---|---|---|
| Q16 | High | With a direct link to Media Foundation, netlane would not start on editions of Windows without media features | Fixed before release: it is loaded when a stream begins |
| Q18 | Medium | The owner installed both programs and could not find them: netlane showed them only far down on the page Optimize | Fixed before release: a tab "Extras" opens them. It is only there if one is installed |
| Q17 | Medium | Pictures that an encoder sends out of order had wrong times | Fixed before release: the time of decoding and the time of showing are sent apart |

Not tried on real Windows:

- Screen Mirroring with a real Android phone (W76). The owner has none, so the release says so.
- Livestream to Twitch or another service, and on a PC without help from the graphics card.
- Whether the encoder ran on the graphics card of the owner. Livestream says so on its page if it did not, and nothing was reported.
- The settings behind the gear (W78) were not reported on their own.

## Version 0.21.0, 2 January 2027

**Result:** ready to release. No known mistake blocks it. The owner has tried the permission for FPS, the FPS in the overlay, the check before a game, the settings for each game and the fonts on real Windows. All of it works.

| Id | Weight | Problem | Now |
|---|---|---|---|
| Q15 | High | `netlane fps` ended the session of the window, whose overlay then kept the last FPS until the next game. Found while reading the output of the owner | Each has a session of its own, an ended one is started again, and old values disappear after three seconds |

Not tried on real Windows: taking back the permission for FPS, a PC with Wi-Fi or a battery, and FPS and stutter in History.

Open: a game that does not use DXGI (W73). The numbers of the events come from what other open tools use, because Microsoft does not document them. They are right on the PC of the owner.

## Version 0.20.0, 2 January 2027

**Result:** ready to release. No known mistake blocks it. The owner has tried the setup over 0.19.0, the report and the last seven days, tests across a restart, larger text, the tour and the preview of the overlay on real Windows. All of it works.

Not tried on real Windows: the message about full memory, and the button for a damaged list of games.

| Id | Weight | Problem | Now |
|---|---|---|---|
| Q13 | Medium | The overlay appeared by itself after the setup. It was still switched on, and the page Optimize, which netlane opened again, showed a preview at once. Found by the owner | A preview only appears after a change or with "Show preview" (W68) |
| Q14 | Low | "Delete game" was cut off at the right edge on some window widths | A small cross |

## Version 0.19.0, 2 January 2027

**Result:** ready to release. No known mistake blocks it. The review ran on Linux and under Wine, a stand-in for Windows. The owner then went through the steps under "Before the release" on a real Windows PC. That trial found Q11, and after its fix the owner reports that all steps work.

### What was looked at

- Damaged, unreadable and hand-edited files: games, history, settings, record of changes
- Wrong input on the command line, no internet, no graphics card
- First start, silent update from 0.18.0, setup, uninstalling, quitting, second start
- A crash of the window
- 32 starts in a row, and the memory over 50 seconds
- Known security problems of all 411 libraries, in the database osv.dev
- The code that changes the system and undoes it, and the code that updates netlane
- Terms and what players are told before they use netlane

### Found and fixed

| Id | Weight | Problem | Now |
|---|---|---|---|
| Q1 | Blocker | One wrong character in the list of added games kept the window from opening, and the message blamed the graphics driver | It opens with the built-in games and says what to do (W57) |
| Q2 | Blocker | The window and the sensors loaded the graphics driver at the same moment. Under Wine, 5 of 16 starts never showed a window, also with 0.18.0. Never reported from real Windows | The sensors wait for the first pictures. 32 of 32 starts worked (W59) |
| Q3 | High | A power cut could leave the record of changes empty. Then netlane could not undo them | It is forced onto the disk before the first change |
| Q4 | High | When one change could not be undone, the others were not tried | All are tried, and the record stays for another try |
| Q5 | High | One broken character hid the whole history and kept new games from being saved | Only the damaged line is left out (C8) |
| Q6 | High | After a crash, the window vanished without a word | A message says what to do, and a note goes into the report (W58) |
| Q7 | High | Who got netlane by a silent update, with winget or on Linux never saw the terms | The window asks once for each version of the terms (W56) |
| Q8 | Medium | Titles of windows were shown and saved. They can hold the name of a chat partner or of a page | Programs have the name from their file (W54) |
| Q9 | Medium | Path of Exile 2 was chosen for everybody | Nothing is chosen until a game opens (W2) |
| Q10 | Low | "Your game is lagging" beside "No game is open yet" | Without a game, it speaks of the connection |
| Q11 | High | After Netlane was minimized for half a minute and then ended, the next start showed a tiny window. Found by the owner on real Windows, also in 0.18.0 | A size from a minimized window is not saved, and a spoiled one is replaced at the start (W60) |
| Q12 | High | The release first had files from before the fix of Q11, because several packages with similar names existed. Nobody had downloaded them | The right files are online and were compared. There is one package per version, and the checksums are compared after publishing, see [maintaining.md](maintaining.md) |

### Known issues

| Id | Weight | Issue | What to do |
|---|---|---|---|
| K1 | High | Checks on GitHub do not run, because the account is locked for billing. Mistakes on real Windows only show on the owner's PC | The owner solves it with GitHub, see [maintaining.md](maintaining.md) |
| K2 | Medium | The setup is not signed, so Windows warns about an unknown publisher | winget avoids it, and a request is open. No paid certificate, see [decisions.md](decisions.md) |
| K3 | Medium | NVIDIA and Intel cards, Wi-Fi, laptops and games other than Path of Exile 2 were never tried for real | Ask for reports through Feedback. `try-games` and `other-gpus` in [roadmap.md](roadmap.md) |
| K4 | Low | The library `chrono` is no longer maintained (RUSTSEC-2026-0543). It has no known security problem | Replace it with `jiff`. It is used for times in the history, in the report and on the charts |
| K6 | Low | The terms exist in English only | Needs somebody who knows the law, not only the language |
| K7 | Low | Nobody who speaks Bahasa Indonesia as a first language has read all texts | The owner or a contributor |
| K8 | Low | Memory was only watched for 50 seconds. It stayed at 146 MB in a test build | Leave it open for an evening and compare in Task Manager |

### Ideas for improvement

- The folder for the record of changes in `ProgramData` could get access rights of its own. What is read from it is checked already.
- The notice about the terms could also be shown before `tune --apply` on the command line. Now it is part of `--help`.
- The command line could treat a damaged list of games like the window. Now it stops and names the file.

### Before the release

Done for 0.19.0 by the owner, on a PC with cable and a Radeon RX 7600 XT. Repeat it for the next version. On real Windows, about ten minutes:

1. Install the setup over 0.18.0. The notice appears once, and not at the next start (W56).
2. Minimize the window for a minute, quit with the icon, and open it again. It has its normal size (W60).
3. Look at PC: names of programs, no titles of chats or pages (W54).
4. Right-click the icon, "Show overlay", play, and switch it off again (W55).
5. Apply something under Optimize and undo it (W11).
