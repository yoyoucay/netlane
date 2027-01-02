# Reference

Details for people who want to know more, and the command line. The start is in [README.md](../README.md).

## Command line

The same engine as a command line, for scripts and servers:

```
netlane                                   live monitor in the terminal
netlane diagnose                          30 s test with verdict; run it while in a zone
netlane --game cs2 servers                nearest server locations of a game
netlane history                           how your last games went
netlane check                             looks at the PC and the connection before a game
netlane fps                               FPS and stutter of the open game for 8 seconds
netlane fps --details                     the same, and which events the game causes
netlane fps --allow --apply               lets your Windows user see the FPS
netlane apps                              what the open programs take: processor, memory, graphics card
netlane gpu                               temperature and power of the graphics card
netlane gpu --limit -6 --apply            lower its power limit by 6%
netlane diagnose --load                   also tests lag while the line is busy
```

`--load` transfers at full line speed for about 22 s. At 100 Mbit/s that is roughly 280 MB.

The verdict decides the next step:

| Verdict | Fix |
|---|---|
| The lag comes from your home network | Network cable, or better Wi-Fi. No setting helps |
| The lag comes from your internet connection | Turn off other devices, restart the modem, then send the report to the provider |
| The lag comes from the game server or the route to it | Another server in the game, or a VPN with a nearby exit |
| Uploads cause lag in your game | `netlane tune --cap steam.exe=2 --apply` |
| Downloads cause lag in your game | Pause downloads, or SQM on the router |
| Your connection looks good | Not your internet. Check the FPS |

## Other games

In the window, use the picker at the top right. On the command line:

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

Windows only. Closing the window leaves an icon beside the clock, and netlane keeps watching. It moves on to a game that you start, unless the chosen one is still open. A game that you pick yourself stays. Click the icon to open it again, right-click it to quit. "Start with Windows", in the setup or in the settings, brings up only this icon after you sign in.

While a game is open, the icon shows how it goes. The mouse over it says it in words:

| Sign | Meaning |
|---|---|
| None | No game is open, or netlane is still checking |
| Green dot | All good |
| Yellow triangle | It lagged once or twice in the last minute, the ping is between 60 and 120 ms, or the graphics card is hot |
| Red square | It lagged three times or more in the last minute, or the ping is 120 ms or more |

Windows may hide new icons behind the small arrow beside the clock. Drag the icon next to the clock to see it all the time.

The setup closes a running netlane by itself. With the zip, quit netlane before you replace it with a newer version: a second start only opens the one that is running. Uninstalling undoes all changes for your games first. Games, settings and history stay unless you choose to delete them.

While the game is open, a message tells you about:

- Lag: three times from the same place within a minute. It says whether that is your home network, your internet or the game server.
- Heat: the graphics card is hot for 30 seconds. See "Graphics card" below for what counts as hot.

There is at most one message a minute, and the same cause comes again after five minutes. Windows usually holds messages back during full-screen games, so there is also a sound. All of it can be switched off in the settings, under Notifications.

## VPN

Live says when the way to the game leads through a VPN, such as Cloudflare WARP, and names it. A VPN that is open but does not carry this traffic is not mentioned.

To see whether it helps, open Test, run it, switch the VPN and run it again. netlane then compares both and says which is better. While a VPN is on, netlane cannot check your home network, because the tunnel starts at your PC.

VPN programs that only redirect single games, and VPNs dialled through Windows under a name without "VPN" in it, are not recognised.

## History

While your game is open and netlane is running, it notes how the game goes. After you close the game, a message tells you, and the page History keeps the last 300 games. Games shorter than two minutes are left out, and lag within ten seconds counts once.

"Lag by time of day" puts the last 30 days together into one day: how often it lagged in one hour of play, for each hour. It needs 15 minutes of play in at least three different hours. Hours are marked red if it lags at least twice an hour there and 2.5 times as often as at other times. Games from before version 0.16.0 are not in it, because they were saved without hours.

If the game never shows its server, the ping is that to the internet. The mouse over the ping says which one it is.

The file is `%APPDATA%\netlane\sessions.jsonl` or `~/.config/netlane/sessions.jsonl`. It holds no IP addresses, and nothing is sent anywhere. "Delete game" takes one game out of it, and "Delete history" all. Both ask first.

"Last 7 days" compares with the seven days before, once each of them has an hour of play. A difference counts from one and a half times the lag per hour.

"Save report" writes `netlane-report-DATE.html` into the folder for documents and opens it. It has the last 30 days, in the language of the window, without names of games and without addresses.

## Tests

The page Test keeps the last 50 results in `tests.jsonl`, next to the history. A new one is compared with the newest earlier test of the last 14 days that fits: the same target, or the same game with and without a VPN. "Delete tests" removes all.

## Check before you play

On the page Test, and as `netlane check`. It warns from these values on:

| What | From |
|---|---|
| Ping | 60 ms |
| Wi-Fi signal | below 60% |
| Download, upload of this PC | 8 Mbit/s, 2 Mbit/s |
| Memory in use | 85% |
| Free space on the drive with Windows or the home folder | below 15 GB |
| Graphics driver | older than a year, Windows only |

A battery that is in use and a card that is hot are named too. What the PC does not tell is left out.

## Settings for each game

Under Optimize, for the game that is chosen: programs that you have closed while it was chosen, the power limit that you have set, and its own overlay ("Only for ..."). Programs and the power limit are offered when the game starts. Each can be removed with its cross.

## FPS and stutter

Windows only. Windows reports when a program hands it a picture, and netlane counts these reports for the processes of the game. Nothing goes into the game, and no content is read. Games with DirectX 9 to 12 are covered. Games with Vulkan or OpenGL that do not use it are counted in the graphics part of Windows. On a real PC, both places report the same number of pictures. `netlane fps --details` shows what a game causes.

Many games draw fewer pictures while another window is in front, so read the FPS in the overlay and not beside the game.

- Windows allows this to administrators and to members of the group Performance Log Users (`S-1-5-32-559`). "Allow FPS" adds your user, which counts from the next sign-in. "Remove permission", `netlane restore --only frames` and the uninstaller take it back. If you were a member already, nothing is changed.
- The values are about a second late, because Windows delivers them once a second.
- A stutter is a picture that takes three times as long as usual and longer than 33 ms. Stutters within a second count once. Pauses over two seconds are loading screens.
- "In the slowest moments" is the FPS of the slowest hundredth of the pictures.
- History blames the PC from 12 stutters an hour, and the connection from 3 lags an hour.

## Text size and font

In the settings, under Appearance. The overlay has a font of its own, under "Change its look". Ctrl and plus or minus also work. netlane enlarges its window if it has become too small for the text.

## Screen Mirroring

Shows an Android phone on the PC with [scrcpy](https://github.com/Genymobile/scrcpy), which the setup for Windows contains. On Linux, install it with the package manager. The window explains how to prepare the phone. "Show over Wi-Fi" needs the cable once, and both devices in the same network.

For an iPhone, install UxPlay, or point netlane to its file with "Choose UxPlay". netlane starts and stops `uxplay.exe`, which then appears on the iPhone as "Netlane". The program "uxplay-windows" has a window of its own, so netlane only opens it. Both devices need the same network, and older versions of UxPlay need Apple's Bonjour. The iPhone can be watched, but not controlled.

## Livestream

| Picture | Video | Upload speed it needs |
|---|---|---|
| 720p, 30 FPS | 3 Mbit/s | 5 Mbit/s |
| 720p, 60 FPS | 4.5 Mbit/s | 7 Mbit/s |
| 1080p, 60 FPS | 6 Mbit/s | 10 Mbit/s |

- **Key:** "Get stream key" opens the page of YouTube or Twitch. YouTube needs up to 24 hours before the first stream of an account. Other services need their address, which begins with `rtmp://` or `rtmps://`.
- **Test without streaming** records for five seconds, and sends and saves nothing.
- **Sound:** "Game only" leaves out calls and messages. There is no microphone and no camera.
- **Game closed:** the stream ends after one minute without a window of the game.
- **Older Windows:** versions before Windows 11 show a yellow frame around the game.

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

## Overlay

Windows only, in the settings, or "Show overlay" in the menu of the icon. It is off at first.

- Values: ping, lag in the last minute, temperature and use of the graphics card, use of processor and memory, play time, and the clock. A "-" means that the value is not known.
- "Internet" instead of "Ping" means that the game doesn't show its server, and the internet connection is measured.
- It shows in a corner of the game's window as long as the chosen game is open, also while netlane is minimized or only an icon, and above other programs. While the game is minimized, it uses the corner of the screen. "Only while the game is in front" hides it in between. In its settings, a preview shows in the corner of the screen.
- A game in exclusive full screen leaves no room for other windows. netlane notices that, and says so in a message and in its settings.
- Without a game, it only appears as a preview while its settings are open, after a change or with "Show preview".
- Look: corner, list or one line, three text sizes, colors, and transparency of the background from 0% to 100%. The text stays solid, and gets a shadow as the background disappears. "Reset appearance" brings the first look back.
- Values of the PC are read every two seconds, and only if one of them is shown.
- FPS and stutters need the permission under "FPS and stutter". Without it, they show "-".

## Graphics card

Windows only, for cards of every brand:

| | AMD Radeon | NVIDIA, Intel and others |
|---|---|---|
| Temperature | Hottest point and average | One value |
| Power | Watts | Percent of the maximum |
| Lower the power limit | If the card allows it | No |

What a driver does not tell is left out. Graphics inside the processor often give no temperature. With two cards, netlane shows the one with more memory of its own.

- The power limit can only go down, within the range the driver allows for the card. That range is often small, for example 10%. A frame limit in the game usually cools more.
- Fans, voltage and clock speeds are never touched.
- `netlane restore --only gpu` undoes the power limit. Plain `netlane restore` undoes network tuning too.
- The driver can go back to normal by itself, for example after a restart or an update. The PC page says so.
- If AMD Software tunes the card automatically, the limit is refused. Set tuning to default or custom there first.

The word next to the temperature: for the hottest point of a Radeon card, cool below 80 °C, warm below 95 °C, hot from there. For other cards, hot begins 5 °C below the point where the card slows itself down, or at 85 °C if the driver does not name it, and warm 15 °C before that.

## Programs

The page PC and `netlane apps` show for each program:

| Figure | Meaning |
|---|---|
| Processor | Share of all cores in the last second |
| Memory | Memory that only this program uses, so what becomes free when it closes |
| Graphics | Busiest part of the graphics card, as Task Manager counts it. Windows only |

- Yellow means a lot: from 5% of the processor, 500 MB of memory or 10% of the graphics card.
- "Close" asks a program to close its windows, like its own X button, so it can still ask to save. Programs that hide beside the clock keep running, and netlane says so. Closing needs Windows.
- Games, parts of Windows and programs without a window cannot be selected. "Manage startup apps" opens the settings of Windows for those.
- netlane remembers what you close, separately for each game. When that game starts while some of it is open, it asks once, above the page or with a message beside the clock. Switching a program off in the question makes netlane forget it. "Not now" changes nothing. A switch in the settings, under Notifications, ends the question.
- Programs are listed under the name that their makers wrote into the file, such as "Google Chrome". Without one, it is the file name. Titles of windows are only used for games.
- Chat windows, browsers and game stores never count as games, also if they were added by mistake. They are in `NO_GAMES` in `src/profile.rs`.
- The memory that is free again is measured before and after. Other programs change it too, so it can differ from the estimate.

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
