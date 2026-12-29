# netlane

Desktop app and CLI that finds where game lag comes from (local network, ISP line, or beyond) and applies reversible OS tuning. Windows 10/11 x64 and Linux. Built-in profile: Path of Exile 2. Any other game works by executable name.

It reads the process list, the TCP table and the game's log file. It does not read game memory, inject code, or modify packets.

## Quick start

Open `netlane-gui.exe`.

- Live: the road from this PC to the game server. The stretch that causes lag lights up. Follows zone changes.
- Test: 35 s check with a verdict, or 55 s including lag while the line is busy.
- Fix: upload limits, Path of Exile 2 network mode, one-click undo.

The top right picker switches to any other running program.

The same engine as a command line, for scripts and servers:

```
netlane                                   live monitor in the terminal
netlane diagnose                          30 s test with verdict; run it while in a zone
netlane diagnose --load                   also tests lag while the line is busy
```

`--load` transfers at full line speed for about 22 s. At 100 Mbit/s that is roughly 280 MB.

The verdict decides the next step:

| Verdict | Fix |
|---|---|
| Local network unstable | Ethernet, or better Wi-Fi. Tuning does not help |
| Uploads cause lag | `netlane tune --cap steam.exe=2 --apply` |
| Downloads cause lag | Pause downloads, or SQM on the router |
| ISP line unstable | Send the hop table to the ISP |
| Beyond ISP | Other gateway in the game, or a VPN with a nearby exit |
| Clean | Not your network. Try `netmode`, check FPS |

## Other games

```
netlane --process Fallout76.exe
netlane --process dota2.exe monitor --target <server ip>
```

UDP games do not expose their server address to the OS. Without `--target`, netlane measures against 1.1.1.1, which still covers the local network and ISP line.

For automatic server detection from a log file, add a profile and pass it with `--profiles games.toml`:

```toml
[[game]]
id = "mygame"
name = "My Game"
processes = ["MyGame.exe"]
log_file = "logs/client.log"        # relative to the install directory
log_marker = "Connecting to "       # text directly before ip:port
```

Then `netlane --game mygame`.

## Tuning

`tune` prints the plan. `--apply` executes it and needs an administrator terminal (root on Linux). `restore` undoes everything. If one step fails, the others are rolled back.

| Option | Platform | Effect |
|---|---|---|
| (always) | Windows | DSCP 46 on game traffic. Helps on Wi-Fi and on routers that honour DSCP. Needs a restart |
| `--cap APP.exe=MBIT` | Windows | Upload limit per app. Windows cannot limit downloads this way |
| `--fast-ack` | Windows | `TcpAckFrequency=1` on the active adapter. TCP games only. Microsoft advises against changing it without testing. Needs a restart |
| `--uplink MBIT` | Linux | CAKE shaper on the default interface. Use about 90% of real upload speed |

`netlane netmode [auto|lockstep|predictive]` shows or sets `networking_type` in the PoE2 config. Close the game first. The first original is kept as `*.netlane.bak`. GGG does not document this setting for PoE2, and player reports on its effect are mixed.

## Configuration

| Variable | Meaning |
|---|---|
| `NETLANE_PROFILES` | Same as `--profiles`. Also used by the window |
| `NETLANE_LOAD_URL` | Speed test server for the window. Default `https://speed.cloudflare.com` |

State file: `%ProgramData%\netlane\applied.json` or `/var/lib/netlane/applied.json`.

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

The Overpass typeface in `assets/` is under the SIL Open Font License, see `assets/OFL.txt`.
