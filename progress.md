# Progress

State for whoever continues, person or agent. Replace old entries; history is in git.

## Now

- Version 0.2.0. Open games are recognised and selected on start. The Live page has icons, a large ping and a next step.
- The Servers page finds the nearest published server for Path of Exile 2, Counter-Strike 2, Dota 2, Team Fortress 2, Deadlock and Fortnite.
- The window runs on real Windows as an MSVC build.

## Not verified

- Whether the addresses in `profiles/servers.toml` answer pings. The build machine blocks pings.
- Any real game: detection, server list and program names in `profiles/builtin.toml`.
- That Path of Exile 2 plays from the same places as the speed test hosts of Path of Exile.
- Applying and undoing tuning, which needs administrator rights.

## Next

- `nearest-server` and `real-windows` in `feature_list.json`: on Windows with a game open, run Find nearest on the Servers page.

## Known limits

- UDP games hide their server. Without a server list or IP, only the internet line is measured.
- Addresses go stale. `tools/update-servers.py` refreshes them.
- On Linux, "Other open programs" lists all running processes, not only windows.
