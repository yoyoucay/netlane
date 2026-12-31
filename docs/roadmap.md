# Roadmap

What to improve, most useful first. The status of each entry is in `feature_list.json` under the same id. Size is S (one small change), M (a few parts) or L (a new area).

## 1. While playing

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `tray-alerts` | Keep running in the tray, and tell the player about lag and heat | Nobody watches the window during a match | Closing the window leaves an icon with "Open" and "Quit". A message names the cause of lag, or a hot graphics card. At most one message per minute, and a switch turns them off | M |
| `session-report` | Summary after the game closes | Shows which evenings were bad, and why | Start, length, ping, spikes per stretch, loss and highest temperature are kept per session and can be looked up | M |
| `vpn-notice` | Say when a VPN such as Cloudflare WARP is connected | It changes the route, for better or worse, and is easy to forget | Live names the VPN, and suggests a test with and without it | S |
| `fps-limit` | Frame limit for Radeon cards, with undo | Cools more than the power limit, which is only 6% on an RX 7600 XT | Applied and undone like the power limit. **Check first:** AMD's description names full-screen programs only, so it may not work in a borderless window | M |
| `plain-words` | Replace the last technical words in the window: "last hop that answers", "jitter", "DSCP" | They mean nothing to most players | No such word is left without an explanation | S |

## 2. Ready for other people

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `licence` | Choose a licence. Owner's decision | Without one, nobody else may use or change the code | `LICENSE` is in the repository and in the zip | S |
| `release` | Publish the zip on GitHub. Owner's step | There is no download yet | A release with the zip and its checksum exists | S |
| `installer` | Installer with "Start with Windows" | Easier than a zip | Installs and removes cleanly. Removing also undoes tuning and power limit | M |
| `signing` | Sign the programs. Costs money | Windows warns at the first start | No warning on a fresh PC | M |
| `update-notice` | Say when a newer version exists | Server addresses and fixes get old | Looks once a day at most, can be turned off, and never installs by itself. Needs a public place for releases | S |
| `languages` | Window in other languages | Not every player reads English | All texts are in one place, and a second language is complete | L |

## 3. More games and hardware

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `try-games` | Try the listed games for real: Counter-Strike 2, Dota 2, Team Fortress 2, Deadlock, Fortnite | Only Path of Exile 2 has been tried | Each is recognised, and its nearest servers answer | S |
| `more-servers` | More server lists | Riot and Blizzard games have none | Only addresses the maker stands behind, with their source | M |
| `fresh-servers` | Newer server addresses without a new version | Addresses change, those of Epic most often | A newer list can be loaded on request, and the built-in one stays as a fallback | M |
| `other-gpus` | Temperature on NVIDIA and Intel cards, power limit on NVIDIA | The GPU page shows them only the programs | Tried on a real card of each kind | L |
| `ipv6` | Measure over IPv6 | Some providers and games use it, and netlane only sees IPv4 | Route, ping and server detection work with both | L |

## 4. Safety net

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `windows-checks` | Automatic checks on real Windows | Mistakes only show on the owner's PC today | Every push is built and tested. Needs billing for GitHub Actions, or a public repository | S |
| `open-scenarios` | The scenarios that never ran on real Windows, see `docs/testing.md` | Game mode on Wi-Fi, refusing the administrator question, closing a program, tuning after a restart | All have a result | S |
| `problem-report` | One button that collects version, settings and errors as text | Other people cannot describe a problem as well as a screenshot | The player sees the text and copies it. Nothing is sent, and addresses of the home network are left out | S |

## Not planned

- **Own servers like ExitLag.** They cost money every month, and no code replaces them.
- **Fans, voltage and clock speeds of the graphics card.** A mistake can damage it.
- **Reading game memory, changing packets, ending programs by force.** Players could be banned for it.
- **"Boosters" without a measurable effect.** Every option needs a test that shows what it does.
