# netlane

Desktop app and CLI that finds where game lag comes from (local network, ISP line, or beyond) and applies reversible OS tuning. Windows 10/11 x64 and Linux. Works with any game: pick it from the list of open programs. Path of Exile 2, Counter-Strike 2, Dota 2, Team Fortress 2, Deadlock and Fortnite come with a server list, and Path of Exile 2 also with automatic server detection.

It reads the process list, window titles, the TCP table and the game's log file. It does not read game memory, inject code, or modify packets.

## Quick start

Get `netlane-setup-x64.exe` from the [releases](https://github.com/yoyoucay/netlane/releases) or build it, see Build below. It installs for your user only, without administrator rights, and updates an older version. If you do not want to install anything, unpack `netlane-windows-x64.zip` anywhere and open `netlane-gui.exe`.

The programs are not signed yet, so Windows may ask before the first start: choose "More info", then "Run anyway".

1. Start your game, then open `netlane-gui.exe`. It selects the game on its own if the game is in your list or was installed by Steam, Epic, Riot, GOG, Xbox, EA or Ubisoft into its usual folder.
2. Wrong or no game? Open the picker at the top right. A game from elsewhere is under "Other open programs". "Add to my games" keeps it for next time.
3. Lag? Run Test during a match. It names the cause and what to do.

When it opens, netlane looks for your game, checks your connection and your graphics card, and says what it found. "Skip" goes straight on, and "Greet me when netlane starts" turns this off. After a start with Windows, only the icon appears.

The pages:

- Live: the road from this PC to the game server. The stretch that causes lag lights up. Follows zone changes.
- Servers: pings the published server locations of your game and names the nearest one, for the games listed above. "Watch" measures one of them until you click "Back to automatic". For Path of Exile 2 it also ends when you close netlane, because netlane finds the real server by itself.
- Test: 35 s check with a verdict, or 55 s including lag while the line is busy.
- Optimize: alerts while you play, game mode, upload limits, Path of Exile 2 network mode, one-click undo.
- GPU: temperature, power and fan of your graphics card, whatever its brand. Below it, how much your game, your open programs and Windows itself use of it, and whether closing something is worth it. AMD Radeon cards can also be set to use less power, with one-click undo. Windows only.
- History: how your last games went: how long, ping, how often it lagged and why, and how hot the graphics card got.

What Optimize does, and when it helps:

| Setting | Helps when | Needs |
|---|---|---|
| Game mode | You play on Wi-Fi and see lag spikes at regular intervals. Windows only, while netlane is open | Nothing |
| Upload limits | Cloud storage, launchers or torrents upload while you play | Administrator rights |
| Game priority (DSCP) | Several devices share the Wi-Fi, or the router honours it | Administrator rights, restart |

netlane does not send your game through servers of its own, as paid services such as ExitLag do. It cannot shorten the route between your ISP and the game server. If the test says "beyond your ISP", choose a nearer server on the Servers page or try such a service.

The same engine as a command line, for scripts and servers:

```
netlane                                   live monitor in the terminal
netlane diagnose                          30 s test with verdict; run it while in a zone
netlane --game cs2 servers                nearest server locations of a game
netlane history                           how your last games went
netlane gpu                               temperature and power of the graphics card
netlane gpu --limit -6 --apply            lower its power limit by 6%
netlane diagnose --load                   also tests lag while the line is busy
```

`--load` transfers at full line speed for about 22 s. At 100 Mbit/s that is roughly 280 MB.

The verdict decides the next step:

| Verdict | Fix |
|---|---|
| The lag starts in your home | Network cable, or better Wi-Fi. No setting helps |
| The lag comes from your internet connection | Turn off other devices, restart the modem, then send the report to the provider |
| The lag comes from the game server or the way to it | Another server in the game, or a VPN with a nearby exit |
| Uploads make your game lag | `netlane tune --cap steam.exe=2 --apply` |
| Downloads make your game lag | Pause downloads, or SQM on the router |
| Your connection is fine | Not your internet. Check the FPS |

## Other games

In the window, use the picker as described above. On the command line:

```
netlane games                             known games, and the programs open now
netlane add cs2.exe "Counter-Strike 2"    add a game to your list
netlane --game counter-strike-2           use it by id
netlane forget counter-strike-2           remove it again
```

Without `--game`, netlane uses the known game that is running, or Path of Exile 2 if there is none. The window and the command line share the list, in `%APPDATA%\netlane\games.toml` or `~/.config/netlane/games.toml`. Removing a game rewrites that file without its comments.

To use a game once without adding it:

```
netlane --process Fallout76.exe
netlane --process dota2.exe monitor --target <server ip>
```

UDP games do not expose their server address to the OS. Without `--target`, netlane measures against 1.1.1.1, which still covers the local network and ISP line. In the window, enter the address under "Server IP".

For automatic server detection from a log file, put a profile like this in the game list, or in another file passed with `--profiles`:

```toml
[[game]]
id = "mygame"
name = "My Game"
processes = ["MyGame.exe"]
log_file = "logs/client.log"        # relative to the install directory
log_marker = "Connecting to "       # text directly before ip:port
servers = "valve"                    # optional, a list in profiles/servers.toml
```

Then `netlane --game mygame`.

## In the background

Windows only. Closing the window leaves an icon beside the clock, and netlane keeps watching. It moves on to a game that you start, unless the chosen one is still open. A game that you pick yourself stays. Click the icon to open it again, right-click it to quit. "Start with Windows", in the setup or on the Optimize page, brings up only this icon after you sign in.

The setup closes a running netlane by itself. With the zip, quit netlane before you replace it with a newer version: a second start only opens the one that is running. Uninstalling undoes all changes for your games first. Games, settings and history stay unless you choose to delete them.

While the game is open, a message tells you about:

- Lag: three times from the same place within a minute. It says whether that is your home network, your internet or the game server.
- Heat: the graphics card is hot for 30 seconds. See "Graphics card" below for what counts as hot.

There is at most one message a minute, and the same cause comes again after five minutes. Windows usually holds messages back during full-screen games, so there is also a sound. All of it can be switched off on the Optimize page.

## Updates

On Windows, netlane asks GitHub once a day whether a newer version is out, and shows "Update to ..." at the bottom of the window. Click it, and netlane downloads the setup, compares its checksum with the one GitHub names, installs it and opens again. Games, settings, history and "Start with Windows" stay as they were. "Look for updates" next to the version asks at once. Optimize has a switch that ends the daily question.

This needs releases that everybody can see. While the repository is private, netlane finds none and says so when asked. Then run a newer `netlane-setup-x64.exe` by hand: it updates the installed netlane in the same way.

## Something not working?

Click "Something not working?" at the bottom right, then "Copy", and send the text to the person who helps you. It holds the version, your system, what netlane measures, your graphics card, what netlane changed, and what went wrong since you opened it. Network addresses and the name of your user folder are left out. Read it before you send it: names of games and programs are in it. netlane sends nothing by itself. On the command line, `netlane report` prints it without the live values.

## VPN

Live says when the way to the game leads through a VPN, such as Cloudflare WARP, and names it. A VPN that is open but does not carry this traffic is not mentioned.

To see whether it helps, open Test, run it, switch the VPN and run it again. netlane then compares both and says which is better. While a VPN is on, netlane cannot check your home network, because the tunnel starts at your PC.

VPN programs that only redirect single games, and VPNs dialled through Windows under a name without "VPN" in it, are not recognised.

## History

While your game is open and netlane is running, it notes how the game goes. After you close the game, a message tells you, and the page History keeps the last 300 games. Games shorter than two minutes are left out, and lag within ten seconds counts once.

If the game never shows its server, the ping is that to the internet. The mouse over the ping says which one it is.

The file is `%APPDATA%\netlane\sessions.jsonl` or `~/.config/netlane/sessions.jsonl`. It holds no IP addresses, and nothing is sent anywhere. "Delete history" removes it.

## Server lists

`profiles/servers.toml` is part of the program, so finding the nearest server needs no lookup, only pings. The nearest is the one with the lowest ping from your PC, not the shortest distance on a map.

| Games | Source | What the address is |
|---|---|---|
| Counter-Strike 2, Dota 2, Team Fortress 2, Deadlock | Valve's API | Valve relay in that city, through which matches run |
| Fortnite | Host names from Epic's support page | Epic's ping host in that region |
| Path of Exile 2 | Path of Exile's speed test hosts | Speed test host in the gateway's city. That Path of Exile 2 plays from the same place is likely, but not confirmed by the maker |

Addresses change over time, those of Epic most often. If many show "no answer", run `python3 tools/update-servers.py` and build again. Games whose makers publish no addresses, such as League of Legends, VALORANT and Overwatch 2, have no list.

## Tuning

`tune` prints the plan. `--apply` executes it and needs an administrator terminal (root on Linux). `restore` undoes everything. If one step fails, the others are rolled back.

| Option | Platform | Effect |
|---|---|---|
| (always) | Windows | DSCP 46 on game traffic. Helps on Wi-Fi and on routers that honour DSCP. Needs a restart |
| `--cap APP.exe=MBIT` | Windows | Upload limit per app. Windows cannot limit downloads this way |
| `--fast-ack` | Windows | `TcpAckFrequency=1` on the active adapter. TCP games only. Microsoft advises against changing it without testing. Needs a restart |
| `--uplink MBIT` | Linux | CAKE shaper on the default interface. Use about 90% of real upload speed |

`netlane netmode [auto|lockstep|predictive]` shows or sets `networking_type` in the PoE2 config. Close the game first. The first original is kept as `*.netlane.bak`. GGG does not document this setting for PoE2, and player reports on its effect are mixed.

## Graphics card

Windows only, for cards of every brand:

| | AMD Radeon | NVIDIA, Intel and others |
|---|---|---|
| Temperature | Hottest point and average | One value |
| Power | Watts | Percent of the maximum |
| Lower the power limit | If the card allows it | No |
| Programs that use the card | Yes | Yes |

What a driver does not tell is left out. Graphics inside the processor often give no temperature. With two cards, netlane shows the one with more memory of its own.

- The power limit can only go down, within the range the driver allows for the card. That range is often small, for example 10%. A frame limit in the game usually cools more.
- Fans, voltage and clock speeds are never touched.
- The list of programs works on every card. "Close" asks a program to close its windows, like its own X button, so it can still ask to save. netlane never closes anything by itself, never by force, and never a game it knows. It cannot make a running program use less of the card.
- `netlane restore --only gpu` undoes the power limit. Plain `netlane restore` undoes network tuning too.
- The driver can go back to normal by itself, for example after a restart or an update. The GPU page says so.
- If AMD Software tunes the card automatically, the limit is refused. Set tuning to default or custom there first.

The word next to the temperature: for the hottest point of a Radeon card, cool below 80 °C, warm below 95 °C, hot from there. For other cards, hot begins 5 °C below the point where the card slows itself down, or at 85 °C if the driver does not name it, and warm 15 °C before that.

## Configuration

| Variable | Meaning |
|---|---|
| `NETLANE_PROFILES` | Same as `--profiles`. Also used by the window |
| `NETLANE_LOAD_URL` | Speed test server for the window. Default `https://speed.cloudflare.com` |

State files: `applied.json` and `gpu.json` in `%ProgramData%\netlane` or `/var/lib/netlane`.

Exit codes: 0 success, 1 runtime failure, 2 invalid input, 3 not elevated.

## Edge cases

- IPv4 only.
- The window needs OpenGL 2.0 or newer. Use the CLI over remote desktop if it does not start.
- Server ignores ping: the last answering hop is measured and the verdict says so.
- `monitor --csv FILE` refuses to overwrite an existing file.
- Linux without root needs `sudo sysctl -w net.ipv4.ping_group_range="0 2147483647"`.
- Company machines: QoS policies and registry values may be managed by group policy.

## Build

```
cargo build --release
cargo test
```

Rust 1.92+. On Windows, install the MSVC C++ build tools. Without the window: `cargo build --release --no-default-features`.

## Development

`tools/package-windows.sh` builds the Windows setup and zip on Linux. For a release, upload both with the tag `vX.Y.Z`, the version in `Cargo.toml`. Installed copies look for the newest release that is neither a draft nor a pre-release, and for the file name `netlane-setup-x64.exe` in it. There are no automatic checks on GitHub, so run `./init.sh` before every push.

`./init.sh` runs every check: format, lint and tests. On Windows, use Git Bash.

- `docs/roadmap.md`: what is planned, in order, and what is not
- `docs/testing.md`: end-to-end scenarios and their latest results
- `docs/architecture.md`: how measuring, verdicts and undo work, and how to add a game or option
- `AGENTS.md`: work routine, commit rules and code rules, for people and AI agents
- `progress.md` and `feature_list.json`: current state and open tasks

The Overpass typeface in `assets/` is under the SIL Open Font License, see `assets/OFL.txt`.
