# End-to-end tests

Each scenario follows what a player does, from start to result. Command line scenarios run by themselves with `cargo test`. Window scenarios are done by hand. None of C1 to C7 changes a setting of the machine.

## Command line

Code: `tests/cli.rs`.

| Id | Scenario | Expected |
|---|---|---|
| C1 | Add a game that is open, list games, add it again, remove it | Listed as running. The second add is refused. Gone after removal |
| C2 | Enter a harmful program name, an unknown game, a game without server list | Exit code 2 and a message that says what is wrong |
| C3 | Start with a broken game list | Exit code 2 and the path of the file |
| C4 | Test a steady connection | "Your connection is fine" |
| C5 | Record to a CSV file, then again to the same file | Samples in the file. The second run refuses to overwrite |
| C6 | Change the network mode of a game | Only that value changes, the original is kept, unknown values are refused |
| C8 | Show the history, with a damaged line and broken characters in the file | The other games are shown in words |
| C9 | Print the text for a helper, once with a history that cannot be read | Version, system, game and card are in it. The error is too, without the name of the user folder |
| C10 | List what programs take | The whole PC, a sentence of advice, and a line per program |
| C7 | Show the tuning plan on Windows | Names each change, changes nothing, refuses to limit the game itself |

## Graphics card without a card

`tests/fake_adlx.c` stands in for the Radeon driver under Wine. Its header says how to build it. Run `netlane gpu`, `gpu --limit`, `gpu --limit --apply` and `restore` for each value of `FAKE_ADLX`:

| Id | Case | Expected |
|---|---|---|
| G1 | No Radeon driver, `nocard`, `fail` | The card as Windows describes it. The limit cannot be changed |
| G2 | Normal | All values. The limit is applied, survives `restore --only network`, and is undone by `restore` |
| G3 | `integrated`, `locked` | Missing sensors are "not known". The limit cannot be changed |
| G4 | A limit above 0%, below the range, or the present one | Refused with exit code 2 |
| G5 | `auto`, `ignore` | Says why. Nothing stays applied |
| G6 | The card went back to normal by itself, then `restore` | Works |
| G7 | Programs, with `tests/fake_pdh.c` | Listed by usage. Without it the counters are missing and the message says so |
| G8 | `cached`, in the window: apply, switch pages quickly, undo | Applied without "This is not active any more". After undo the present limit is 0% and can be applied again |
| G9 | A card of another brand: set `VideoPciVendorID` and `VideoPciDeviceID` under `HKCU\Software\Wine\Direct3D` to 0x10de and 0x06cd, for G1 to G8 to 0x1002 and 0x687f | The name of the card, without a limit |

## Window

| Id | Scenario | Steps | Expected |
|---|---|---|---|
| W1 | First start with a game open | Open a game from Steam, then netlane | The game is selected. Live shows the ping |
| W2 | Start without a game | Open netlane | "Choose a game" at the top right, "Waiting for your game", and the internet connection. Servers and Optimize ask for a game, Test checks the internet. When a game opens, netlane moves on to it |
| W3 | Keep a game | Pick a program from the list, "Add game", close and open netlane | It is under "Your games" and still selected |
| W4 | Remove a game | "Remove game" | Gone from the list, still being measured |
| W5 | Find the nearest server | Servers, "Find nearest server", "Watch server" | List sorted by ping. Live measures the chosen server |
| W6 | Game without server list | Pick such a game, open Servers | Says that there is none, and what to do instead |
| W7 | Run a test twice | Test, "Start test", then "Start test again" | A verdict, then a comparison with the first run |
| W8 | Cancel a test | "Start test", "Cancel test" | Back to the start. Live measures again |
| W9 | Game mode | Optimize, switch on "Pause Wi-Fi searches while you play", open and close the game | "Ready", then "Active" on Wi-Fi or "Not needed" without Wi-Fi, then "Ready" |
| W10 | Find uploading programs | Optimize, "Find uploading programs" with OneDrive or Steam open | They are added with a limit of 2 Mbit/s |
| W11 | Apply and undo | Optimize, "Apply changes", allow it, restart Windows, "Undo changes" | "Your game has priority" with the list of changes, then the form again. `Get-NetQosPolicy` shows no `netlane-` entry afterwards |
| W12 | Refuse the administrator question | "Apply changes", then "No" | It says that the changes weren't applied and that the settings are as before |
| W13 | Return from a watched server | After W5, "Use automatic server" | The address is gone. Live follows the game again |
| W14 | Temperature and power | PC, with a card of each brand | Name, temperature, power and fan, as far as the driver tells them, and the same temperature as in Task Manager |
| W15 | Lower the power limit and undo it | PC, choose a value, "Lower power", allow it, then "Restore normal power" | The limit is shown as active, power falls under load, then the slider returns and the limit is as before |
| W16 | Card refuses the limit | W15 with automatic tuning on in AMD Software | Says to change that first. Nothing stays applied |
| W17 | Programs that use the card | GPU, with a game and a browser playing a video open. "Close", then "Close all its windows" for the browser | Numbers close to those in Task Manager. No button for the game. Only the browser closes |
| W18 | Start again after watching a server | W5, wait 30 s, close and open netlane, then enter the game world | Path of Exile 2: the address is gone, and Live shows the game's own server a few seconds after entering. Games that hide their server: the address is still set |
| W19 | Close to the icon | Close the window with a game open. Click the icon, close again, start netlane a second time, then right-click the icon and choose "Quit Netlane" | The first time, a message says where netlane went. The icon and the second start open the same window. After that, no netlane is left in Task Manager |
| W20 | Alert about lag | W19 with the window closed. Start a big upload or download that causes spikes | A message with the right cause, or only the sound in a full-screen game. Not again within five minutes |
| W21 | Alert about heat | The same with the graphics card at 95 °C or more | A message after about 30 seconds |
| W22 | Switch it off | Settings, switch off "Keep running when the window is closed", close | netlane is gone |
| W23 | Look back at a game | Play for more than two minutes with the window closed, close the game, then open History | A message says how long, the ping, and how often it lagged and why. History shows the same with the time and the graphics card |
| W24 | Quit netlane during a game | Play for more than two minutes, quit netlane, start it again | The game up to then is in History |
| W25 | Start another game | With netlane beside the clock, start a game, then a second one, and close the first. Then pick a game by hand that is not open | netlane follows the first, stays with it while it is open, and moves on to the second. The game picked by hand stays |
| W26 | Notice a VPN | In a match, turn a VPN on, wait 10 s, look at Live, run a test, turn it off and test again | Live names the VPN and drops the notice after it is off. The second test says which is better |
| W27 | Install | Run the setup, sign out and in | netlane is in the Start menu and under "Installed apps". After signing in, only its icon appears |
| W28 | Update | Run a newer setup while netlane is running | netlane closes by itself and is replaced. Games and history are still there |
| W29 | Uninstall | With a power limit or priority active, uninstall under "Installed apps" | Windows asks for permission once, the changes are undone, and nothing starts with Windows any more. Games and history stay |
| W30 | Welcome | Open netlane with and without a game open, and once after "Don't show this again on next startup" was switched on. Then switch "Show the welcome page" on again in the settings | It looks for the game, the connection and the card one after the other, then says what to do next. Enter or the button goes on. Not shown, the last page opens. Switched on again, it is back |
| W31 | Close what uses the card | PC, close one program without and one with unsaved work | Game on top, then open programs, background and Windows. The first is reported as closed, the second as still open because it asks something. Games have no Close |
| W32 | Feedback | Provoke an error, for example a damaged game list. Click "Feedback", write some words and send. Also send an idea and an opinion | The browser opens a new issue with title, words and, only for a problem, the report. It names version, system, game, measurements, card, changes and the error, and no address and no user name. An idea needs some words |
| W33 | Update from the window | Switch off "Start with Windows", then click "Update to version ..." in an older installed version, once with a damaged download | The damaged one is refused and nothing changes. The good one is installed, and netlane opens again by itself with the new version. "Start with Windows" is still off |
| W34 | No release to see | Click "Check for updates" while GitHub shows no release | A message says that none was found, and where to look |
| W35 | Free the PC | PC, with a game, a browser and others open. Tick two, one of them with unsaved work, and close them | The game is on top and cannot be selected. One is closed, the other is reported as still open. A line says how much memory is free again. The figures match Task Manager roughly |
| W36 | Lower the ping | Optimize, before and after a search under Servers, with a VPN and with OneDrive open | What needs attention is on top with a button to the right page, and becomes green once it is done |
| W37 | netlane is modest | Close the window, play, and look at netlane in Task Manager | Close to 0% of the processor |
| W38 | Close the same again | Close two programs for a game on the PC page. Quit the game, open the programs and the game again. Switch one off in the question and close the other. Repeat with only the icon | netlane asks once. The program that was switched off is not asked about again. With only the icon, a message beside the clock asks, and a click opens netlane. Also after a restart of netlane |
| W39 | Install on Linux | Unpack the file, run `./install.sh` twice, open the window, then `./install.sh --remove` | netlane is in the list of programs. The second run updates. Afterwards the programs are gone, games and history stay |
| W40 | Windows that is too old | Run the setup on Windows 8.1 or older | It says that Windows 10 is needed, and installs nothing |
| W41 | Terms in the setup | Open the setup on a PC without netlane, and open it again afterwards | The first time it shows the terms and needs "I Agree". The second time it starts with the choices |
| W42 | How it goes on the icon | Look at the icon and hold the mouse over it: without a game, in a game, after one lag, after several, and after the game is closed | No sign, green dot, yellow triangle, red square, no sign. The text says the same in words, with the place that causes the lag |
| W43 | When it lags | Play on several days at different hours, then open History | A bar for each hour in which you played. The sentence above names the worst hours and what to do, or says that the time makes no difference |
| W44 | Wide window | Open Optimize, PC and History in a maximised window, then make it narrow. Scroll down, restart netlane | Two columns on the wide window, one on the narrow one. After the restart, every page starts at its top |
| W45 | A chat is no game | Open the chat window of Steam beside a game, try to add it to your games, and start with a list in which it was saved by an old version | It can't be added, and an old entry is not shown. It is listed under "Open programs" and can be selected. netlane does not switch to it, and it does not appear in the history |
| W46 | About | Click "About" at the bottom | The creator, everybody in `CONTRIBUTORS.md`, and the terms. The button opens the page on GitHub |
| W47 | Both languages | Start netlane on a PC in Bahasa Indonesia, or switch at the bottom. Open every page, Feedback, About and the menu of the icon. Restart netlane | Every text changes and fits, the line about the server within seconds. The choice stays after the restart |
| W48 | Delete from the history | History, "Delete game" in a line, "Cancel", then again and confirm. Then "Delete history" | It asks each time and says that it can't be undone. Only the confirmed game is gone, then all |
| W49 | A release without setup | Let GitHub show a newer version without `netlane-setup-x64.exe`, click "Check for updates" | It says which version is available, and that its setup isn't ready yet |
| W50 | Overlay | Settings, Overlay, switch on the overlay, change values, corner and size. Start a game in borderless mode, minimize netlane, then close it to the icon. Click and type where the overlay is, switch to another program and back | A preview changes at once. Above the game, the overlay stays visible and shows the chosen values. Clicks and keys reach the game, and it never loses the focus. It stays above other programs while the game is open, or hides there with "Only while the game is in front", and is gone after the game is closed |
| W51 | Look of the overlay | Settings, Overlay, "Change its look": change position, layout, text size, transparency, both colors, and the switch for green, yellow and red. Choose two similar colors. Then "Reset appearance" | The preview follows at once. At 100% transparency, only text with a shadow is left. Similar colors give a warning. Reset keeps what is shown and when |
| W52 | Movement | Open every page, search for servers, run a test, click buttons. Then switch off "Animation effects" in Windows, start netlane again and repeat | Pages slide in, placeholders and a heartbeat line show that netlane works, clicks are answered with a wave. With the switch off, everything appears at once |
| W53 | Install with winget | On a PC without netlane, run the commands in `docs/maintaining.md` | The files are valid. netlane is installed without a question or a warning, starts from the Start menu, and can be uninstalled the same way. Games and history stay |
| W54 | Names of programs | Open a browser with a page, a chat, and a program without details in its file. Look at PC and at the list of games | The names of the programs, and nowhere the title of the page or the chat. A game from a store has the title of its window |
| W55 | Overlay from the menu | Right-click the icon, "Show overlay", without a game. Open the menu again, then open a game. Switch it off the same way | A message says that it is on, the menu has a tick, the overlay appears with the game, and it is gone after switching it off |
| W56 | Notice before the first use | Start with new settings, and after a silent update. Press Enter, open the terms, change the language, close the window with X, start again, agree, start once more | Enter does not agree. X and "Quit Netlane" end the program. After agreeing, it does not come back until the terms change |
| W57 | Damaged list of games | Put a wrong character into `games.toml` and start the window | It opens with the built-in games and offers a new list, see W66 |
| W58 | Crash | In a test build, make the window read past the end of a list | A message says what to do. The report has the time, the version and the place in the code |
| W59 | Many starts | Start the window 16 times in a row, each time with new settings | A window appears each time. Count visible windows: one that hangs exists too |
| W60 | Size after minimizing | Minimize the window for a minute, quit with the icon, open it again | The window has the size it had before |
| W61 | Last 7 days | Open History with games from both weeks, from one, and without any | Hours and lag of the week. The comparison only appears if both weeks have an hour of play |
| W62 | Report for the provider | History, "Save report". Print the page | It opens in the browser, names no game and no address, and has the same numbers as History |
| W63 | Tests are kept | Run a test, restart netlane, run it again with a VPN or without | Both are in the list, and the result says what changed since the first one. "Delete tests" asks first |
| W64 | Almost full memory | Play while more than 93% of the memory is in use for half a minute | One message, and the next one after 45 minutes at the earliest |
| W65 | Text size | Settings, Appearance, "Very large", in a small window. Restart netlane | Everything is larger, the window grows if needed, and both stay after the restart |
| W66 | New list of games | Damage `games.toml`, start the window, "Start new list", add a game | The old list is kept beside it as `games-damaged-1.toml`, and the game can be added |
| W67 | Tour | Start with new settings, "Start tour". Go through it with the buttons, then with Enter and the arrow keys. End it in the middle. Start it again at the bottom | Each step points at its place and opens its page. Nothing behind it can be clicked. The offer does not come back, and is not made while it lags |
| W68 | Preview of the overlay | Switch the overlay on, leave its settings open, quit and start netlane. Then "Show preview", change a color, open another page, start a game | No overlay after the start. It appears after the click or the change, goes away with the page, and comes back with the game |
| W69 | Check before a game | Test, "Check my PC". Start a large download and check again | A line for each part, with what to do first. The download is named |
| W70 | Settings for a game | Choose a game, close a program under PC, set a power limit, switch on "Only for ..." and change the overlay. Close the game and start it again, then another one | The program and the limit are offered, the overlay is its own, and the other game has the usual one. All three are listed under Optimize |
| W71 | Permission for FPS | Settings, Overlay, "Allow FPS", allow it, sign in again. Later "Remove permission" | "Almost done" before the sign-in, a switch after it. `net localgroup "Performance Log Users"` shows the user, and no longer after removing |
| W72 | FPS | Choose FPS and stutters for the overlay, play for a few minutes, close the game | The overlay shows about the same as the counter of the game. History has the average, the slowest moments and stutters |
| W73 | FPS with Vulkan | Run `netlane fps --details` while a game with Vulkan is open | FPS like the counter of the game. If not, the list of events tells what to count |
| W74 | Fonts | Settings, Appearance, choose each font in the smallest window, then restart. Choose another one for the overlay and look at it above a game | Every name is written in its own font, nothing overlaps, and the choice stays |
| W75 | Optional programs in the setup | Install with both selected, update, run the setup again without one of them, then uninstall. Have one open during an update | Only selected programs and their entries are there, an update keeps them, and an open one is closed first. Netlane has a tab "Extras" that opens them, and no such tab without them |
| W76 | Screen Mirroring | Open it without a phone, then with one by cable and over Wi-Fi. Update and uninstall while it is open | It says what is missing, shows the phone in a window, and has the language and font of Netlane. Nothing has to be installed on Windows. After an update or uninstalling, no `adb.exe` runs |
| W77 | Livestream | Open a game, select "Test without streaming", then stream to an unlisted stream, close the window during it | The test succeeds, the stream shows the game with its sound and nothing else, and closing asks first |
| W78 | Settings | Click the gear at the top right, open each section, point at a question mark, change the language. Also in the smallest window and with the keyboard | Each section fits without much scrolling, every explanation appears, and the gear stays beside the game menu |
| W79 | iPhone | Select "Screen Mirroring" in the setup with one click. Open it, iPhone, "Show iPhone", select "Netlane" on the iPhone, play a video, stop. Update while it runs, then remove only scrcpy | Both parts are selected at once. The page says when the iPhone is connected, and waits again when it disconnects. The window is called "Netlane iPhone" and fits on the screen. Picture and sound appear, and no `uxplay.exe` runs after stopping, closing or updating. With one part left, only its page is there |

W9 to W12, W14 to W17, W19 to W22, W27 to W29, W31, W33, W35, W37, W38, W40 to W42, W50, W51, W55, W64, W68 and W71 to W73 need Windows. W11 changes the machine until it is undone.

### Livestream without a game

Wine cannot record windows. In a debug build, `FAKE_GAME=1` gives `netlane-livestream` a made-up picture, so that the encoder, the connection and the window can be tried with Wine 12. Receive the stream with `ffmpeg -listen 1 -i rtmp://127.0.0.1:19350/live/key -c copy out.flv`, and choose "Other" with the address `rtmp://127.0.0.1:19350/live`. Not covered by this: the picture of a real window, its scaling, an encoder on a graphics card, and the sound of a game.

## Results

Version 0.3.0, 2026-12-29. Linux in a container, and the Windows GNU build under Wine 9.0. Games were stand-in programs. The container blocks pings to the internet. Real Windows was run by the owner on 2026-12-31 with the packaged zip and Path of Exile 2 selected.

| Id | Linux | Wine | Real Windows |
|---|---|---|---|
| C1 to C6, C8 to C10 | Passed | Passed | Not run |
| C7 | Windows only | Passed | Not run |
| W1, W3, W4, W6 | Passed | Not run | Not run |
| W2 | Passed with version 0.19.0 | Passed with version 0.19.0, also with a game that opened later | Not run |
| W5 | Passed with local addresses in place of the real servers | Not run | Singapore chosen and measured at 4 ms. The sorted list itself was not recorded |
| W7 | Passed | Not run | First run gave a verdict, 0.0% lost over 120 samples. Second run not recorded |
| W8 | Passed | Not run | Not run |
| W9 | Windows only | Passed for "Ready" and "Not needed". Wine has no Wi-Fi, so "Active" was not seen | Not run |
| W10 | Windows only | Passed | Not run |
| W11 | Windows only | Not possible, Wine has no QoS policies | Applied for Path of Exile 2, "Your game has priority" with all changes listed. The owner reports that undo works. The restart and `Get-NetQosPolicy` were not reported. Applied and undone again with version 0.19.0 |
| W12 | Windows only | Not possible, Wine has no administrator question | Not run |
| G1 to G6, G9 | Windows only | Passed with version 0.5.0 | Not run, W14 to W17 instead |
| G7 | Windows only | Passed with version 0.4.0 | Not run, W17 instead |
| G8 | Windows only | Failed with 0.4.0, passed with 0.4.1 | Not run, W15 instead |
| W13 | Passed with version 0.3.1 and local addresses | Not run | Not run |
| W14 | Windows only | Passed with the stand-in | All values read on a Radeon RX 7600 XT with driver 32.0.31041.1004, through `netlane gpu`. Not compared with AMD Software. NVIDIA and Intel cards not run |
| W15 | Windows only | Passed with the stand-in | 0.4.0 applied -6%, the lowest the card allows, and the owner reports that undo works. With 0.16.0, the limit of -6% is shown as active |
| W16 | Windows only | Passed on the command line with the stand-in | Not run |
| W17 | Windows only | Passed with stand-in counters and programs | Listed through `netlane gpu` with Path of Exile 2 open, at 52%. Not compared with Task Manager, closing not run |
| W18 | Passed with version 0.4.2, local addresses and a log file written by hand | Not run | Passed with version 0.4.2 and Path of Exile 2: the watched address was gone, and Live followed the game's server at 3 ms |
| W19 | Windows only | Passed with version 0.5.0 on a Wine desktop with a taskbar | Passed with version 0.5.0: icon and menu seen. The owner reports that the trial message, opening and "Quit" work. The second start was not reported |
| W22 | Windows only | Passed with version 0.5.0 on a Wine desktop with a taskbar | Not run |
| W20 | Windows only | Passed with version 0.5.0 and made-up pings, window closed | Not run |
| W30 | Passed with version 0.15.0 | Passed with version 0.10.0 | Not run |
| W31 | Windows only | Passed with version 0.10.0 and made-up usage | Not run |
| W32 | Passed with version 0.16.0 up to the address that the browser gets. Sending on GitHub not run | Report passed with version 0.11.0 | Not run |
| W33 | Windows only | Passed with version 0.11.0, with a local stand-in for GitHub | Not run |
| W34 | Passed with version 0.11.0 | Not run | Not run |
| W35 | List passed with version 0.12.0. Closing is Windows only | Passed with version 0.12.0 and made-up usage of the card. 1.8 GB became free | List seen with version 0.16.0 next to Path of Exile 2: game on top, figures plausible. Closing was not reported |
| W36 | Passed with version 0.12.0, without a VPN and OneDrive | Passed with version 0.12.0, the same | Not run |
| W37 | Windows only | Not conclusive: an empty window of the same toolkit needs as much under Wine | 2% of the processor and 74 MB with its window open, version 0.16.0. As an icon not reported |
| W38 | Windows only | Passed with version 0.13.0. Wine does not pass on a click on the message | Not run |
| W39 | Passed with version 0.13.0, see below | Linux only | Linux only |
| W40 | Windows only | Passed with version 0.13.0, with Wine as Windows 7 and 8.1 | Not run |
| W41 | Windows only | Passed with version 0.14.0 | Not run |
| W42 | Windows only | Passed with version 0.15.0 and real lost pings | Not run |
| W43 | Passed with version 0.16.0 and made-up games | Not run | Not run |
| W44 | Passed with version 0.16.0 | Passed with version 0.16.0 | Passed for the two columns with version 0.16.0 at 1920 pixels. The restart was not reported |
| W45 | Tests only | Passed with version 0.16.0, adding only in tests | Failed with a chat that was saved as a game before: it stayed selected next to Path of Exile 2. Fixed, and passed under Wine with the same list. Not run again |
| W46 | Passed with version 0.16.0 | Not run | Not run |
| W47 | Passed with version 0.16.0 | Window, setup and update passed with version 0.16.0. The menu of the icon not looked at | Not run |
| W48 | Passed with version 0.16.0 for one game. The whole history not run | Not run | Not run |
| W49 | Not run | Not run | Not run |
| W50 | Windows only | Passed with version 0.17.1 and a stand-in game that writes down every loss of focus: there was none. Wine draws a new window above the overlay, although its own list has the overlay on top. Exclusive full screen not possible | Passed with version 0.18.0: the owner reports that the overlay stays above Path of Exile 2 after netlane is closed to its icon. With 0.17.0, it was gone then. Clicks, switching programs and exclusive full screen were not reported |
| W51 | Windows only | Passed with version 0.18.0. Wine shows a half transparent background as solid, so that was only checked in tests | Not run |
| W52 | Passed with version 0.18.0, except the switch, which exists only on Windows | Seen with version 0.18.0. The switch not run | Not run |
| W53 | Files checked against the format of Microsoft | Installing without a window passed, as in W28. winget itself does not exist there | Files valid, downloaded, checksum right and "Successfully installed" with version 0.18.0, without a question in the terminal. The first start and uninstalling with winget were not reported |
| W54 | Programs have their file name, as before | Passed with version 0.19.0 and programs that have details in three languages, useless details, or none | The owner reports that it works, with version 0.19.0 |
| W55 | Windows only | Passed with version 0.19.0 | The owner reports that it works, with version 0.19.0 |
| W56 | Passed with version 0.19.0 | Passed with version 0.19.0, also after a silent update from 0.18.0 | The owner reports that it works, with version 0.19.0. The silent update not run |
| W57 | Passed with version 0.19.0 | Passed with version 0.19.0 | Not run |
| W58 | Not run | Passed with version 0.19.0 | Not run |
| W59 | Not run | Passed with version 0.19.0, 32 of 32. Without the fix 11 of 16 | Not run |
| W60 | Not run | Passed with the fix. Without it, the size zero was saved, and a start with that size gave a window of 72 x 98 | A tiny window in the first build of version 0.19.0. With the fix, the owner reports the normal size, also after minimizing |
| W61 | Passed with version 0.20.0 and made-up games | Passed with version 0.20.0 and made-up games | The owner reports that it works, with version 0.20.0 |
| W62 | Passed with version 0.20.0, page looked at in Chromium. Not printed | Saving passed with version 0.20.0. There is no browser there | The owner reports that it works, with version 0.20.0 |
| W63 | Passed with version 0.20.0 against an address of this PC, with a restart between the tests. With a VPN only tested in src/trials.rs | Not run | The owner reports that it works, with version 0.20.0. Whether with a VPN was not reported |
| W64 | Windows only | Passed with version 0.20.0 and a test build with a lower limit. The times are tested in src/alerts.rs | Not run |
| W65 | Passed with version 0.20.0 | Passed with version 0.20.0 | The owner reports that it works, with version 0.20.0 |
| W66 | Passed with version 0.20.0, adding a game is tested in src/profile.rs | Not run | Not run |
| W67 | Passed with version 0.20.0 in both languages | Not run | The owner reports that it works, with version 0.20.0 |
| W68 | Windows only | Passed with version 0.20.0. Changing a color not run | In the first build of 0.20.0, the overlay appeared by itself after the setup. The owner reports that the fix works |
| W69 | Passed with version 0.21.0, without a download | Passed with version 0.21.0, without a download | The owner reports that it works, with version 0.21.0 |
| W70 | Not run | Offers and setting the limit passed with version 0.21.0 and the stand-in for a card. The overlay of its own appeared while the usual one was off. Changing to another game not run | The owner reports that it works, with version 0.21.0 |
| W71 | Windows only | The page passed with version 0.21.0. Wine cannot change groups | Allowing works with version 0.21.0: `netlane fps` read pictures in a PowerShell of the user. Removing not run |
| W72 | Windows only | Passed with version 0.21.0 and made-up pictures. Wine does not report real ones | Read by the command line with version 0.21.0: 29 FPS without stutter, while the game was behind PowerShell. Then the overlay stayed at 29, see Q15 in `qa.md`. With the fix, the owner reports that it follows the game. History not reported |
| W73 | Windows only | Not possible | `--details` with version 0.21.0: event 42 of DXGI and event 184 of the graphics kernel came 219 times each, so both count pictures. That game used DXGI. One that does not was not tried |
| W74 | Passed with version 0.21.0 | The overlay passed with version 0.21.0 and all fonts | The owner reports that it works, with version 0.21.0 |
| W75 | `install.sh --mirror` passed with version 0.22.0 | Passed with version 0.22.0 | Not run |
| W76 | The advice without a phone passed with version 0.22.0. A phone not possible here | Without a phone, with an update and uninstalling, passed with version 0.22.0 and Wine 12 | Not run |
| W77 | `cargo test --test stream -- --ignored` passed: ffmpeg gets every picture and sound | With Wine 12 and `FAKE_GAME`, a stream to ffmpeg passed. Wine cannot record windows and has no encoder for sound | The owner reports that "Test without streaming" works with a game, with version 0.22.0. A stream to a service not reported |
| W78 | Passed with version 0.22.0 | Passed with version 0.22.0 | Not run |
| W79 | With UxPlay 1.68 from Ubuntu, passed with version 0.22.0 up to the PC being announced in the network | Passed with version 0.22.0 and Wine 12 up to the PC being announced in the network. H.264 is decoded, but Wine cannot show the window. An iPhone and its sound not possible here | The owner reports that the picture of an iPhone appears, with version 0.22.0 on Windows 11. Sound, and the page for a connected iPhone, not reported |
| W27 | Windows only | Passed with version 0.9.0. Signing in was replaced by a start with `--background` | The owner reports that the setup of version 0.12.0 works. The start after signing in was not reported |
| W28, W29 | Windows only | Passed with version 0.9.0 | Not run |
| W26 | Passed with version 0.8.0 and a real tunnel in a network of its own, with a simulated VPN server at its end | No VPN there. None is reported | Not run |
| W25 | Passed with version 0.7.0 | Passed with version 0.7.0, window closed. Picking by hand not run | Not run |
| W23, W24 | Not run | Passed with version 0.6.0, made-up pings and a build that accepts short games | W23: three games were in the history of version 0.15.0, with time, ping, lag and temperature. The message after the game was not reported |
| W21 | Windows only | Passed with version 0.5.0 and `FAKE_ADLX=hot`, window closed | Not run |

Under Wine, ending a program by force in the middle of a ping can block every start after it, until Wine itself is restarted. This happens with every version and is no fault of netlane. Close it with "Quit Netlane" in tests.

In W3 the game was still open at the second start, so the selection may come from detection and not from the saved choice.

Open before a public release: C1 to C7 and the other window scenarios on real Windows, W9 on Wi-Fi. The owner's PC is on cable.

## Linux distributions

W39 and the command line (`--version`, `add`, `apps`, `report`, `diagnose`), run with version 0.13.0 in containers with the libraries of each system. The window was drawn by the processor, on a virtual X11 screen. Wayland and real graphics cards were not tried.

| System | GLIBC | Command line, install, update, remove | Window |
|---|---|---|---|
| CentOS 7 | 2.17 | Passed | Not run |
| Debian 9 | 2.24 | Passed | Passed |
| Ubuntu 18.04 | 2.27 | Passed | Passed |
| Ubuntu 20.04 | 2.31 | Installing passed | Passed |
| Debian 12 | 2.36 | Installing passed | Passed |
| openSUSE Leap 15.6 | 2.38 | Passed | Not run |
| Ubuntu 24.04 | 2.39 | Passed | Passed |
| Fedora 41 | 2.40 | Installing passed | Passed |
| Arch | 2.44 | Passed | Not run |
