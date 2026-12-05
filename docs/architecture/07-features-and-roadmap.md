# 07 — Features and roadmap

What is in v1, what waits, and the order to build it. The full brainstorm with sources is in [research 05](../research/05-features-and-easter-eggs.md); this document is the selection.

## 1. Feature tiers

### Core (v1)

| Feature | Spec |
|---|---|
| Living jar in a full-screen kitchen | [02](02-rendering.md) §4, [03](03-tui.md) |
| Real-time simulation with the week-one arc, hooch, decline and death | [01](01-simulation.md) |
| Feed, stir, discard, pour hooch, fridge and counter | [01](01-simulation.md) §4 |
| Forecast with dates for the next peak and the next danger | [01](01-simulation.md) §6 |
| Real-time bake across a day or two, slice reveal, verdict with causes | [04](04-bake-and-loaf.md) |
| Breadbox with rotating loaf and crumb view | [04](04-bake-and-loaf.md) §5 |
| Loaf cards: ANSI, text, HTML, PNG, GIF | [04](04-bake-and-loaf.md) §6 |
| Dried flakes, permanent death, memorial | [01](01-simulation.md) §6 |
| Multiple starters, gift codes, lineage names | [05](05-cli-and-data.md) §6 |
| Headless commands with `--json` and `--text` | [05](05-cli-and-data.md) |
| Prompt integration | [05](05-cli-and-data.md) §5 |
| Agent caretakers: actor identity, hint, setup, journal, guide | [06](06-agent-caretakers.md) |
| Time-lapse and scripted demo | §3 below |
| `starter doctor` | [02](02-rendering.md) §2 |
| Moods and the phrase bank | [03](03-tui.md) §5 |
| Feed streaks (fridge days count) | [01](01-simulation.md) §7 |

### Nice to have (v1 if time allows, otherwise v1.x)

- Personality traits with visible quirks (the dramatic starter's oversized false rise).
- Time-of-day window light (cosmetic only; temperature is always the keeper's real input).
- Sync from your real jar (`starter sync`), and a bake-along recipe sheet in grams.
- Achievements, shown only as quiet badges inside the TUI.
- Discard recipes as small collectibles (pancakes, crackers).
- Opt-in OS reminder at predicted peak, default off, with quiet hours.
- Units and locale (grams or cups, °C or °F).
- Local bake-off view by keeper.

### Later

- MCP mode and a packaged agent skill.
- Browser demo of the live jar.
- Opt-in sound.
- Static high-resolution loaf portrait via Sixel/Kitty where supported.

## 2. Easter eggs

Small, cheap, and never in the way. Each is a few lines once the core exists.

| Trigger | What happens |
|---|---|
| `starter fed`, `starter feeed` | The jar burps |
| `starter pet` | Purring bubbles: "It's yeast, but thank you." |
| `starter float` | A float-test scene that is sometimes wrong, then explains why bakers stopped trusting it |
| `starter hooch --drink` | "Please don't." |
| `starter boudin` | Claims descent from an 1849 San Francisco starter, then admits it's lying |
| `starter banana` | Pandemic mode: a banana bread instead |
| `starter library` | A nod to the sourdough library in Belgium |
| Konami code in the kitchen | Disco oven |
| Name it "Clint Yeastwood" | A tiny cowboy hat on the lid. A handful of other pun names get props. |
| Open at 03:14 | Pi loaf scoring pattern available for the day |
| Starter's birthday | Candle on the lid; the label gets confetti |
| 1,000 feeds | The jar turns gold: it is now a "mother" |
| Clock jumped forward a lot | "This starter seems to have aged unusually fast…" |
| Computer uptime longer than starter age | A one-off remark comparing the two |
| `STARTER_THEME=1849` | Sepia gold-rush palette |
| World Bread Day, Halloween, midwinter | Seasonal scoring pattern and window dressing |
| Hidden aliquot-jar view | The baker's rise-tracking trick, as a tiny second jar |

Deliberately excluded: anything that judges productivity from git activity; reading battery or CPU temperature; any notification that is on by default.

## 3. Time-lapse and demo

- `starter timelapse` builds a throwaway store in memory, a `VirtualClock`, and a script of actions, then plays the TUI at `--speed` (default: one day in 20 seconds).
- Built-in scripts: `week` (adoption to first bake, including the false rise and quiet period), `neglect` (a mature starter left to die), `rescue` (neglect then revival), `demo` (a 60-second highlight reel).
- Seeded and deterministic, so the same script produces the same frames. It is the source for README recordings and the first-run tutorial ("watch a week in a minute").
- `--kiosk` loops forever.
- It never reads or writes real saves.

## 4. Milestones

The order front-loads the visual risk: if the jar does not look remarkable in a real terminal, nothing else matters.

| # | Milestone | Delivers | Exit test |
|---|---|---|---|
| M0 | Skeleton | Workspace, CI on Windows, macOS and Linux, name checks, `starter doctor` | `doctor` prints correct caps on Windows Terminal |
| M1 | **The jar** | PixelCanvas, colour tiers, frame loop, jar scene driven by a hand-set `Observation`, debug sliders | The jar at 100×30 in Windows Terminal makes someone say "that's a terminal?"; 60 fps headroom measured |
| M2 | Simulation | `sourdough-sim` with all calibration scenarios passing; `observe` wired to the jar; virtual clock | C1–C10 green; a time-lapse of the week looks right |
| M3 | Care loop | Store, locking, kitchen screen, feed overlay, actions, forecast, headless `status`/`feed`, prompt | A starter survives a real week across TUI, CLI and prompt use |
| M4 | The bake | Real-time bake stages, loaf mapping, crust and crumb generators, slice reveal, breadbox | Five different care histories give five visibly different loaves |
| M5 | Lifecycle | Death and memorial, flakes, multiple starters, gift codes | Round-trip a gift code between two machines |
| M6 | Sharing | Card exporters, `starter card`, clipboard copy | PNG and GIF look right in a chat client and on GitHub |
| M7 | Agents | Actor identity, permissions, `agent hint/setup/guide`, journal, auto-fridge | An agent in each supported tool keeps a starter for a week unprompted |
| M8 | Release | Time-lapse scripts, VHS tapes, README recordings, installers, easter eggs | A stranger installs it on Windows in one command |

Verification items from [00](00-overview.md) are resolved in M1 (synchronized output, snapshot styles, fine glyphs on Windows Terminal), M3 (prompt speed on Windows, Starship invocation) and M7 (sandbox write behaviour).

## 5. Testing

| Layer | Approach |
|---|---|
| Simulation | Calibration scenarios C1–C10 as tests; property tests (no state leaves its range; `advance` composes; determinism) |
| Loaf mapping | Table tests: named care histories produce the expected crumb type and attribute ordering |
| Rendering | `insta` snapshots of scenes at fixed seed, time, size and tier; tier and breakpoint matrix; frame-time budget test |
| Store | Concurrent writer test (many processes feeding at once: no corruption, all events logged); migration fixtures per version; refusal of newer versions |
| Headless CLI | `insta-cmd` / `trycmd` transcripts for every command in text and JSON; JSON validated against `starter schema`; exit-code table test |
| TUI | Drive `update` with scripted messages against `TestBackend`; `vt100` check that entering and leaving restores the terminal |
| End to end | The `week` time-lapse script runs headless in CI and must end in a bakeable starter |
| Visual review | VHS tapes regenerate README media in CI; a human looks at them before release |

## 6. Distribution

- `cargo-dist` for release archives and installers: shell, PowerShell, Homebrew tap, MSI.
- `cargo binstall` support through the same release artefacts; `cargo install` from source.
- winget: first submission by hand, then automated updates. Scoop: a manifest in a small bucket repository.
- No native C dependencies, so Windows builds stay simple.
- Windows binaries are unsigned at first and will trigger SmartScreen; signing is a post-launch task.

## 7. README media plan

Recorded with VHS from time-lapse scripts, so they regenerate when the art changes.

1. Hero: the jar bubbling, a feed, the rise to a dome (10 s loop).
2. The week in 20 seconds, including the false rise and the scare.
3. The bake: oven spring and the slice reveal.
4. A grid of loaf cards from different care histories.
5. The prompt segment changing over a day.
6. An agent's journal page.
