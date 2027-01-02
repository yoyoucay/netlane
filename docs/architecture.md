# Architecture

One library crate holds the engine. Two programs show its results: `netlane` (command line) and `netlane-gui` (window). Two more are optional and run on their own: `netlane-mirror` and `netlane-livestream`.

## Modules

| File | Task |
|---|---|
| `src/profile.rs` | Known games: built-in, saved by the user, or from `--profiles` |
| `src/discover.rs` | Finds the server a running game is connected to |
| `src/target.rs` | What to measure: the game server, a given host, or 1.1.1.1 |
| `src/servers.rs` | Pings the published server locations of a game, nearest first |
| `src/path.rs` | Traces the route and probes the end of each segment |
| `src/analysis.rs` | Finds spikes and names the segment that caused each one |
| `src/monitor.rs` | Background threads for live measuring |
| `src/load.rs` | Fills the line with transfers for the busy-line test |
| `src/diagnose.rs` | The full test: trace, idle samples, optional load, report |
| `src/verdict.rs` | Turns measurements into findings and advice |
| `src/crash.rs` | Note about a crash, for the report |
| `src/report.rs` | Text for someone who helps the player, and the problems since the start |
| `src/tips.rs` | What the player can do for a lower ping |
| `src/update.rs` | Looks for a newer release on GitHub and installs it |
| `src/vpn.rs` | Notices when the way to a server leads through a VPN |
| `src/about.rs` | The creator, the contributors and the terms, for the window |
| `src/feedback.rs` | Prepares an issue on GitHub from what the player wants to tell |
| `src/follow.rs` | Decides when to move on to another game |
| `src/alerts.rs` | Decides when to tell the player about lag, heat or full memory |
| `src/session.rs` | Notes how a game goes, and keeps the last ones |
| `src/boost.rs` | Game mode: pauses Wi-Fi scans while the game runs |
| `src/apps.rs` | What programs take: processor, memory, graphics card. Advice, and closing them |
| `src/habits.rs` | Which programs the player closed for which game |
| `src/daytime.rs` | At which hours of the day it lags |
| `src/ready.rs` | Check of the PC and the connection before a game |
| `src/frames.rs` | FPS and stutter from the moments of the pictures |
| `src/week.rs` | Compares the last seven days with those before |
| `src/provider.rs` | Page about the connection for the internet provider |
| `src/trials.rs` | Keeps results of tests and compares them |
| `src/glance.rs` | What the icon beside the clock shows, and its pictures |
| `src/overlay.rs` | What the window above the game shows. The window itself is in `src/sys/overlay.rs` |
| `src/extras.rs` | The optional programs: their names, and whether they are installed |
| `src/phone.rs` | Starts scrcpy to show an Android phone, and explains its errors |
| `src/airplay.rs` | Starts UxPlay to show an iPhone, and explains its errors |
| `src/tool.rs` | A program by others that netlane starts and stops, and what it says |
| `src/stream/` | Livestream: what is recorded, the packets, and the connection to the service |
| `src/look.rs` | Language and font from the window of netlane, for the optional programs |
| `src/ui/` | Colours and building blocks that all windows share |
| `src/i18n.rs` | The language of the texts for players, see `docs/ui-text.md` |
| `src/gpu.rs` | Temperature, power and power limit of the graphics card |
| `src/tune.rs` | Plans, applies and undoes system changes |
| `src/netmode.rs` | Reads and writes the network mode in a game's config file |
| `src/sys/` | System calls, one file per operating system |
| `src/error.rs` | All errors and their exit codes |
| `src/cli/` | Arguments, line output and terminal dashboard |
| `src/bin/netlane-gui/` | The window: one file per page, plus the welcome, chart, route, theme and `widgets.rs` with the parts all pages share |

## From game to verdict

1. `profile::load` merges the game lists. For equal ids the first wins: `--profiles` file, saved games, built-in games.
2. `discover::find_session` looks for the game's processes, their TCP connections and the last server in its log file. A server from the log is used first if a live connection confirms it, then any connection outside web ports, then the unconfirmed log entry.
3. `Target::from_game` falls back to 1.1.1.1 when the game is not running or shows no server.
4. `NetPath::trace` pings with TTL 1 to 30, three rounds. It picks one hop to probe for each segment.
5. Every tick probes all three segments at the same moment. `Analyzer` compares them.
6. `verdict::judge` turns the counts into findings.

### Segments

| Segment | Ends at |
|---|---|
| Your home | Last home router. `192.168/16` and `172.16/12` count as home, other private addresses only as the first hop |
| Your internet | First hop after home |
| To the game | The server, or the last hop that answers |

With a VPN, nothing counts as home. The first hop is the VPN's server, often with an address that looks like one at home. `vpn::on_the_way_to` asks the system which connection it would use for the address, and judges by the kind and name of that connection. `Monitor` traces the route again when this changes.

### What counts as a spike

- Only the far end decides. Routers often answer pings late while they forward traffic normally.
- A probe is a spike if it was lost, or is above the baseline by at least 20 ms and by at least half the baseline.
- The baseline is the median of the last 120 answers. It needs 10 answers first.
- The cause is the first segment that shows at least half of the added delay, or that lost its probe too.
- A hop that drops 20% or more while the path is healthy limits pings. Its losses are ignored.

The limits for findings are constants at the top of `src/verdict.rs`.

## Threads

`Monitor::start` runs two threads. One looks for a new server every 5 s and traces it. The other probes at the chosen interval. Both send `Event`s over a channel and end after the `Monitor` is dropped. The window stops its monitor while a test runs, because the test's own traffic would look like lag.

## Tuning and undo

- `tune::plan` returns a list of `Change`s without touching anything.
- Network and graphics card are separate `Area`s with a journal each, `applied.json` and `gpu.json`.
- `tune::apply` writes the list to the journal, then makes the changes. If one fails, all are reverted. An interrupted run can be undone from the journal.
- `tune::restore` reverts in reverse order and deletes the journal.
- The window has no administrator rights. It starts itself elevated with command line arguments for these steps, and reads a failure from `last-error.txt`.

On Windows, programs without administrator rights can write to ProgramData. A planted journal could otherwise make an elevated `restore` run foreign commands, so `Change::is_ours` accepts only the keys and names that netlane writes. Program names pass `check_executable` because they end up in a PowerShell command.

## FPS

`sys::FrameWatch` starts a session of Event Tracing for Windows with the name "netlane frames", or "netlane frames command" for the command line, and asks DXGI, Direct3D 9 and the graphics kernel for one event each, the beginning of "present". A filter in Windows drops all others. `frames::Frames` prefers the events of DirectX and only counts those of the kernel while there are none, or such games would count twice.

The session is no `tune::Change`, because it changes nothing. It ends with `Drop`. After a crash, Windows keeps it with a small buffer, and the next start ends it. The membership in the group is a `Change` in an area of its own. The elevated copy may run as another user, so the window passes the id of its own user.

## Game mode

`GameMode` runs one thread that checks every 5 s whether the game is open. While it is, `sys::QuietWifi` holds a session with the Windows WLAN service in which background scans are off and streaming mode is on. Windows keeps both per session: other programs are not affected, and a crash of netlane ends them. That is why this needs no journal. A reconnect of the Wi-Fi resets both, so every check sets them again.

## In the background

`sys::Tray` owns the icon, its menu and its messages on a thread of its own with a hidden window. The class name of that window is also how a second start finds the first one and opens it. If there is no taskbar, closing the window quits, because nothing could open it again.

eframe calls `App::logic` while the window is hidden, so measuring goes on. `background.rs` looks every 5 s whether the game is open, and passes spikes, the card's temperature and the use of memory to `Alerts`, which holds all rules and no clock of its own. `follow::Follower` reacts to games that open or close, not to what is open. Otherwise it would take back a choice that the player made by hand.

From the first look that finds the game to the first that does not, a `session::Recorder` collects pings, lag and heat. It ends as a `Session` in the history, also when the player picks another game or quits netlane. Pings to the game's server and to the internet are counted apart, because a game in its menus often shows no server.

While the PC page is closed, `gpu::Monitor` reads the card every 10 s and closes the driver in between.

## Window

- `notice.rs` comes before everything else until the player has agreed to `about::TERMS_VERSION`.
- `size.rs` corrects what the toolkit saves about the window: a minimized one has the size zero on Windows. It also makes room when the text gets larger. The toolkit itself keeps the text size.
- The sensors start after the first pictures, see `FIRST_ROUNDS` in `app.rs`.
- An error that a page shows also goes to `report::remember`, or it is missing in the report that goes with feedback. Private details are removed from the finished text, not from each part.
- `motion.rs` has everything that moves: how pages appear, the heartbeat line while netlane works, and the wave after a click. It stops with the animations of Windows, and decoration also while the window is not in use.
- `fonts::Face` has the fonts for the window and the overlay. A new one needs its files in `assets`, its copyright in `assets/OFL.txt`, and the height of its capital letters, which a test compares with the file.
- `settings.rs` has everything about netlane itself, in four sections. Optimize only has what helps the game. An explanation that not everybody needs goes into `widgets::hint`, the small question mark, and not on the page. What changes the system stays readable without it.
- `sides` shows two columns on a wide window and puts them below each other on a narrow one.
- `tour.rs` points at parts of the window. Each part tells its place with `tour::mark` while it is drawn. A new page needs a stop in `stops`.
- `widgets::confirm` asks before something is deleted.
- `widgets::toast` confirms what the player did. Every step that takes a moment or can fail ends with one, or with its reason on the page.
- Movements that only decorate run while the window has the focus. Behind a game, the window is redrawn five times a second, and once a second as an icon.
- `apps::Kind` sorts programs into game, open, background and Windows. Only open ones can be closed. The sentence above the list is `Usage::advice`.
- `apps::Meter` compares two readings of `sys::process_use`, which asks Windows for all processes at once and opens none of them.

## Optional programs

Each is a program of its own, so that it is only installed if the player selects it, and cannot take netlane down with it. The setup decides by the files: what is installed stays selected during an update, and what is no longer selected is deleted. The tab "Extras" in the window of netlane opens them, and is only there if one is installed.

A livestream goes through these steps:

1. `sys::Recorder` finds the largest window of the game. `Windows.Graphics.Capture` hands over its picture, as it does for other recording programs.
2. `Scaler` brings it to the size of the stream on the graphics card, and `VideoEncoder` makes H.264 from it, on the card if possible. Media Foundation is loaded at that moment, because some editions of Windows do not have it and netlane has to start there too.
3. A second thread takes the sound of the game alone, which Windows can separate since 2020. Gaps are filled with silence, because services want sound all the time.
4. `Publisher` sends both over RTMP, usually inside TLS. If the line is too slow for two seconds, it leaves out pictures up to the next key picture.

The stream key is in the credential store of Windows and never in a message or a log.

## Systems

- Windows: the programs import functions that exist from Windows 8 on, and Rust supports Windows 10 and newer. The setup checks the version.
- Linux: `tools/package-linux.sh` links against GLIBC 2.17 through `cargo-zigbuild` and refuses a build that needs a newer one. Libraries for X11, Wayland and OpenGL are loaded at the start from the system.

## Checks on GitHub

`.github/workflows/check.yml` runs `./init.sh` on Windows and Linux. It starts only by hand so far, see `docs/maintaining.md`. It has no secrets and may only read. Actions are pinned to a commit.

## Setup

`tools/installer.nsi` installs into `%LOCALAPPDATA%\Programs\netlane`. It closes a running netlane by a message to the hidden window of `sys::Tray`. `PictureWindow` looks for a window of scrcpy or UxPlay: it is there exactly as long as a phone is connected. Linux has no one way to do this, so the page cannot tell it there. `tools/get-uxplay.sh` builds UxPlay and a small FFmpeg from their source, takes the other libraries from MSYS2 with fixed checksums, and checks that no library is missing. Screen Mirroring brings scrcpy along, which `tools/get-scrcpy.sh` downloads once and compares with a fixed checksum. Its helper `adb.exe` can go on in the background, so the setup stops it before it replaces or removes the files. Before it removes the program, it runs `netlane-gui.exe restore` elevated if a journal exists, and stops if the changes stay.

For an update, `src/update.rs` starts the setup with `/S /OPEN`: it runs without its window and opens netlane afterwards. The setup keeps earlier choices, see `.onInit`. An update is only used if it comes from this repository's releases and has the SHA-256 that GitHub names. That finds damaged downloads. It does not protect against someone who can publish releases here: only signed programs would. `NETLANE_UPDATE_URL` replaces GitHub in debug builds, for W33.

"Start with Windows" is a value under `HKCU\...\Run`, set by the setup or the window. The registry is the only place that holds it, so both always agree. With `--background`, the window program shows only its icon.

## Graphics card

`src/sys/adapters.rs` works for every brand. DXGI lists the cards, and `D3DKMTQueryAdapterInfo` gives the temperature, fan and power that the driver reports to Windows, together with the temperature at which the card slows down. `gpu::Adapter` picks the card with the most memory of its own. If that is an AMD card, the richer interface below is asked first, and this one is what remains if it fails.

`src/sys/radeon.rs` uses ADLX, the interface that comes with AMD's driver. ADLX objects are tables of functions, and the file lists the positions it needs from AMD's headers. It starts ADLX as version 1.0, so that older drivers accept it too.

`gpu::Monitor` reads the card once a second on its own thread, only while the PC page is open. An open interface does not notice a power limit that another program sets, so it is opened again after every change and every few readings. The driver has one interface per program, so a lock in `radeon.rs` allows only one at a time. The power limit is a `tune::Change`, so it goes through the elevated copy and the journal. The driver's range is checked when planning and again when setting, because the journal could have been changed.

`src/sys/gpu_load.rs` reads the Windows counters "GPU Engine", which exist per process and part of the card. `gpu::by_program` adds up the processes of a program and takes the busiest part, as Task Manager does.

`tests/fake_pdh.c` stands in for these counters, and `tests/fake_adlx.c` is a stand-in for the driver, built against AMD's headers. It is how this code is tested without a card.

## How to extend

- **A game:** add a `[[game]]` block to `profiles/builtin.toml`. Fields are in `docs/reference.md` under "Other games". `net_mode` describes a setting in the game's own config file.
- **A server list:** add it to `tools/update-servers.py` with its source, run the script, and name the list as `servers` in the game's profile. Only use addresses the publisher stands behind.
- **A system call:** add it to `src/sys/windows.rs` and `src/sys/linux.rs` with the same signature.
- **A tuning option:** add a `Change` variant with `describe`, `apply`, `revert` and a rule in `is_ours`.
- **A finding:** add a `verdict::Kind` with title and advice, and a test in `verdict.rs`.
