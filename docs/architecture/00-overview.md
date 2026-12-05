# 00 — Overview

## What we are building

`starter` is a sourdough starter that lives in your terminal and runs on real days. You feed it; if you forget, it goes hoochy and sour; if you forget for long enough, it dies. When it is ready (about a week from flour and water), you bake, and the loaf you get is a direct consequence of how you looked after it. Every loaf is kept in a breadbox and can be shared as a card.

The product has two faces:

1. **A full-screen TUI for people.** Running `starter` opens a kitchen with a living, bubbling jar. Feeding, baking and slicing all happen there. This is where the visual ambition lives.
2. **A headless command surface for everything else.** Shell prompts, scripts, screen readers and AI agents talk to the same starter through non-interactive subcommands with plain-text and JSON output.

## Design principles

1. **The picture is the simulation.** Bubble rate, rise height, dome shape, hooch depth and colour are all read from simulation state. Nothing on screen is decorative noise that contradicts the starter's real condition. Someone who knows sourdough should be able to diagnose the jar by looking at it.
2. **Simulated reality, in real time.** The target is a digital twin: if you mixed a real starter at the same moment, with the same flour, the same grams, the same kitchen temperature and the same feeding times, the jar on screen should track the jar on your counter. Nothing is sped up or softened for gameplay. Feeds use real grams and ratios, the kitchen temperature is the one you tell it, and a bake takes the real day or two a bake takes. Compression exists only in the clearly separate time-lapse mode. Where the science is uncertain (real starters vary a lot, and there is no controlled data on some things, such as death), the model follows the most reputable published timelines and says so.
3. **Fair real time.** Decline is slow and legible. Death takes about two weeks of total neglect on the counter and months in the fridge. The next danger threshold is always shown with a date. The fridge is the in-fiction vacation mode.
4. **Never in the way.** No network, no notifications by default, no red warnings in the prompt, no popups. The starter is warm and self-deprecating, never guilt-tripping.
5. **Deterministic everything.** The simulation is a pure function of saved state and elapsed time. Every loaf re-renders identically from its seed. This is what makes snapshot tests, time-lapse, README recordings and shareable loaves possible.
6. **Degrade, don't break.** Truecolor half-blocks on a modern terminal; a hand-tuned look at 256 and 16 colours; a monochrome art mode under `NO_COLOR`; plain text when there is no TTY.
7. **Local and private.** State is a few JSON files in the user's data directory. Nothing leaves the machine.

## Decision log

| # | Decision | Why | Source |
|---|---|---|---|
| D1 | Rust, with ratatui 0.30 + crossterm 0.29 | Instant startup, per-cell animation at 60 fps, single binary, existing effects ecosystem | Owner choice; research 02 |
| D2 | Human interface is a full-screen TUI | Owner choice | — |
| D3 | A headless command surface exists alongside the TUI | Prompt integration, agents and screen readers cannot use a TUI | Research 01 §8, 06 §2 |
| D4 | Starter is persistent and can die permanently; dried flakes are the only way back | Owner choice | Research 04 §3.3 |
| D5 | Baseline renderer is 24-bit colour with half blocks; image protocols are not used for the scene | Pixel-perfect on Windows Terminal, which has no Kitty graphics | Research 01 §0 |
| D6 | No emoji inside the animated canvas | Windows Terminal width mismatches shift the row | Research 01 §2.1 |
| D7 | First bake unlocks on real readiness (doubling within 6–8 h, repeatably). No day-7 gate and no tuning toward day 7: it lands wherever the same care would land a real starter, typically day 5–10, sometimes two weeks | Owner: "fully simulated reality" | Research 04 §2, §9 |
| D8 | Feeding needs are the real ones: about daily on the counter (twice daily speeds creation, as real guides recommend), about weekly in the fridge. Nothing is softened | Owner: "fully simulated reality" | Research 04 §2.1, §5 |
| D9 | The bake runs in real time: levain build, bulk, proof, optional overnight cold retard, about 45 minutes in the oven, cooling. You return for each step, as with a real loaf, and can bake a real one alongside | Owner: "fully simulated reality"; cold retard confirmed | Research 04 §6, §9 |
| D20 | Kitchen temperature, flour and gram amounts are real inputs supplied by the keeper; a "sync" action lets the keeper correct the model from what their real jar did | Makes the twin claim honest given real-world variance | — |
| D21 | Licence: MIT | Owner: any free open licence | — |
| D10 | The fridge slows the simulation roughly 10× and pauses streaks | Real practice, and the fair answer to holidays | Research 05 §1.3 |
| D11 | Simulation state is stored as a snapshot at a timestamp; every reader fast-forwards in memory | Lets `starter prompt` be read-only and lock-free | Research 05 §6 |
| D12 | Save files are JSON, written atomically under a file lock | The TUI, a prompt hook and an agent may touch the save at once | Research 02 §2.8 |
| D13 | jiff for time; UTC timestamps drive the simulation, local time only drives flavour | Bundled tz data on Windows; DST-safe | Research 02 §2.9 |
| D14 | Agents keep their *own* starter by default and cannot touch human-kept starters unless allowed | Owner intent ("take care of their own starter"); avoids agents altering the human's pet | — |
| D15 | Agent reminders come from a session-start command hook that prints nothing unless care is due | Instructions alone are not reliably followed; hooks fire before MCP is ready | Research 06 §4 |
| D16 | Agent-kept starters auto-fridge after 36 h without care | An agent only exists while its user runs it | Research 06 §4 |
| D17 | MCP server mode is deferred | A CLI already works in any agent with a shell, at no standing context cost | Research 06 §3 |
| D18 | Loaf cards export as ANSI, plain text, HTML, PNG and GIF; GIF uses the `gif` crate, not gifski | gifski's licence is unconfirmed | Research 02 §2.12 |
| D19 | No Claude or AI authorship credits anywhere in the repo | Owner instruction | — |

## Workspace layout

A Cargo workspace. The split exists so the simulation and renderer can be tested without a terminal, and so the same code could later run in a browser demo.

```
sourdough-cli/
├─ Cargo.toml                 workspace
├─ crates/
│  ├─ sourdough-sim/          pure simulation and loaf generation. No I/O, no clock, no terminal.
│  ├─ sourdough-store/        save files, locking, migrations, paths, config
│  ├─ sourdough-render/       pixel canvas, colour tiers, effects, scene painters. Writes into a ratatui Buffer; no terminal I/O.
│  ├─ sourdough-export/       loaf cards: ANSI, text, HTML, PNG, GIF
│  └─ starter/                the binary: clap, TUI app, headless commands, agent surface
├─ agents/                    keeper's guide and hook snippets (also embedded in the binary)
├─ tapes/                     VHS scripts for README recordings
└─ docs/
```

Dependency direction: `starter` → `export` → `render` → `sim`; `starter` → `store` → `sim`. `sim` depends on nothing project-internal.

| Crate | Key dependencies |
|---|---|
| `sourdough-sim` | `fastrand`, `serde`, `jiff` (types only) |
| `sourdough-store` | `serde_json`, `toml`, `directories`, `fs4`, `tempfile` |
| `sourdough-render` | `ratatui-core`, `tachyonfx`, `palette`, `colorgrad`, `fastnoise-lite`, `glam` |
| `sourdough-export` | `image`, `gif`, `fontdue`, `qrcode` |
| `starter` | `ratatui`, `crossterm`, `clap`, `jiff`, `termprofile`, `signal-hook`, `anyhow` |

ratatui and tachyonfx versions are pinned together (research 02 §2.3).

## Naming

- Binary: `starter`.
- Package name: `sourdough`, with the binary named `starter`. Checked on crates.io on 2026-12-05: `sourdough` and the `sourdough-*` names are free; `starter` is taken as a crate name, which is why the package is not called that. Homebrew, Scoop and winget are still to check before release.
- Data directory: resolved by `directories` (`%APPDATA%\sourdough` on Windows), overridable with `STARTER_HOME`.

## Open questions for the owner

Resolved on 2026-12-05: names (`starter` binary, `sourdough` package), readiness over a day-7 gate with full realism (D7–D9, D20), real overnight cold retard, agents may bake with their own starter, MIT licence.

Still open:

1. **Sound.** Recommended: none in v1 beyond an opt-in terminal bell when the oven timer finishes.
2. **Browser demo.** Ratzilla could put the live jar on a web page for the README. Unverified for a full app; proposed as a post-v1 experiment.

## Items to verify during build

Carried over from research; each has an owner milestone in [07](07-features-and-roadmap.md).

- Whether ratatui 0.30 wraps draws in synchronized output itself (affects whether we wrap manually).
- Whether Windows Terminal draws sextants and octants with built-in glyphs (affects the optional detail tier).
- `TestBackend` snapshot output and whether it includes styles (affects the snapshot serializer).
- Starship option for calling an executable without a shell hop.
- Which agent sandboxes block writes outside the workspace.
