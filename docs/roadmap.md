# Roadmap

What to improve, most useful first. The status of each entry is in `feature_list.json` under the same id. Size is S (one small change), M (a few parts) or L (a new area).

## 1. While playing

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `tray-alerts` | Keep running in the tray, and tell the player about lag and heat | Nobody watches the window during a match | Closing the window leaves an icon with "Open" and "Quit". A message names the cause of lag, or a hot graphics card. At most one message per minute, and a switch turns them off | M |

## 2. Ready for other people

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `signing` | Sign the programs. Costs money | Windows warns at the first start | No warning on a fresh PC | M |
| `languages` | Window in other languages | Not every player reads English | All texts are in one place, and a second language is complete | L |

## 3. More games and hardware

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `try-games` | Try the listed games for real: Counter-Strike 2, Dota 2, Team Fortress 2, Deadlock, Fortnite | Only Path of Exile 2 has been tried | Each is recognised, and its nearest servers answer | S |
| `more-servers` | More server lists | Riot and Blizzard games have none | Only addresses the maker stands behind, with their source | M |
| `fresh-servers` | Newer server addresses without a new version | Addresses change, those of Epic most often | A newer list can be loaded on request, and the built-in one stays as a fallback | M |
| `other-gpus` | Lower power limit on NVIDIA cards, and trying the PC page on real NVIDIA and Intel cards | Temperature is read for all brands, but was only seen on AMD | Tried on a real card of each kind | M |
| `ipv6` | Measure over IPv6 | Some providers and games use it, and netlane only sees IPv4 | Route, ping and server detection work with both | L |

## 4. Safety net

| Id | What | Why | Done when | Size |
|---|---|---|---|---|
| `windows-checks` | Automatic checks on real Windows | Mistakes only show on the owner's PC today | Every push is built and tested. Needs billing for GitHub Actions, or a public repository | S |
| `open-scenarios` | The scenarios that never ran on real Windows, see `docs/testing.md` | Game mode on Wi-Fi, refusing the administrator question, closing a program, tuning after a restart | All have a result | S |

## 5. Nice to have

Ideas that would make netlane better, but that nobody misses today. The most useful ones first. Take one, give it an id, and move it up when it gets real.

| Idea | What the player gets | Size | What it needs |
|---|---|---|---|
| Remember what to close | "Close the same programs as last time?" when a game starts, with one click | S | The list per game in the settings. Still asks every time |
| Ping on the icon | The icon beside the clock turns yellow or red when it lags | S | A few more pictures for the icon |
| When does it lag? | A picture of the day: good in the morning, bad at 8 in the evening. That is proof for the provider | M | Hourly figures in the history |
| Report for the provider | One page with dates, lag and lost data, to print or send | M | "When does it lag?" first |
| Weekly summary | "You played 12 hours, it lagged 4 times, less than last week" | S | Only the history |
| Small window on top | Ping and temperature in a corner while you play | M | A normal window above borderless games. Nothing is put into the game |
| FPS and stutter | Tells whether it was the internet or the PC | L | Windows' own event tracing, as PresentMon uses it. Needs administrator rights |
| Wi-Fi check | How strong the signal is, and whether 5 GHz would be better | M | Windows tells it. Useful only on Wi-Fi |
| Game profiles | Its own power limit and list of programs for each game | M | Settings per game |
| Warn about full memory | A message during the game when memory gets low, with what to close | S | The same messages as for lag |
| What starts with Windows | The list inside netlane, with how much each one takes | M | Reading the startup lists of Windows. Switching off stays in Windows |
| Disk check | Says when a download or a full disk makes the game stutter | M | Windows' counters for disks |
| Compare providers and VPNs | Keeps test results side by side, also after a restart | S | Saved test results |
| Other colours and bigger text | Easier to read from the sofa, or with weak eyes | S | A second set of colours, and a size switch |
| Setup from the Microsoft Store or winget | Installs and updates by itself, without the warning | M | Public releases, and for the Store an account |
| Icon and closing programs on Linux | The same comfort as on Windows | L | Every Linux desktop does it differently |

## Not planned

- **Frame limit through AMD's driver.** [AMD says](https://www.amd.com/en/resources/support-articles/faqs/DH-012.html) that it only works with DirectX 9 to 11 in full screen. Path of Exile 2 uses DirectX 12 or Vulkan and has a limit of its own, as most games do.
- **Own servers like ExitLag.** They cost money every month, and no code replaces them.
- **Fans, voltage and clock speeds of the graphics card.** A mistake can damage it.
- **Reading game memory, changing packets, ending programs by force.** Players could be banned for it.
- **"Boosters" without a measurable effect.** Every option needs a test that shows what it does.
