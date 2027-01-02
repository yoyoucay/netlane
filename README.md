# Netlane

Netlane is a desktop application for Windows and Linux that finds the cause of lag in online games, helps to lower the ping, and frees up system resources while you play. It is written in Rust, has a graphical interface and a command line, and is open source under the Apache License 2.0.

![The PC page with the programs that use the most resources](docs/images/pc.png)

*Example values.*

## Features

- **Lag diagnosis.** A test of about 35 seconds shows whether the lag comes from your home network, your internet connection or the game server, and what to do about it.
- **Lower ping.** Recommendations for your connection: the nearest server, cable or Wi-Fi, VPN, and programs that upload while you play.
- **Resource overview.** Shows which programs use the processor, memory and graphics card, and closes the ones you select.
- **In-game overlay.** Shows the values you choose, such as ping, lag, temperature and use of the graphics card, in a corner of the game. Position, layout, size, colors and transparency are adjustable.
- **Monitoring.** Runs as an icon beside the clock, and sends a message when the game lags or the graphics card gets hot.
- **FPS and stutter.** Reads from Windows how smoothly your game runs, and says whether your PC or your connection caused a bad moment. Windows only.
- **Check before you play.** Looks at ping, VPN, Wi-Fi, downloads, memory, disk, battery and the age of your graphics driver in a few seconds.
- **Settings for each game.** Remembers programs to close, a power limit and an overlay for every game.
- **History.** Records each game with its ping and lag, compares the last seven days with the week before, and shows at which hours your games lag most.
- **Report for your provider.** Saves a page about the last 30 days that you can print or send. It names no games and no addresses.
- **Optional programs.** Screen Mirroring shows your Android phone or iPhone on the PC. Livestream sends your game to YouTube or Twitch (Windows only). The setup installs them only if you select them.
- **Reversible changes.** Every change to system settings is logged and can be undone.

Netlane is available in English and Bahasa Indonesia.

## Supported games

Netlane measures the connection and the PC, not the game, so it works with any online game.

| | Any game | Games with a server list |
|---|---|---|
| Lag diagnosis and live ping | Yes | Yes |
| Resource overview, overlay, monitoring, history | Yes | Yes |
| Network priority for the game | Yes | Yes |
| Nearest server by city | No | Yes |

- **Automatic detection:** games installed through Steam, Epic, Riot, GOG, Xbox, EA and Ubisoft. For any other game, choose its program at the top right and select "Add game".
- **Server lists:** Counter-Strike 2, Dota 2, Deadlock, Team Fortress 2, Fortnite and Path of Exile 2. [More can be added](CONTRIBUTING.md).
- **Ping:** some games, often shooters, do not show the operating system which server you play on. Netlane then measures your internet connection, unless you enter the address of the server.

## Installation

### Windows

1. Download `netlane-setup-x64.exe` from the [releases](https://github.com/yoyoucay/netlane/releases) and run it. It does not need administrator rights. Select "Screen Mirroring" or "Livestream" there if you want them, and run the setup again to add or remove them later. They are then in the Start menu and on the page "Extras".
2. The program is not signed yet, so Windows may show a warning. Choose "More info", then "Run anyway".
3. Start your game, then Netlane. It finds most games by itself; otherwise, choose yours at the top right. A short tour shows what each page is for.

Netlane checks for a new version once a day and installs it when you select "Update to version ..." at the bottom of the window. To uninstall, use "Installed apps" in the Windows settings. The uninstaller first undoes all changes that Netlane has made.

A version without setup is in `netlane-windows-x64.zip`.

### Linux

1. Download `netlane-linux-x64.tar.gz` from the [releases](https://github.com/yoyoucay/netlane/releases) and unpack it.
2. Run `./install.sh` in the folder `netlane`. It does not need root rights, and tells you if one more step is necessary. With `./install.sh --mirror`, it also installs Screen Mirroring.

To update, repeat this with a newer file. To uninstall, run `./install.sh --remove`.

### System requirements

| System | Support |
|---|---|
| Windows 10 and 11, 64-bit | All features |
| Linux, 64-bit (x86_64), glibc 2.17 or newer | Diagnosis, server search, resource overview and upload limit. Tested on Ubuntu 18.04 to 24.04, Debian 9 and 12, Fedora 41, CentOS 7, openSUSE 15.6 and Arch |
| Windows 11 on ARM, Steam Deck in desktop mode | Expected to work, not tested |
| Windows 8.1 and older, 32-bit Windows, Linux on ARM, macOS | Not supported |

Closing programs, the overlay, the icon beside the clock, messages and the values of the graphics card are available on Windows only.

## Usage

| Page | Purpose |
|---|---|
| Live | Ping, and the part of the route that causes the lag |
| Servers | The nearest server, for games with a server list |
| Test | The cause of the lag, compared with your earlier tests. Run it during a match. Also a quick check before you play |
| Optimize | Recommendations, network priority, and your settings for each game |
| PC | Resource use, closing programs, and cooling the graphics card |
| History | Results of past games, lag by time of day, and a report for your internet provider |
| Extras | Opens Screen Mirroring and Livestream, if they are installed |
| Settings (gear) | Messages, overlay, FPS, language, text size, font, and start with Windows |

![The History page with lag by time of day](docs/images/history.png)

*Example values.*

The command line and all options are described in the [reference](docs/reference.md).

## Troubleshooting

Run the test while the game lags.

| Result | What to do |
|---|---|
| The lag comes from your home network | Use a network cable, or move closer to your router |
| The lag comes from your internet connection | Pause downloads on all devices. If the lag continues, send the report to your internet provider |
| The lag comes from the game server or the route to it | Choose another server in the game |
| Uploads cause lag in your game | Limit them on the Optimize page |
| Your ping is always high | Open Servers, find the nearest one and choose it in the game |
| Your connection looks good | Check the PC page and the graphics settings of the game |

To report a problem or suggest an idea, select "Feedback" at the bottom right of the window. It opens a GitHub issue with a technical report that you can read before you send it. The report contains the names of your games and programs, but no user name and no network addresses. Issues are public; for private messages, use the e-mail address shown there.

## Security and privacy

- **Anti-cheat:** Netlane does not read or change the memory or network data of a game, and adds no code to it. For Path of Exile 2, it reads the log file to find the server, and can change the network mode in the settings file if you select it. The overlay is a separate window above the game. It has not been tested with every anti-cheat system, and is off until you switch it on.
- **Closing programs:** Netlane asks a program to close, as its X button does, and never ends it by force. Games are never offered for closing.
- **Data:** history and settings stay on your PC. Netlane sends pings to the game server or to 1.1.1.1, uses Cloudflare for the optional download and upload test, and asks GitHub for new versions. The daily check can be switched off.
- **Livestream:** records only the window of your game, through the recording function of Windows, and sends it to the service you choose after you confirm. Windows keeps the stream key encrypted if you let it. Streaming with every anti-cheat system has not been tested.
- **Screen Mirroring:** uses two programs by others, which the setup for Windows brings along as separate files with their own licenses. [scrcpy](https://github.com/Genymobile/scrcpy) shows Android phones and needs "USB debugging" on the phone; switch that off again when you no longer need it. [UxPlay](https://github.com/FDH2/UxPlay) shows iPhones and is under the GPL 3; its source code is in the folder `uxplay`. Its makers write that the legal status of the part that decodes Apple's stream is unclear. While "Show iPhone" runs, any Apple device in your network can show its screen on your PC.
- **Limits:** Netlane has no servers of its own, so it cannot shorten the route to a distant server.

To report a security problem, see [SECURITY.md](SECURITY.md).

## Development

Requires Rust 1.92 or newer, and the MSVC C++ build tools on Windows.

```
cargo build --release                          # window and command line
cargo build --release --no-default-features    # command line only
./init.sh                                      # format, lint and tests; on Windows in Git Bash
```

`tools/package-windows.sh` and `tools/package-linux.sh` build the release files on Linux.

| Document | Content |
|---|---|
| [Architecture](docs/architecture.md) | Structure of the code and how it works |
| [Reference](docs/reference.md) | Command line, configuration and limits |
| [Tests](docs/testing.md) | End-to-end scenarios and their results |
| [QA review](docs/qa.md) | What was checked, known issues and ideas |
| [Decisions](docs/decisions.md) | What was decided, when and why |
| [Roadmap](docs/roadmap.md) | Planned work and ideas |
| [Maintenance](docs/maintaining.md) | Reviews, access and releases |

Contributions are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) describes the process, [AGENTS.md](AGENTS.md) the rules for the code, and [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) how we work together.

## Disclaimer

Netlane is made to find the cause of lag, to lower the ping and to free up the PC while you play, and for nothing else. It is not a cheat and does not change games.

It is free and open source, and comes without any guarantee. You use it at your own risk, and you are responsible for following the rules of your games. As far as the law allows, the author and the contributors are not liable for damage, lost data or blocked game accounts. Netlane shows this before the first use. Details are in the [terms of use](TERMS.txt).

## License

Licensed under the [Apache License 2.0](LICENSE). You may use, change and distribute Netlane, including in commercial products. If you distribute it or a modified version:

- include the license and the [NOTICE](NOTICE) file
- state which files you changed
- use a different name for a modified version

[TERMS.txt](TERMS.txt) summarizes the terms of use. The typefaces are [Plus Jakarta Sans](https://github.com/tokotype/PlusJakartaSans), [Inter](https://github.com/rsms/inter), Atkinson Hyperlegible, [Exo 2](https://github.com/googlefonts/Exo-2.0), Rajdhani and [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), under the SIL Open Font License 1.1, see `assets/OFL.txt`. Licenses of the libraries are in `THIRD-PARTY.txt` in each release. The agent skill in `.claude/skills/harness-creator` is by WalkingLabs, under the MIT license.

## Author

**Arif Febriana**, Software Engineer  
[github.com/yoyoucay](https://github.com/yoyoucay)

All contributors are listed in [CONTRIBUTORS.md](CONTRIBUTORS.md).
