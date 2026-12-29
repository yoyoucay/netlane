# Progress

State for whoever continues, person or agent. Replace old entries; history is in git.

## Now

- Version 0.2.0. Any open game can be picked, saved and removed again, in the window and on the command line.
- `./init.sh` passes on Linux, including the lint for Windows.

## Not verified

- MSVC build, real Windows and a real game. Windows was only tested as a GNU build under Wine.
- The "Add to my games" button. The same function was run through `netlane add`.
- Applying and undoing tuning, which needs administrator rights.

## Next

- `real-windows` in `feature_list.json`: on Windows, run `./init.sh` in Git Bash, then `cargo run --release --bin netlane-gui` with a game open.

## Known limits

- UDP games hide their server. Without a server IP, only the internet line is measured.
- On Linux, "Open now" lists all running processes, not only windows.
