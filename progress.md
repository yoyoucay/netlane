# Progress

State for whoever continues, person or agent. Replace old entries; history is in git.

## Now

- Version 0.22.0, not released yet: Screen Mirroring and Livestream as optional programs, and settings behind a gear. The owner has tried it on real Windows, and it is ready to release. Nobody has tried Screen Mirroring with a real Android phone yet, see `docs/qa.md`.
- Version 0.21.0 is released: FPS and stutter, a check before a game, settings for each game, and a choice of fonts. The owner has tried it on real Windows.
- Version 0.20.0 is released: the last seven days, a report for the internet provider, tests that are kept and compared, a message about full memory, larger text, a button for a damaged list of games, a tour, and a preview of the overlay only on request. The owner has tried it on real Windows, except the message about full memory and the button for the list.
- Version 0.19.0 is released: a notice before the first use, programs with their own names instead of window titles, no preselected game, the overlay in the menu of the icon, and the fixes of the review in `docs/qa.md`. The owner has tried it on real Windows. The next changes are collected for 0.20.0, see "One pull request per version" in `AGENTS.md`.
- Version 0.18.0 is released, with the setup under its exact name, so the update inside netlane can find it. It has a new font, more movement, and an overlay with colors and transparency. The owner confirmed the overlay above Path of Exile 2. 0.16.0 to 0.17.1 were not released.
- Version 0.16.0. History shows when it lags, wide windows are used, and there are About, Feedback and Bahasa Indonesia. All texts follow `docs/ui-text.md`. 0.15.0 is released and runs on the owner's PC. The repository is public and ready for other people: `CONTRIBUTING.md`, terms of use, and templates. Checks on GitHub are prepared, but have never run: GitHub says that the account is locked because of billing, see `docs/maintaining.md`. Before 0.18.0, releases had the setup only as a zip. The owner creates releases, because cloud sessions of an agent may not.
- The Servers page finds the nearest published server for Path of Exile 2, Counter-Strike 2, Dota 2, Team Fortress 2, Deadlock and Fortnite.
- The window runs on real Windows, as an MSVC build and from the packaged zip. A test against Singapore from the Path of Exile list gave 4 ms.

## Not verified

- How much processor netlane needs while it waits as an icon (W37). Under Wine every window of this toolkit is busy, so only real Windows can tell.
- Updating and uninstalling with the setup, the welcome, the list of programs, the text for a helper and the update on real Windows (W28 to W38). The setup of 0.12.0 installs on the owner's PC.
- The VPN notice with a real VPN on Windows (W26). The owner has Cloudflare WARP.
- The message and history after a real game (W23, W24).
- Temperature, power and fan on real NVIDIA and Intel cards. Wine lists such a card, but gives no sensor values.
- Messages about real lag and heat on real Windows, above all during a full-screen game (W20, W21). The icon, its menu and the trial message work.
- That 0.4.1 shows an applied limit correctly on a real card, and closing a program from the GPU page. Reading, applying and undoing work on the owner's Radeon RX 7600 XT, which allows -6% at most.
- Whether the addresses in `profiles/servers.toml` answer pings, except Singapore in the Path of Exile list.
- Real games other than Path of Exile 2: detection, server list and program names in `profiles/builtin.toml`.
- That Path of Exile 2 plays from the same places as the speed test hosts of Path of Exile. For the owner both are near: 3 ms to the game's server, 4 ms to the Singapore host.
- Game mode on a PC with Wi-Fi.
- That tuning takes effect after a restart of Windows. Applying and undoing worked.

## Next

- Version 0.18.0 is handed in to winget: https://github.com/microsoft/winget-pkgs/pull/525247. It waits for the checks and the review of Microsoft, and perhaps for the owner to accept the contributor agreement there. After it is accepted, name `winget install netlane` in the README and the release text.
- Let a native speaker read `locales/id.toml`.
- W20 and W21 on real Windows, when it happens to lag.
- W23 on real Windows, then set `session-report` to done.
- Then the next entry of `docs/roadmap.md`. That file has everything planned, in order.
- `gpu-limit`, `gpu-programs` and `game-mode` in `feature_list.json` still need a run on real Windows, see `docs/testing.md`.

## Known limits

- UDP games hide their server. Without a server list or IP, only the internet line is measured.
- Addresses go stale. `tools/update-servers.py` refreshes them.
- On Linux, "Other open programs" lists all running processes, not only windows.
- netlane has no relay servers, so it cannot shorten the route outside the player's network.
