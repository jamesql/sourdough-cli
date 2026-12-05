# 02 — Stack comparison (Rust chosen; Rust ecosystem in depth)

The owner has chosen **Rust**. Per the scope update, the cross-language comparison is kept short. Depth goes to the Rust crates the project would use.

Version numbers come from the crates.io / npm / PyPI / GitHub release APIs, queried on **2026-12-05**. The date after a crate is its last crates.io update.

---

## 1. Cross-language comparison (short)

| Stack | Rendering model | Full-frame per-cell animation | Windows quality | Startup | Single binary | Visual testing |
|---|---|---|---|---|---|---|
| **Rust: ratatui 0.30.2 + crossterm 0.29.0** | Immediate-mode. You rebuild a cell `Buffer` each frame; ratatui diffs it against the previous buffer and writes changes | Highest ceiling. Native code, no GC; you own the loop | Good. crossterm talks to the Win32 console API and VT ([crossterm windows.rs](https://docs.rs/crate/crossterm/latest/source/src/terminal/sys/windows.rs)). Known gotcha: duplicate key events ([ratatui FAQ](https://ratatui.rs/faq/)) | Native, near-instant (a Rust TTE port shows 0.8 ms to first char ([ttfx](https://raw.githubusercontent.com/omacom/ttfx/master/README.md))) | Yes; static exe | `TestBackend` + `insta` snapshots; VHS |
| **Go: Bubble Tea v2.2.0 + Lip Gloss v2.1.1** | Elm architecture (Model/Update/View). v2 "Cursed Renderer" modelled on ncurses ([Charm v2 blog](https://charm.land/blog/v2/)) | Good; GC pauses are rarely visible at 30–60 fps (unverified) | Good (Charm ships Windows binaries widely) | Fast native start (unverified figure) | Yes; `go install`, GoReleaser covers Homebrew/Scoop/winget ([GoReleaser winget](https://goreleaser.com/customization/winget)) | VHS (Charm's own), `teatest` (unverified current name) |
| **TS: Ink 8.0.0 (React)** | React reconciler to a string. Throttled redraw around 30 fps by default, `maxFps` configurable ([OpenReplay](https://blog.openreplay.com/opentui-alternative-ink/)) | Weakest for per-cell full-frame animation | OK via Node | Node startup tens of ms; `bun --compile` hello world is about 50–90 MB ([Bun docs](https://bun.com/docs/compiler/executables)) | Bun compile or npm | ink-testing-library |
| **TS/Zig: OpenTUI 0.9.13** | Zig core over FFI with React/Solid reconcilers; needs Bun ≥ 1.3 or Node ≥ 26.4 with `--experimental-ffi` ([OpenTUI README](https://raw.githubusercontent.com/anomalyco/opentui/main/README.md)) | High (native core); "removes the 32 FPS cap" per a third-party guide ([Better Stack](https://betterstack.com/community/guides/scaling-nodejs/opentui-react/)) | Unverified | Bun start | Bun compile | Unverified |
| **Python: Textual 8.2.8 / Rich 15.0.0** | Retained widget tree, CSS layout, compositor | Lowest raw ceiling. Python TTE is 174–1,387× slower than its Rust port ([ttfx](https://raw.githubusercontent.com/omacom/ttfx/master/README.md)) | Good | ~66 ms just to first char for TTE ([ttfx](https://raw.githubusercontent.com/omacom/ttfx/master/README.md)); full Textual import is heavier (unverified) | Hard (PyInstaller/uv tool) | Textual `pilot` + SVG snapshots (unverified detail) |
| **C: notcurses 3.0.17** | Planes, pixel blitters (sixel/kitty), very feature-rich | Very high | **Poor/partial Windows support** (unverified current state) | Native | Shared lib dependency | — |

**Paragraph per alternative**

- **Go / Charm** is the closest runner-up. Bubble Tea, Lip Gloss and Bubbles v2 went stable on 23 Feb 2026, the first breaking changes in six years, with import paths moved to `charm.land` and `View()` returning a `tea.View` struct ([Charm v2 blog](https://charm.land/blog/v2/); [release notes](https://newreleases.io/project/github/charmbracelet/bubbletea/release/v2.0.0)). It has the best batteries-included polish, VHS and GoReleaser. It lacks a tachyonfx equivalent. Harmonica (springs) has had no release since v0.2.0 in April 2022 (GitHub API).
- **Ink** is excellent for forms and lists, not for 60 fps pixel art. Startup and binary size are worse for a pet you poke many times a day.
- **OpenTUI** is promising and powers OpenCode in production per its README, but it is pre-1.0, Bun-coupled and has unverified Windows quality.
- **Textual** is the best widget framework of the lot, but Python start-up and distribution hurt a "starts instantly, many times a day" pet.
- **notcurses** is the most capable graphically, but weak on Windows, which is disqualifying for this owner.

**Ranked recommendation**: 1. Rust (ratatui + crossterm + tachyonfx), 2. Go (Bubble Tea v2), 3. OpenTUI, 4. Python Textual, 5. Ink. **Is Rust the wrong choice?** I found no strong reason. Its costs are slower compile times and a steeper learning curve (general, unverified figures), and a smaller "one obvious way" UI layer than Charm. None of them threatens the visual goals.

---

## 2. Rust ecosystem in depth

### 2.1 Version table (crates.io, 2026-12-05)

| Area | Crate | Version | Last update | Notes |
|---|---|---|---|---|
| TUI framework | `ratatui` | 0.30.2 | 2026-06-19 | MSRV 1.86, edition 2024 ([0.30 highlights](https://ratatui.rs/highlights/v030/)) |
| | `ratatui-macros` | 0.7.2 | 2026-06-19 | |
| Backend | `crossterm` | 0.29.0 | 2025-04-05 | OSC52 clipboard, keyboard-enhancement query ([changelog via docs.rs](https://docs.rs/crate/crossterm/latest)) |
| | `termwiz` | 0.23.3 | 2025-03-20 | WezTerm's library; alternative backend |
| | `termion` | 4.0.6 | 2025-11-21 | Unix only, no Windows |
| Effects | `tachyonfx` | 0.25.2 | 2026-09-06 | 50+ effects, DSL, FTL editor ([README](https://docs.rs/crate/tachyonfx/latest/source/README.md)) |
| | `aisling` | 0.4.3 | 2026-12-02 | 46 text effects, 80+ loaders, image transitions; renderer-agnostic ([docs.rs](https://docs.rs/crate/aisling/latest)) |
| Images | `ratatui-image` | 12.0.0 | 2026-12-04 | Sixel/Kitty/iTerm2 + halfblocks; Chafa feature ([README](https://docs.rs/crate/ratatui-image/latest/source/README.md)) |
| Widgets | `tui-big-text` | 0.8.10 | 2026-09-24 | Big text via font8x8 (unverified detail) |
| | `throbber-widgets-tui` | 0.11.1 | 2026-06-19 | |
| | `tui-rain` | 1.0.1 | 2024-11-29 | Rain widget |
| Colour | `palette` | 0.7.7 | 2026-08-02 | Colour spaces incl. Oklab, conversions |
| | `colorgrad` | 0.9.0 | 2026-09-28 | Gradients, presets, CSS gradient parsing |
| | `csscolorparser` | 0.9.2 | 2026-11-19 | |
| | `termprofile` | 0.2.5 | 2026-10-28 | Terminal colour-support detection |
| | `supports-color` | 3.0.2 | 2024-11-26 | Older, widely used |
| Noise | `noise` | 0.9.0 | 2024-03-23 | Perlin/Simplex/Worley/fBm; stale but stable |
| | `fastnoise-lite` | 1.1.1 | 2024-03-05 | Port of FastNoise Lite (OpenSimplex2, cellular, domain warp) |
| | `libnoise` | 1.2.0 | 2025-04-29 | |
| | `noise-functions` | 0.8.5 | 2026-04-18 | Small, fast |
| Easing/springs | `simple-easing` | 1.1.2 | 2026-11-16 | Penner easings as fns |
| | `easer` | 0.3.0 | 2022-08-30 | Penner easings |
| | `tween` | 2.2.0 | 2026-02-24 | Tweening for games |
| | `damped-springs` | 1.0.0 | 2026-01-26 | Low downloads (≈2.8k) |
| | `keyframe` | 1.1.1 | 2022-07-11 | Stale |
| Maths | `glam` | 0.34.3 | 2026-11-08 | Vec2 for particles |
| RNG | `rand` | 0.10.4 | 2026-11-15 | |
| | `fastrand` | 2.5.0 | 2026-07-19 | Tiny, seedable; good for deterministic replays |
| CLI | `clap` | 4.6.10 | 2026-11-24 | derive API |
| Persistence | `serde` | 1.0.229 | 2026-07-18 | |
| | `serde_json` | 1.0.154 | 2026-10-11 | |
| | `toml` | 1.2.3 | 2026-11-25 | Config |
| | `ron` | 0.12.3 | 2026-10-28 | Human-friendly save format |
| | `directories` | 6.0.0 | 2025-01-12 | ProjectDirs (config/data dirs per OS) |
| | `etcetera` | 0.11.0 | 2025-10-28 | XDG-on-macOS option |
| | `dirs` | 7.0.0 | 2026-09-05 | |
| | `fs4` | 1.1.1 | 2026-12-02 | Cross-platform file locks |
| | `fd-lock` | 4.0.4 | 2025-03-10 | |
| | `atomicwrites` | 0.4.4 | 2024-09-19 | Atomic rename writes |
| | `tempfile` | 3.27.0 | 2026-03-11 | |
| Time | `jiff` | **1.1.0** | 2026-12-02 | Now ≥ 1.0 |
| | `chrono` | 0.4.45 | 2026-06-04 | |
| | `time` | 0.3.55 | 2026-08-01 | |
| | `humantime` | 2.4.0 | 2026-07-02 | "3h 12m ago" formatting |
| Export | `image` | 0.25.10 | 2026-03-10 | PNG encode |
| | `png` | 0.18.1 | 2026-02-14 | |
| | `gif` | 0.14.2 | 2026-04-09 | GIF encode |
| | `fontdue` | 0.9.5 | 2026-10-19 | Font rasteriser |
| | `ab_glyph` | 0.2.32 | 2025-09-28 | Font rasteriser |
| | `tiny-skia` | 0.12.0 | 2026-02-02 | 2D raster |
| | `resvg` | 0.50.0 | 2026-11-11 | SVG render |
| | `qrcode` | 0.15.0 | 2026-11-19 | QR for gift codes |
| | `base64` | 0.23.1 | 2026-08-04 | Gift codes |
| | `flate2` / `zstd` | 1.1.11 / 0.14.5 | 2026-11 | Compress gift codes |
| Testing | `insta` | 1.49.0 | 2026-10-03 | Snapshot testing |
| | `insta-cmd` | 0.7.0 | 2026-06-14 | Snapshot CLI output |
| | `assert_cmd` | 2.2.2 | 2026-05-11 | |
| | `trycmd` / `snapbox` | 1.2.1 / 1.2.2 | 2026 | CLI transcript tests |
| | `vt100` | 0.18.1 | 2026-10-19 | Parse ANSI output into a screen grid; test what was *emitted* |
| Errors | `anyhow` / `thiserror` / `color-eyre` | 1.0.105 / 2.0.21 / 0.6.5 | | |
| Signals | `ctrlc` / `signal-hook` | 3.5.4 / 0.4.6 | 2026 | |
| System | `sysinfo` / `uptime_lib` / `os_info` / `whoami` / `sys-locale` | 0.40.5 / 0.3.2 / 3.15.0 / 2.1.3 / 0.3.2 | | Real-world tie-ins |
| Git | `gix` / `git2` | 0.91.0 / 0.21.0 | 2026 | `gix` is pure Rust; `git2` binds libgit2 (C) |
| Notifications | `notify-rust` | 4.19.0 | 2026-11-08 | Desktop notifications incl. Windows toasts (unverified) |
| Audio | `rodio` | 0.23.0 | 2026-10-11 | Optional |
| MCP | `rmcp` (official SDK) | 3.12.1 | 2026-12-02 | See 06 |
| Distribution | `cargo-dist` | 0.34.0 | 2026-11-02 | |
| | `cargo-binstall` | 1.29.0 | 2026-11-28 | |

### 2.2 ratatui vs driving crossterm directly vs others

**ratatui 0.30**
- 0.30 split the crate into `ratatui-core`, `ratatui-widgets`, `ratatui-crossterm`, `ratatui-termion`, `ratatui-termwiz` and `ratatui-macros`. It added `ratatui::run()`, `no_std` for the core, and feature flags `crossterm_0_28` / `crossterm_0_29` (latest is the default). MSRV is 1.86 ([0.30 highlights](https://ratatui.rs/highlights/v030/)).
- Layout: constraint-based `Layout` (Length/Min/Max/Percentage/Ratio/Fill) with a layout cache that's on by default (same source). This suits responsive layouts at different terminal sizes.
- Canvas with `Marker::{Braille, HalfBlock, Quadrant, Sextant, Octant, …}` ([docs](https://docs.rs/ratatui/latest/ratatui/symbols/enum.Marker.html)).
- Custom widgets: implement `Widget`/`StatefulWidget` and write directly into `Buffer` cells. A "pixel canvas" widget that packs a `Vec<Rgb>` into half-block cells is about 50 lines (my estimate).
- **Synchronized output**: the 0.30 highlights don't mention ratatui wrapping draws in mode 2026 itself. Plan to wrap `terminal.draw()` with crossterm's `BeginSynchronizedUpdate`/`EndSynchronizedUpdate` (unverified whether ratatui already does this internally).
- Ecosystem: tachyonfx, ratatui-image, tui-big-text, `ratzilla` 0.3.1 (ratatui → WebAssembly in the browser), `ratatui-wgpu` 0.6.0 (GPU backend). **Ratzilla could put the same jar on a project website**, which is useful for the README and shareability (design idea; feasibility unverified for the full app).

**Driving crossterm directly**
- Pros: total control over byte output (e.g. custom diffing that coalesces SGR, so fewer bytes per frame); no framework constraints.
- Cons: you reimplement layout, the widget buffer and diffing. tachyonfx needs a ratatui `Buffer`.
- **Hybrid** (recommended pattern, design opinion): ratatui for layout and chrome, plus a custom widget that rasterises the pixel scene into the buffer. This keeps tachyonfx compatibility while giving the scene full control.

**Other Rust TUI options**
- `iocraft` 0.9.6: React-like declarative components.
- `cursive` 0.21.1: retained, dialog-oriented; last update Aug 2024.
- `r3bl_tui` 0.7.8, `rat-salsa` 4.0.6 (event loop + widgets on ratatui).
- `termwiz`: a lower-level surface/diff model from WezTerm.
- None beats ratatui for animation plus ecosystem. ratatui has about 79M downloads vs cursive about 2.3M (crates.io).

### 2.3 tachyonfx (effects)
- Effects run on cells **after** widgets render, are stateful (create once, process each frame with elapsed `Duration`), and compose ([README](https://docs.rs/crate/tachyonfx/latest/source/README.md)).
- Catalogue: colour (`fade_from/to`, `paint`, `hsl_shift`, `saturate`, `lighten`, `darken`), text/motion (`coalesce`, `dissolve`, `evolve`, `slide_in/out`, `sweep_in/out`, `explode`, `expand`, `stretch`), control (`parallel`, `sequence`, `repeat`, `ping_pong`, `delay`, `freeze_at`, `remap_alpha`), spatial patterns (`Radial`, `Diamond`, `Spiral`, `Diagonal`, `Checkerboard`, `Sweep`, `Wave`, `Dissolve`, `Combined`, `Blend`, `Inverted`), geometry (`translate`). `CellFilter` targets subsets (e.g. only text cells, only a colour).
- DSL: `EffectDsl::new().compiler().compile("fx::dissolve(500)")`. Effects could live in data files and be tweaked in the [FTL editor](https://junkdog.github.io/tachyonfx-ftl/) without recompiling.
- Has a `ratatui-next-cell` feature to track ratatui cell changes (same source). **Pin tachyonfx and ratatui versions together.**

### 2.4 ratatui-image
- Picker detection: env guess, then terminal queries. `Picker::from_query_stdio()` for the real app, `Picker::halfblocks()` for tests. Stateless `Image` (pre-encoded, cheap) vs `StatefulImage` (resizes/encodes at render; offload to a thread) ([README](https://docs.rs/crate/ratatui-image/latest/source/README.md)).
- Windows Terminal is not in its tested table (same source). Older versions noted that on Windows a font-size constructor was "the only way to create a picker" ([5.0.0 source](https://docs.rs/ratatui-image/5.0.0/src/ratatui_image/picker.rs.html)), which may have changed.
- Its default `chafa-dyn` feature dynamically links libchafa (C) (same source). **On Windows, disable default features** to avoid a native dependency (unverified exact feature names beyond those listed).

### 2.5 Colour and gradients
- `palette` for conversions (sRGB ↔ linear ↔ Oklab/Oklch) and mixing. `colorgrad` for multi-stop gradients (crust browning: pale cream → golden → mahogany → near-black; oven heat ramp). Downsampling to 256 colours: compute in Oklab and pick the nearest xterm-256 entry (general technique; no specific crate verified).

### 2.6 Noise
- `fastnoise-lite` gives OpenSimplex2, cellular (Worley, good for crumb cells!) and domain warp in one crate. Crumb = Worley/cellular noise with thresholds and per-cell size variance driven by the simulation. `noise` is the classic, but its last release was March 2024.

### 2.7 CLI: clap 4.6
- Derive API subcommands (`starter feed`, `starter status --json`, …). No subcommand → launch TUI. `clap_complete` for shell completions (unverified current version). clap handles Windows argument quoting correctly (general).

### 2.8 State persistence
- Location: `directories::ProjectDirs::from("", "", "sourdough")` → `%APPDATA%\sourdough\data` on Windows, `~/Library/Application Support/...` on macOS, `$XDG_DATA_HOME/...` on Linux (standard behaviour of `directories`; exact subpaths unverified).
- Format: serde + RON/JSON/TOML. **Atomic writes** (write temp + rename) plus a **file lock** (`fs4`). Both matter because the TUI, a shell-prompt hook and an AI agent may touch the same save file at once (see 05/06).
- Windows caveat: rename-over-existing is atomic via `MoveFileEx(REPLACE_EXISTING)`, which `std::fs::rename` uses, but antivirus or indexer locks can cause transient failures, so retry briefly (unverified frequency).

### 2.9 Time: jiff vs chrono vs time
- **jiff 1.1.0** (now past 1.0). It separates absolute (`Timestamp`, `Zoned`) and civil times, embeds the IANA tz database when the platform lacks one (i.e. Windows), does DST-aware calendar arithmetic, and serialises time zones losslessly via RFC 9557 ([jiff COMPARE.md](https://raw.githubusercontent.com/BurntSushi/jiff/master/COMPARE.md); [DESIGN.md](https://raw.githubusercontent.com/BurntSushi/jiff/master/DESIGN.md)). The comparison docs are written by jiff's author, so read them as the maintainer's view.
- chrono needs `chrono-tz`/`tzfile` for IANA zones and "cannot produce calendar durations between two time zone aware datetimes" (per jiff's docs).
- **Recommendation**: jiff. The game needs (a) monotonic-ish elapsed time between saves, using `Timestamp` (UTC) for simulation, and (b) local civil time for time-of-day and seasonal flavour (sunrise jar, midnight feeds, holidays), using `Zoned`.
- **Clock-tampering**: users can change the system clock. Store the last-seen timestamp and treat backwards jumps as zero elapsed time (design note).

### 2.10 Snapshot testing of visual output
- **ratatui `TestBackend`**: render into an in-memory buffer and assert or snapshot it. In 0.30 its error type is `Infallible` ([0.30 highlights](https://ratatui.rs/highlights/v030/)). Combine with `insta` (`assert_snapshot!(terminal.backend())`), so diffs show up as text grids in review (common pattern, unverified exact Display impl).
- Snapshots capture symbols. Styles/colours need a custom serializer (e.g. dump fg/bg per cell) (unverified whether TestBackend's Display includes styles).
- **Determinism**: seed all RNGs (`fastrand::Rng::with_seed`) and inject a fake clock, so a frame at t = 1.234 s is reproducible. aisling advertises deterministic, seekable playback ([docs.rs](https://docs.rs/crate/aisling/latest)).
- **End-to-end**: `vt100` parses the raw byte stream into a screen. `insta-cmd`/`trycmd` cover non-interactive subcommands and `--json` output (important for the agent surface).
- `ratatui-testlib` 0.1.0 claims integration testing with Sixel (low adoption).

### 2.11 Terminal recording for the README
- **VHS** v2.0.0 (released 2026-12-04, GitHub API). `.tape` scripts (`Output`, `Set FontSize`, `Type`, `Sleep`, `Hide/Show`, `Screenshot`, `Wait /regex/`) render to GIF/MP4/WebM/PNG frames or `.txt`/`.ascii` golden files. It needs ffmpeg and installs via winget/scoop on Windows. `vhs-action` keeps README GIFs current in CI ([VHS README](https://github.com/charmbracelet/vhs)). Whether v2 still needs ttyd is unverified.
- **asciinema** 3.2.0 (now a Rust crate) records `.cast` files. **agg** 1.9.0 (Rust) converts casts to GIFs with gifski, has swash/resvg renderers, themes and font fallback, and is GPL-3.0 ([agg README](https://github.com/asciinema/agg)). GPL matters if code were reused in-app. Running it as an external tool is fine.
- A **time-lapse/demo mode** (owner requirement) doubles as a deterministic recording script for VHS.

### 2.12 Shareable output from Rust (PNG/GIF)
- **ANSI text card**: emit the card as SGR text, copy-pasteable into terminals. Also export **plain Unicode** (no colour) and **HTML** (`<span style>`) variants.
- **PNG**: rasterise each cell using a bundled monospace font with `fontdue`/`ab_glyph`, or draw half-block "pixels" directly as rectangles, which needs no font at all for the art region. Encode with `image`/`png`. Half-block art can be exported pixel-perfect at any scale this way.
- **GIF**: same rasteriser per frame plus the `gif` crate (palette per frame). Agg's approach shows feasibility with gifski for quality ([agg](https://github.com/asciinema/agg)). Note gifski is AGPL/commercial (unverified licence; check before linking).
- Bundling a font: licence matters (e.g. Cascadia Code is OFL (unverified)). OFL allows embedding.

### 2.13 Distribution
- **cargo-dist 0.34.0** generates CI that builds per-target archives plus installers: **shell** (`curl | sh`), **powershell** (`irm | iex`), **npm**, **Homebrew**, **MSI**. **Winget is listed only as a "future installer"; Scoop is not mentioned** ([cargo-dist installers](https://axodotdev.github.io/cargo-dist/book/installers/index.html)).
- **cargo-binstall 1.29.0** downloads prebuilt binaries for `cargo binstall sourdough` (it can read cargo-dist release artefacts; unverified integration detail).
- **winget**: the first submission to `microsoft/winget-pkgs` is manual. After that, `winget-releaser` (wrapping the Rust CLI **Komac**) updates versions. It needs a classic PAT with `public_repo` and a fork ([winget-releaser summary](https://dev.to/feed/4n6h4x0r); [Komac](https://raw.githubusercontent.com/russellbanks/Komac/main/README.md)).
- **Scoop**: a JSON manifest in your own bucket repo (no source found for automation specific to Rust; unverified).
- **Name collision check**: verify `starter`/`sourdough` names on crates.io, Homebrew, Scoop and winget before committing (not done here).
- Windows binaries: unsigned exes trigger SmartScreen warnings (general knowledge, unverified for current Windows 11 behaviour). Consider signing later.

### 2.14 Windows-specific caveats (Rust)
1. Filter `KeyEventKind::Press` ([ratatui FAQ](https://ratatui.rs/faq/)).
2. Avoid native C dependencies (libchafa, libgit2 via `git2`). Prefer `gix`, or `git` CLI shell-outs, for repo activity.
3. Console code page/UTF-8: crossterm writes via WriteConsoleW / VT, so UTF-8 output generally works in WT. In conhost legacy mode, glyph support is font-bound (unverified detail).
4. Startup cost: avoid synchronous terminal queries with long timeouts on Windows. WT answers DA1/DECRQM quickly, but conhost may not answer some queries (unverified).
5. Paths: use `directories`; never hardcode `~`.
