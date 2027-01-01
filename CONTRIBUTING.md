# Working on netlane together

Everybody is welcome: with code, a test on your PC, a better sentence, or a report of what went wrong.

## Without writing code

- **Something does not work?** In netlane, click "Something not working?" and "Copy", then [open an issue](https://github.com/yoyoucay/netlane/issues/new/choose) and paste the text.
- **An idea?** Look into [the list](docs/roadmap.md) first, then open an issue.
- **Test on real hardware.** That helps most. `docs/testing.md` lists what nobody has tried yet: NVIDIA and Intel cards, Wi-Fi, other games, Linux desktops.

## With code

1. For anything bigger than a small fix, open an issue first, so that nobody works for nothing.
2. Fork the repository and make a branch. If you are a collaborator, a branch here is enough.
3. Install [Rust](https://rustup.rs) 1.92 or newer. On Windows, also the MSVC C++ build tools and Git Bash.
4. Look at it: `cargo run --bin netlane-gui`.
5. Change one thing. Read the rules below first.
6. Run `./init.sh`. It checks format, lint and tests. "Lint for Windows" may say SKIPPED on Linux. It names what to install, and please do so if you changed something in `src/sys` or `src/tune.rs`.
7. Open a pull request, and say on which system you tried it. GitHub does not check it by itself yet, so the reviewer runs `./init.sh` too.

Arif Febriana reviews and merges. Expect questions, they are not meant as criticism.

## Rules that protect players

They are not open for discussion in a pull request, because breaking them can cost a player the account or the graphics card:

- Never read the memory of a game, put code into it, or change its data.
- Never end a program by force. netlane only asks windows to close, after the player has clicked, and never those of games.
- Every change to the system can be undone, and is written down before it is made.
- Only ever lower the power limit of a graphics card. Never touch fans, voltage or clock speeds.
- No account, no advertising, no tracking.

The complete list, with the rules for code and texts, is in [AGENTS.md](AGENTS.md). How netlane works inside is in [docs/architecture.md](docs/architecture.md).

## Commits

- One purpose per commit. Subject like `fix: keep measuring when Linux refuses a ping`.
- Commit under your own name. If you do not want to publish your e-mail address, use the one GitHub gives you: Settings, Emails, "Keep my email addresses private".
- AI tools are fine as a help. You are the author, you understand what you send, and you answer for it. Do not add the tool as an author.

## Terms for contributions

- Your work stays yours. By sending it, you license it to everybody under the [Apache License 2.0](LICENSE), the licence of netlane. That is what section 5 of the licence says.
- You confirm that you wrote it yourself, or may pass it on under this licence. Name the source of everything that is not yours.
- Add yourself to [CONTRIBUTORS.md](CONTRIBUTORS.md). Arif Febriana stays named as the first creator.
- There is nothing to sign.
