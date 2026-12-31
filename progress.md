# Progress

State for whoever continues, person or agent. Replace old entries; history is in git.

## Now

- Version 0.3.0, no release published yet. Open games are recognised and selected on start. The Live page has icons, a large ping and a next step.
- The Servers page finds the nearest published server for Path of Exile 2, Counter-Strike 2, Dota 2, Team Fortress 2, Deadlock and Fortnite.
- The window runs on real Windows, as an MSVC build and from the packaged zip. A test against Singapore from the Path of Exile list gave 4 ms.

## Not verified

- Whether the addresses in `profiles/servers.toml` answer pings, except Singapore in the Path of Exile list.
- Any real game: detection, server list and program names in `profiles/builtin.toml`.
- That Path of Exile 2 plays from the same places as the speed test hosts of Path of Exile.
- Game mode on a PC with Wi-Fi.
- Applying and undoing tuning, which needs administrator rights.

## Next

- Run the scenarios in `docs/testing.md` on real Windows with a game open and note the results.
- Find out on GitHub why the workflow does not start (`ci` in `feature_list.json`), then push the tag `v0.3.0`.
- Choose a licence, and sign the programs before giving them to many people.

## Known limits

- UDP games hide their server. Without a server list or IP, only the internet line is measured.
- Addresses go stale. `tools/update-servers.py` refreshes them.
- On Linux, "Other open programs" lists all running processes, not only windows.
- netlane has no relay servers, so it cannot shorten the route outside the player's network.
