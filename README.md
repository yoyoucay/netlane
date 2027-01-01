# netlane

**Less lag, a lower ping, and more of your PC for your game.** For Windows and Linux. Free to use and change.

Created by **Arif Febriana**.

![The PC page: what slows this PC down](docs/images/pc.png)

*Example values.*

## What it does for you

- **Finds out why it lags.** A test of 35 seconds tells you whether it is your home network, your internet or the game server, and what to do.
- **Lowers your ping.** A short list says what you can improve: the nearest server, cable or Wi-Fi, VPN, and programs that upload while you play.
- **Frees your PC.** See which programs take processor, memory and graphics card, tick what you do not need, and close it all with one click. netlane then tells you how much memory is free again. The next time you start the same game, it asks whether to close the same programs.
- **Watches while you play.** It waits as a small icon beside the clock. A green dot, a yellow triangle or a red square on it shows at a glance how your game goes, and netlane tells you when it lags and why, or when your graphics card gets hot.
- **Works with any game.** It recognises games from Steam, Epic, Riot, GOG, Xbox, EA and Ubisoft by itself. Any other program can be added.

It is safe for games with anti-cheat: netlane never reads or changes a game, its memory or its data. Everything it changes in Windows can be undone with one click.

## Install

### Windows

1. Get `netlane-setup-x64.exe` from the [releases](https://github.com/yoyoucay/netlane/releases), open it and click through. It needs no administrator rights.
2. Windows may warn you, because the program is not signed yet: choose "More info", then "Run anyway".
3. Start your game, then netlane. It greets you and shows what it found.

**Update:** netlane looks once a day and shows "Update to ..." at the bottom when there is a newer version. Click it, and netlane updates itself and opens again. Opening a newer setup does the same. Your games, settings and history stay.

**Remove:** Windows settings, "Installed apps", netlane. It first undoes everything it has changed for your games.

No setup wanted? Unpack `netlane-windows-x64.zip` and open `netlane-gui.exe`.

### Linux

1. Get `netlane-linux-x64.tar.gz` from the [releases](https://github.com/yoyoucay/netlane/releases) and unpack it.
2. Open a terminal in the folder `netlane` and run `./install.sh`. It needs no root rights, and tells you if one more step is necessary.
3. Open netlane from your list of programs.

**Update:** the same with a newer file. **Remove:** `./install.sh --remove`.

### Where it runs

| System | Works |
|---|---|
| Windows 11 and 10, 64-bit | Yes, with everything |
| Windows 11 on ARM | Should work, because Windows translates it. Not tried |
| Windows 8.1, 8, 7 and older, or any 32-bit Windows | No. The tools netlane is built with need Windows 10, and the setup says so |
| Linux, 64-bit (x86_64), from about 2014 on | Yes. Tried: Ubuntu 18.04, 20.04 and 24.04, Debian 9 and 12, Fedora 41, CentOS 7, openSUSE 15.6 and Arch |
| Steam Deck | Should work in desktop mode. Not tried |
| Linux on ARM, macOS | No |

On Linux, netlane finds the cause of lag, the nearest server and the programs that take the most. Closing programs, the icon beside the clock, messages during the game and the figures of the graphics card are only for Windows so far.

## The pages

| Page | What you do there |
|---|---|
| Live | See your ping, and which part of the way causes the lag |
| Servers | Find the server that is nearest to you, for games with a public server list |
| Test | Find out why it lags. Best during a match |
| Optimize | Lower your ping step by step, put your game first, and choose when netlane tells you something |
| PC | See what slows your PC down, close it, and keep your graphics card cool |
| History | How your last games went, and at which hours it lags |

![The welcome after the start](docs/images/welcome.png)

## My game lags. What now?

1. Play until it lags, then open Test and click "Run test".
2. Do what it says.
3. No problem found? Then it is often the PC: open PC and close what you do not need.

| It says | Do this |
|---|---|
| The lag starts in your home | Use a network cable, or go closer to the router |
| The lag comes from your internet | Pause downloads on all devices. If it stays, copy the report and send it to your provider |
| The lag comes from the game server or the way to it | Pick another server in the game |
| Uploads make your game lag | Slow them down on the Optimize page |
| Your connection is fine | Look at the PC page and at the graphics settings of the game |

## Good to know

- Closing a program works like its own X button. With unsaved work, it asks you first. netlane never closes a program by force, and never offers it for games.
- There is no "memory cleaner" in netlane. Such tricks only move programs to the slow disk, and the game stutters when they come back. Closing what you do not need is what helps.
- netlane has no servers of its own, as paid services such as ExitLag do. It cannot make the way to a far server shorter.
- Your data stays on your PC. To measure, netlane sends pings to the game server, or to 1.1.1.1. Downloads and uploads for the longer test go to Cloudflare. Once a day netlane asks GitHub for a newer version. A switch on the Optimize page ends that.

**Something not working? An idea? Or just something to say?** Click "Feedback" at the bottom right of the window and write it in your own language. Your browser opens with everything filled in, and you send it there. You need a free GitHub account, and everybody can read it. For a problem, netlane adds a report: names of games and programs are in it, your user name and network addresses are not.

## Help to make it better

"About" at the bottom of the window names everybody who has helped.

Everybody is welcome, also without writing code: report what does not work, try netlane with your game and your graphics card, or improve a sentence. [CONTRIBUTING.md](CONTRIBUTING.md) shows how to start, and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) how we treat each other. Found a security problem? See [SECURITY.md](SECURITY.md).

## More

- [Nice to have](docs/roadmap.md#5-nice-to-have): ideas for later, and what is planned
- [Reference](docs/reference.md): command line, every option, files and limits
- [Decisions](docs/decisions.md): what was decided, when and why
- [Architecture](docs/architecture.md) and [tests](docs/testing.md): how it works inside, and what was tried
- [AGENTS.md](AGENTS.md): work routine and rules, for people and AI agents
- [For maintainers](docs/maintaining.md): inviting people, reviewing, and publishing a version

### Build it yourself

```
cargo build --release
./init.sh
```

Needs Rust 1.92 or newer, and on Windows the MSVC C++ build tools. `./init.sh` runs every check; on Windows, use Git Bash. Without the window: `cargo build --release --no-default-features`. On Linux, `tools/package-windows.sh` builds the setup and the zip, and `tools/package-linux.sh` the file for Linux. For a release, see [docs/maintaining.md](docs/maintaining.md).

## Licence and terms

Copyright 2026 Arif Febriana. Licensed under the [Apache License 2.0](LICENSE). [TERMS.txt](TERMS.txt) explains in plain words what you may do, what nobody guarantees, and what happens with your data.

You may use, change and share netlane, also in your own products. If you share it or something made from it:

- keep the [NOTICE](NOTICE) file. It names Arif Febriana as the first creator of netlane
- include the licence, and say which files you changed
- give a changed version its own name. "Based on netlane by Arif Febriana" is fine

Contributors keep the rights to their work and are named in [CONTRIBUTORS.md](CONTRIBUTORS.md).

The Overpass typeface is under the SIL Open Font License, see `assets/OFL.txt`. Licences of the libraries inside the programs are in `THIRD-PARTY.txt` next to them, collected by `tools/third-party.py`. The agent skill in `.claude/skills/harness-creator` is by WalkingLabs, under the MIT licence.
