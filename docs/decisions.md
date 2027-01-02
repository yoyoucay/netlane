# Decisions

What was decided, when and why, newest first. "Owner" is Arif Febriana. "Agent" means that the owner asked the AI agent to choose and to write it down here. Every one of them can be changed later.

| Date | Decision | Why | By |
|---|---|---|---|
| 2027-01-02 | No iPhone in version 0.22.0 | It needs a receiver for AirPlay. The free one, UxPlay, is under the GPL, can only show the phone and not control it, and could not be tried here | Agent |
| 2027-01-02 | Settings have a page of their own behind a gear, and long explanations moved behind question marks | The owner found Optimize too full. Permissions and changes to Windows still say on the page what they do | Owner, layout by agent |
| 2027-01-02 | Screen Mirroring and Livestream are programs of their own, selected in the setup | The owner asked for it. Nothing extra is installed for others, and a crash there leaves netlane and the game alone | Owner |
| 2027-01-02 | Screen Mirroring uses scrcpy, and the setup contains it | It is the best tool for this, free, and maintained by others. First, Windows downloaded it on request, but the owner asked why there is anything to install. It adds 9 MB to the setup, and new versions of it come with new versions of netlane | Owner |
| 2027-01-02 | Livestream is our own and does not use OBS | The owner chose it: no second program and one button. Scenes, camera and microphone are not part of it | Owner |
| 2027-01-02 | Livestream records the window of the game and never the whole screen, with its sound alone by default | Nobody should show a chat or a call by accident | Agent |
| 2027-01-02 | The terms of use stay as they are | A stream only begins after the player has confirmed what others will see, and README describes it | Agent |
| 2027-01-02 | Players choose between six fonts, and not any font of their PC | The owner wants a choice. These are free to pass on, have all letters for both languages, and look the same on every PC. They are two sober ones, one for easy reading, two that suit games, and one with digits of equal width | Owner, selection by agent |
| 2027-01-02 | FPS comes from Event Tracing for Windows, as in PresentMon | It is the only way without a hook in the game, which anti-cheat systems forbid. It replaces the decision that the overlay shows no FPS | Owner wants FPS, way chosen by agent |
| 2027-01-02 | The user joins Performance Log Users once, instead of a question for administrator rights at every start | A question in front of a starting game is annoying, and a program with administrator rights that runs all evening is a risk. The group may see performance data of this PC, which the page says | Agent |
| 2027-01-02 | Settings for a game are remembered from what the player does, and not filled in on a form | It works like closing programs, which players know already. The power limit is offered and not set by itself, because Windows asks for permission | Agent |
| 2027-01-02 | The check before a game is a button and does not run by itself | It takes a few seconds, and nobody wants to be held up. What matters during the game comes as a message anyway | Agent |
| 2027-01-02 | History blames the PC or the connection by rate per hour, and nobody below it | Every game has a few stutters from loading. The values are estimates and can change with experience | Agent |
| 2027-01-02 | The overlay is never shown without a game, except as a preview that the player asks for | The owner expects it only after switching it on. A change in its settings also counts as asking, because nobody can choose colors without seeing them | Owner, details by agent |
| 2027-01-02 | The tour is offered once on the welcome page, and not started by itself. With lag, netlane offers help with that first | Nobody wants to be stopped before a game. It can be started again at the bottom of every page | Owner wants a tour, details by agent |
| 2027-01-02 | The report for the provider is a page for the browser, and netlane does not send it | Every PC can open, print and save it as a PDF. Providers have different addresses, and nothing leaves the PC without the player | Agent |
| 2027-01-02 | The report leaves out the names of games and all addresses | A provider does not need them, and the page may be passed on | Agent |
| 2027-01-02 | The message about full memory comes from 93%, and at most every 45 minutes | The PC page warns from 85%. A message in a game has to be worth it, and nobody closes programs in the middle of a match | Agent |
| 2027-01-02 | Text size enlarges the whole window, in three steps | It is simple, and nothing overlaps. Larger steps would not fit on a laptop with 768 lines | Agent |
| 2027-01-02 | A damaged list of games is put aside and never deleted | The player may have edited it by hand | Agent |
| 2027-01-02 | An agent collects its changes on one branch and opens one pull request per version. It tests by itself what it can. The owner tests once per version, and only what needs a real PC | One pull request and one test for each small change is repeated work for the owner | Owner, details by agent |
| 2027-01-02 | The window shows once what netlane is for, that it is free and without guarantee, and that it is used at one's own risk. Without agreeing it does not go on | The owner wants players to know this, and that nobody is responsible for accidents. The setup alone does not reach everybody. The terms say "as far as the law allows", because many countries do not let anyone exclude all liability | Owner, text by agent |
| 2027-01-02 | No key agrees to the notice, and closing it ends netlane | Nobody should agree by accident, or have it running without having agreed | Agent |
| 2027-01-02 | A damaged list of games is ignored by the window and not repaired | The player may have edited it by hand and wants it back. The command line still stops, because scripts need to know | Agent |
| 2027-01-02 | After a crash, netlane leaves a note on this PC and sends nothing | There is no tracking. The note becomes part of a report only if the player sends one | Agent |
| 2027-01-02 | The sensors start after the first pictures of the window | Both load the graphics driver, and at the same moment they can block each other | Agent |
| 2027-01-02 | `chrono` stays for now | It is unmaintained, but has no known security problem. Replacing it touches all times and charts, which is too much right before a release | Agent |
| 2027-01-02 | Programs have the name from their file, and only games the title of their window | Titles are long and can be private: the name of a chat partner or of a page. They would also be in reports. The files of games often have names of the game engine, so there the title is better | Agent |
| 2027-01-02 | No game is chosen at the first start | Path of Exile 2 was preselected, which makes no sense to players of other games. Until a game opens, netlane shows the internet connection. The command line keeps its default, because scripts may use it | Agent |
| 2027-01-02 | No edition for the Microsoft Store | The Store does not accept programs that need administrator rights, so the edition would lack network priority and the power limit, and somebody would have to look after two kinds of netlane | Agent |
| 2027-01-02 | No paid certificate. The setup stays unsigned for now | The owner does not want to spend money on a free program. README and release pages explain the warning | Owner |
| 2027-01-02 | The font is Plus Jakarta Sans, as unchanged files | The owner chose it. It is under the SIL Open Font License 1.1, without a reserved name and without limits for embedding. That allows it in a program of any licence, if the text of its licence comes along. It has all letters that both languages need | Owner |
| 2027-01-02 | netlane moves more, but not during the game | The owner wants animations when it loads and after each click. Whoever has switched off the animations of Windows gets none, and decoration stops while the window is not in use, so that it costs the game nothing | Owner, agent |
| 2027-01-02 | Transparency of the overlay is only for its background | Transparent text cannot be read above a game | Agent |
| 2027-01-02 | The overlay stays as long as the game is open, and not only while it is in front | After netlane is closed to its icon, Windows often leaves its hidden window or another program in front, and the overlay was gone. The old rule is a choice | Owner reported it, agent |
| 2027-01-02 | The README is a project page in a neutral tone, with the author at its end | The owner wants it professional, without "Created by" at the top. `NOTICE` and About still name the first creator | Owner |
| 2027-01-02 | The overlay is a click-through window of netlane above the game, drawn by Windows itself, and off at first | Other overlays put code into the game, which anti-cheat systems forbid. A window of its own also works while netlane is hidden and needs no part of the graphics card. Nobody can test it with every anti-cheat system, so the player decides | Owner asked for it, agent |
| 2027-01-02 | The overlay shows no FPS | It needs a hook in the game, or administrator rights for the event log of Windows | Agent |
| 2027-01-02 | Texts follow `docs/ui-text.md`, in English and Bahasa Indonesia | Rules of the owner. English is the key for the translation, so the code stays readable and a test finds what is missing | Owner |
| 2027-01-02 | The terms of use stay in English only, also in the setup | A translation would be a second legal text that nobody has checked. The window and the setup say so | Agent |
| 2027-01-02 | The command line and the report stay in English | Scripts read the one, and everybody who helps reads the other | Agent |
| 2027-01-02 | The product is "Netlane" in texts, and files and commands stay `netlane` | The rules of the owner write it that way. Renaming files would break updates | Owner, agent |
| 2027-01-02 | Feedback goes to the issues on GitHub through the player's browser | The owner wants it there, with an e-mail to the team. netlane could only send them by itself with a key inside the program, which anybody could take out and misuse. So the player reads the text and sends it with their own account | Owner, agent |
| 2027-01-02 | The icon shows a shape and a colour, not the ping as a number | At 16 pixels a number is hard to read and changes all the time. Different shapes also work for people who cannot tell red from green. The number is in the text on hover | Agent |
| 2027-01-02 | Branches are named after what they do, such as `feature/...` or `fix/...` | The owner's wish. Everybody sees what a branch is for, and not who or what made it | Owner |
| 2027-01-02 | The repository is public | The owner switched it on 1 January 2027, and wants others to take part. This replaces "stay private" below | Owner |
| 2027-01-02 | The licence stays Apache 2.0, and `TERMS.txt` explains it in plain words | It already does what the owner wants: others may change netlane and have to name the first creator. Self-written licences scare contributors away and have gaps. The terms add no duty that the licence does not have | Agent |
| 2027-01-02 | Changed versions need their own name | Otherwise players blame netlane for a copy. Apache 2.0 does not give the name away, so this only says it clearly | Agent |
| 2027-01-02 | Contributors keep their rights and sign nothing | Section 5 of the licence already covers contributions. A contract to sign keeps people away | Agent |
| 2027-01-02 | "Look for updates once a day" is on | The releases are public now, so it finds something. The switch stays | Agent |
| 2027-01-02 | The checks on GitHub are prepared, but start only by hand | They are free for public repositories, but GitHub starts none while the account has a billing problem. Checks that always fail would mark every contribution red | Agent |
| 2027-01-02 | The agent commits with the anonymous GitHub address of the owner | The history is public now, and shows the private address in older commits | Agent |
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
