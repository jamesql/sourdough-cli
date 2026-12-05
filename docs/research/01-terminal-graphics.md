# 01 — Terminal graphics techniques

Research for the Sourdough Starter CLI. Scope: what a full-screen terminal app can render in 2026, what works on **Windows Terminal** (the owner's primary platform), macOS and Linux, and which effects suit a living sourdough jar, an oven and a crumb reveal.

Conventions: claims carry an inline source link. "(unverified)" means I could not confirm it from a source. Where sources disagree, I say so.

Scope update from the owner: the human interface is a **full-screen TUI**. So this file puts full-screen rendering, input, layout and scene transitions first. Inline scrollback animation gets a short section near the end.

---

## 0. TL;DR for the design author

1. **The baseline renderer should be 24-bit colour + half blocks (`▀` U+2580 / `▄` U+2584)**: each cell becomes 2 vertically stacked "pixels", each with its own full colour (fg + bg). That is the best colour resolution available without an image protocol, and it renders pixel-perfectly on Windows Terminal, which draws block elements itself ([WT 1.21 release notes](https://github.com/microsoft/terminal/releases/tag/v1.21.1272.0)).
2. **Use sextants/octants/braille only for monochrome detail layers** (outline, bubble specks, crumb holes). They give more spatial resolution but still only 2 colours per cell, and font support is patchy.
3. **Do not build the core experience on Sixel/Kitty/iTerm2 images.** Windows Terminal supports Sixel only (since 1.22), not Kitty graphics ([ucs-detect WT results](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)). Treat image protocols as an optional enhancement for static artwork (the loaf card) at most.
4. **Wrap each frame in synchronized output (DEC mode 2026)**. Windows Terminal, kitty, WezTerm, Alacritty, Ghostty, foot and iTerm2 support it, and terminals that don't simply ignore it ([contour vt-extensions spec](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md)).
5. **Aim for 30 fps for ambient animation and 60 fps for short bursts.** Use diff-based rendering (ratatui does this), and drop to a much lower rate or a static frame when idle or when reduced motion is requested.

---

## 1. Colour

### 1.1 Depths and escape sequences

| Depth | Foreground / background SGR | Notes |
|---|---|---|
| 16 colours | `ESC[30–37m` / `ESC[40–47m`, bright `ESC[90–97m` / `ESC[100–107m` | Actual RGB comes from the user's theme. You can't control the hue. |
| 256 colours | `ESC[38;5;Nm` / `ESC[48;5;Nm` | 0–15 = theme colours, 16–231 = 6×6×6 cube, 232–255 = 24-step grey ramp |
| 24-bit truecolor | `ESC[38;2;R;G;Bm` / `ESC[48;2;R;G;Bm` | Exact RGB. Needed for smooth gradients (oven glow, crust browning). |

### 1.2 Detecting support

- **`COLORTERM=truecolor` or `24bit`** is the de facto signal. VTE, Konsole and iTerm2 set it ([termstandard/colors](https://github.com/kurahaupo/termstandard-colors)). There is **no reliable terminfo flag** in widespread use. The ncurses `RGB` capability exists but is rarely present (same source).
- **Windows Terminal supports 24-bit colour, but this "could not be detected by XTGETTCAP, DECRQSS, or COLORTERM"** ([ucs-detect WT 1.24.11321.0](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)). Practical implication: on Windows you must assume truecolor (detect `WT_SESSION` env var (unverified as a documented contract, but widely used), or simply default to truecolor on Windows 10 1703+).
- **Windows console (conhost)** gained 24-bit colour in Insider build 14931, which shipped in the Windows 10 Creators Update (1703). Apps must opt in with `SetConsoleMode(... ENABLE_VIRTUAL_TERMINAL_PROCESSING)` ([Microsoft devblog 2016](https://devblogs.microsoft.com/commandline/24-bit-color-in-the-windows-console/); [Console VT sequences docs](https://learn.microsoft.com/en-us/windows/console/console-virtual-terminal-sequences)). crossterm does this for you.
- **Windows Terminal has been the default console host on Windows 11 since 22H2** (Oct 2022, requires WT ≥ 1.15) ([devblog](https://devblogs.microsoft.com/commandline/windows-terminal-is-now-the-default-in-windows-11/)). So conhost is now an edge case, though it still appears when users have changed the default or run old Windows 10 builds.
- **macOS Terminal.app gained 24-bit colour in macOS 26 Tahoe** (announced at WWDC 2025) ([MacRumors](https://www.macrumors.com/2025/06/16/apples-terminal-app-macos-tahoe/)). Earlier versions are 256-colour only ([Apple discussions](https://discussions.apple.com/thread/250459018)). The `treemd` crate's detection keys on `TERM_PROGRAM=Apple_Terminal` plus macOS ≥ 26 ([treemd source](https://docs.rs/crate/treemd/latest/source/src/tui/terminal_compat.rs)). **On pre-Tahoe Terminal.app, sending 24-bit SGR produces wrong colours**, so you must downsample.
- **Active query**: set a colour, then query it back with DECRQSS. This is more reliable but supported by few terminals ([termstandard/colors](https://github.com/kurahaupo/termstandard-colors)). Querying adds latency at startup, so it should be bounded by a short timeout (design note, unverified figure: tens of ms).
- **OSC 10/11 queries** (`ESC]11;?ESC\`) return the terminal's default background colour. This lets you choose palettes for light vs dark themes. Windows Terminal supports them ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html); [WT 1.22 preview notes](https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-22-release)).
- Rust crates that encode this logic include `termprofile` 0.2.5 and `supports-color` 3.0.2 (versions from crates.io API, Dec 2026). The Go equivalent is Charm's colorprofile, used by Lip Gloss v2 (unverified detail).

### 1.3 Graceful degradation

- Downsample truecolor → 256 by nearest colour in a perceptual space (OKLab). Use the 24 greys for low-saturation colours. Treat 16-colour mode as a separate hand-authored palette, because theme colours are unknowable. Most libraries do nearest-match automatically (crossterm/ratatui don't downsample by themselves (unverified), whereas Lip Gloss does).
- Dithering (ordered/Bayer) during downsampling preserves gradients like oven glow at 256 colours. See §5.8.

### 1.4 NO_COLOR and friends

- **NO_COLOR** spec: software that adds colour by default "should check for a `NO_COLOR` environment variable that, when present and not an empty string (regardless of its value), prevents the addition of ANSI color." User config files and CLI flags should override it ([no-color.org](https://no-color.org/)).
- `FORCE_COLOR`, `CLICOLOR` and `CLICOLOR_FORCE` are competing conventions. no-color.org does not define precedence for them ([no-color.org](https://no-color.org/)).
- For a pet whose whole point is visuals, NO_COLOR should mean a **monochrome art mode** (shapes plus bold/dim/reverse), not a broken screen.

---

## 2. Sub-cell resolution

The character grid is coarse: roughly 2:1 tall cells. Block and dot characters subdivide a cell. **Key constraint: every cell has exactly one foreground and one background colour**, so any subdivision beyond 2 regions can show only 2 colours per cell.

| Technique | Code points | Pixels per cell | Colours per cell | Notes |
|---|---|---|---|---|
| Full block | `█` U+2588 | 1×1 | 1 | Universal |
| Half blocks | `▀` U+2580, `▄` U+2584 (also `▌` U+258C, `▐` U+2590) | 1×2 | **2 (both full colour)** | Square-ish pixels. **Best colour fidelity.** |
| Quadrants | U+2596–U+259F (`▖▗▘▙▚▛▜▝▞▟`) + halves | 2×2 | 2 | In Block Elements (U+2580–U+259F), so broadly supported |
| Sextants | U+1FB00–U+1FB3B (60 chars; the other 4 patterns reuse space, `▌`, `▐`, `█`) | 2×3 | 2 | Unicode 13 "Symbols for Legacy Computing" |
| Octants | U+1CD00–U+1CDE5 (230 chars; 26 patterns unified with existing chars) | 2×4 | 2 | Unicode 16 "Symbols for Legacy Computing Supplement" ([Wikipedia](https://en.wikipedia.org/wiki/Symbols_for_Legacy_Computing_Supplement); [L2/21-235 proposal](https://unicode.org/L2/L2021/21235-terminals-supplement-noattach.pdf)) |
| Braille | U+2800–U+28FF | 2×4 dots | 2 | Visible gaps between dots. Classic for plots (btop, drawille). |

Ratatui's `Canvas` exposes all of these as `Marker::{Dot, Block, Bar, Braille, HalfBlock, Quadrant, Sextant, Octant}`. Its docs warn that Sextant and Octant "are less widely supported than Braille" and show `�` where unsupported ([docs.rs ratatui Marker](https://docs.rs/ratatui/latest/ratatui/symbols/enum.Marker.html)).

### 2.1 Who renders what

- **Windows Terminal**: since 1.21, "Terminal now renders pixel-perfect block elements, box-drawing characters and PowerLine symbols". The setting is `{profile}.font.builtinGlyphs`, default `true` ([WT v1.21.1272.0 release](https://github.com/microsoft/terminal/releases/tag/v1.21.1272.0)). This means half blocks and quadrants tile seamlessly with no font gaps. Whether built-in glyphs also cover sextants/octants is **unverified**. A PR proposes pixel-perfect rendering of the 60 sextants U+1FB00–1FB3B ([microsoft/terminal PR #19841](https://gh.r-mj.com/microsoft/terminal/pull/19841), merge status unverified). Otherwise, the default font **Cascadia Mono/Code added quadrants, sextants and all 256 octants in release 2404.23** (April 2024) ([Cascadia Code 2404.23](https://devblogs.microsoft.com/commandline/cascadia-code-2404-23/)). So a default WT install very likely renders all of them (unverified for octants on older WT builds).
- **conhost**: block elements via font (Consolas/Cascadia). Expect gaps and line-spacing seams. Sextants/octants depend on font fallback, which conhost handles poorly (unverified).
- **macOS Terminal.app**: block elements render via the font (Menlo/SF Mono). Sextant/octant coverage depends on system font fallback (**unverified**). Treat as "may show tofu".
- **Konsole**: octants "render badly" with gaps and overlaps, as of March 2025 ([KDE bug 502208](https://bugs.kde.org/show_bug.cgi?id=502208)). VTE-based terminals rendered them correctly per the same report.
- **Font fallback mixing**: octants pulled from different fallback fonts may not fit together ([Cascadia issue #597](https://github.com/microsoft/cascadia-code/issues/597)).
- Chafa's maintainer held off on Unicode 16 symbol support until terminal/font support spreads ([chafa #201](https://www.github.com/hpjansson/chafa/issues/201)).
- **Width hazards**: Windows Terminal scored only 33.68% on wide-character width tests and 0% on VS-15 ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)). **Avoid emoji in the animated canvas.** Width disagreements between app and terminal shift every following cell on the row. Emoji in static UI chrome is lower risk, but still a risk.

### 2.2 Recommendation

- **Colour layer**: half blocks. Each "pixel" is fully coloured. The jar, starter body, oven glow and loaf colours live here.
- **Detail layer (optional)**: quadrants (safe), then sextants/octants behind capability detection plus a user toggle, for bubbles, crumb holes and flour specks drawn in 2 colours per cell.
- **Never require** octants for comprehension. Offer `--glyphs=basic|blocks|legacy` or similar (a design decision for later).

---

## 3. Image protocols

| Protocol | Format | Windows Terminal | Others |
|---|---|---|---|
| **Sixel** | DCS `ESC P q … ESC \`, palette-based bitmap | **Yes, since 1.22** (Preview Aug 2024; stable early 2025) ([WT 1.22 preview](https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-22-release); [WT 1.23 preview](https://devblogs.microsoft.com/commandline/windows-terminal-preview-1-23-release/)). Detected via DA1 attribute 4 ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)) | xterm (`-ti 340`), foot, mlterm, WezTerm, Konsole (buggy) ([ratatui-image README](https://docs.rs/crate/ratatui-image/latest/source/README.md)) |
| **Kitty graphics** | APC `ESC _G<k=v,...>;<base64>ESC \`, chunks ≤ 4096 bytes with `m=1`; PNG (`f=100`) or raw RGBA (`f=32`); animation frames; Unicode placeholders U+10EEEE ([kitty spec](https://sw.kovidgoyal.net/kitty/graphics-protocol/)) | **No** ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)) | kitty, Ghostty, Konsole, WezTerm, iTerm2, Warp, xterm.js, st (patched) per the kitty docs. Third-party tables rate WezTerm and Konsole "partial/experimental" ([kitty spec](https://sw.kovidgoyal.net/kitty/graphics-protocol/); [ratatui-image](https://docs.rs/crate/ratatui-image/latest/source/README.md)) |
| **iTerm2 inline images** | OSC 1337 `File=…` | No | iTerm2, WezTerm (most reliable protocol there per ratatui-image) |

Query support for kitty graphics by sending `a=q` followed by DA1 (`ESC[c`). If only the DA1 reply comes back, the protocol is unsupported ([kitty spec](https://sw.kovidgoyal.net/kitty/graphics-protocol/)).

**Assessment for this project**

- Images don't compose with cell-based effects (particles over an image, cell diffing). Sixel in particular is a full re-transmit per frame and is slow for animation (unverified as a WT benchmark; general property of Sixel being palette-encoded text).
- tmux and other multiplexers often break them ([Terminal Doom notes](https://awesome.ecosyste.ms/projects/github.com%2Fcryptocode%2Fterminal-doom)).
- They would make the *owner's own* terminal (Windows Terminal) look no better than block characters unless Sixel is used, and Sixel is the weakest of the three.
- **Verdict**: worth considering *only* for a static, high-resolution "loaf portrait" on the bake result screen or the share card, behind detection with a half-block fallback. `ratatui-image` 12.0.0 already does this. Its fallback "should work in all terminals" ([ratatui-image README](https://docs.rs/crate/ratatui-image/latest/source/README.md)). Notably, Windows Terminal is absent from its tested table.

---

## 4. Animation mechanics (full-screen)

### 4.1 Screen setup / teardown sequences

| Purpose | Enter | Leave |
|---|---|---|
| Alternate screen | `ESC[?1049h` | `ESC[?1049l` |
| Hide cursor | `ESC[?25l` | `ESC[?25h` |
| Synchronized update | `ESC[?2026h` (BSU) | `ESC[?2026l` (ESU) |
| Bracketed paste | `ESC[?2004h` | `ESC[?2004l` |
| SGR mouse | `ESC[?1000h ESC[?1006h` | `…l` |
| Focus events | `ESC[?1004h` | `ESC[?1004l` |
| Raw mode | termios / `SetConsoleMode` | restore |

- **Synchronized output**: query with DECRQM `ESC[?2026$p`. The reply `ESC[?2026;Ps$y` means not supported for Ps = 0 or 4, supported for 1 or 2 ([spec](https://github.com/contour-terminal/vt-extensions/blob/master/synchronized-output.md)). Supported: Windows Terminal, iTerm2, kitty, WezTerm, Alacritty, Ghostty, foot. VTE/GNOME Terminal is "not yet". Konsole is "unknown" (same source). ucs-detect confirms that WT 1.24 supports mode 2026 ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)). crossterm 0.29 exposes `BeginSynchronizedUpdate`/`EndSynchronizedUpdate` and a `sync_update` helper ([crossterm source](https://docs.rs/crate/crossterm/latest/source/src/command.rs)). It is safe to emit unconditionally: unsupported terminals ignore unknown private modes (general VT behaviour, unverified for conhost).
- **Diff-based rendering**: keep two cell buffers and emit only changed cells, with cursor moves and SGR changes coalesced. Ratatui does this per frame ([ratatui docs](https://ratatui.rs/)); Bubble Tea v2's "Cursed Renderer" is modelled on ncurses ([Charm v2 blog](https://charm.land/blog/v2/)). Full-screen per-cell animation (a bubbling jar) changes many cells per frame anyway, so the diff mostly saves work on static chrome.
- **Bandwidth arithmetic** (my estimate, unverified): an 80×40 half-block canvas = 3,200 cells. A truecolor cell with fg+bg changes costs roughly 40 bytes (`ESC[38;2;r;g;b;48;2;r;g;bm▀`), so roughly 128 KB per full repaint. At 30 fps that is about 3.8 MB/s. That is fine locally and too heavy over slow SSH. Mitigations: animate only regions, skip unchanged colour state, quantise colours slightly so more cells compare equal.
- **Frame rate**: 30 fps for ambient bubbling is plenty, and 60 fps helps fast motion (steam, sparks). Ink defaults to roughly 30 fps redraw throttling ([OpenReplay on Ink](https://blog.openreplay.com/opentui-alternative-ink/)). Ratatui has no cap; you drive the loop. **Idle throttling**: when nothing changes, block on input with a timeout instead of spinning.
- **Fixed timestep simulation**: decouple simulation ticks (e.g. 60 Hz physics) from render rate. Interpolate for smoothness. Base all motion on elapsed `Instant`, never on frame count, so slow terminals don't slow the simulation.

### 4.2 Input

- **Windows key events**: crossterm on Windows emits both Press and Release for every key, so the same `Event::Key` arrives twice. Filter on `KeyEventKind::Press` ([ratatui FAQ](https://ratatui.rs/faq/)).
- **Kitty keyboard protocol** (disambiguated keys, release events) is supported by Windows Terminal, with all 5 progressive flags ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)). This is not needed for a pet game. Plain keys suffice.
- **Mouse** (SGR 1006) is supported in WT. Clicking the jar to "poke" or "feed" is plausible.

### 4.3 Resize

- crossterm emits `Event::Resize(cols, rows)`. On Unix it comes from SIGWINCH; on Windows from console buffer-size events (unverified mechanism detail). Re-layout on resize, then force a full redraw. Ratatui's `Terminal::autoresize` handles the buffer side (unverified API name in 0.30).
- Design layouts for breakpoints. Suggested (design opinion): **minimum 60×20** (show "make the window bigger" plus a tiny jar below this), **comfortable 100×30**, **luxurious ≥ 140×40**. Windows Terminal's default is 120×30 (unverified).
- In-band resize notifications (mode 2048) are **not** supported by WT ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)). Rely on crossterm's events.

### 4.4 Cleanup on Ctrl+C, panic and crash

- In raw mode, Ctrl+C arrives as a key event, not SIGINT. Handle it as "quit" in the event loop.
- Install a **panic hook** that restores the terminal (leave the alternate screen, show the cursor, disable raw mode) before printing the panic. `ratatui::init()` installs one and `ratatui::restore()` undoes the setup. Ratatui 0.30 adds `ratatui::run(|terminal| …)`, which wraps init, run and restore ([Ratatui 0.30 highlights](https://ratatui.rs/highlights/v030/)).
- External SIGTERM/SIGHUP (Unix) and console close events (Windows) need explicit handling (`signal-hook`, `ctrlc` crates) to restore state and **persist the save file**.

### 4.5 Scene transitions

- **tachyonfx** 0.25.2 provides cell-level post-processing effects that run on the ratatui buffer after widgets render: `fade_from/fade_to`, `dissolve`, `coalesce`, `sweep_in/out`, `slide_in/out`, `explode`, `expand`, `hsl_shift`, plus spatial patterns (`RadialPattern`, `SpiralPattern`, `DiamondPattern`, `WavePattern` and others), composition with `parallel`/`sequence`/`ping_pong`, and a string DSL. There is a browser editor at [TachyonFX FTL](https://junkdog.github.io/tachyonfx-ftl/) ([tachyonfx README](https://docs.rs/crate/tachyonfx/latest/source/README.md)). Good fits: jar to oven (radial dissolve from the oven door), oven to sliced loaf (sweep), dawn/dusk palette shifts (`hsl_shift`).
- **aisling** 0.4.3 (released 2026-12-02) does no terminal I/O. It renders frames of 46 text effects, 80+ loaders and image entrance transitions (Iris, Dissolve, Spiral, Pixelate …) into cells you copy into a ratatui buffer. It is deterministic and seekable ([docs.rs aisling](https://docs.rs/crate/aisling/latest)). This is useful for title cards and text reveals.

---

## 5. Effects that suit this project

All of these operate on a **pixel buffer** (e.g. `W × 2H` RGB for half blocks), which is then packed into cells. Keeping simulation in pixel space and rasterising at the end is the standard approach (cbonsai, Doom fire ports, ratatui-image's halfblocks).

### 5.1 Particle systems: bubbles, steam, flour dust, sparks
- Each particle has position, velocity, age, lifetime and colour ramp. Integrate with gravity or buoyancy plus noise-driven drift.
- **Bubbles in starter**: spawn at random points inside the paste body, weighted toward the glass edge where real bubbles are visible. The spawn rate is a function of fermentation activity, so **the visual literally encodes the simulation state**. Bubbles grow while rising (radius ∝ age), then pop at the surface: a 2–3 frame "ring" sprite plus a tiny dimple in the surface heightfield.
- **Steam from oven/loaf**: particles rise with sideways sinusoidal or noise drift, alpha decays and colour fades to background. In 16-colour mode, use characters `. ˙ ° ∘` instead of colour fades.
- **Flour dust on feed**: a burst of 50–200 particles with drag that settle onto the surface.
- Budget: a few hundred particles is trivial CPU-wise in Rust (my estimate, unverified).

### 5.2 Metaballs / fluid for the bubbling starter
- **Metaballs**: field `f(p) = Σ rᵢ² / |p − cᵢ|²`. A pixel is inside when `f > threshold`. Animate centres with slow noise and you get blobby, organic goo. At half-block resolution (e.g. 40×40 px for the jar interior) this is cheap.
- **Surface heightfield** for the starter's top: a 1D spring/wave equation (`h'' = c²·∇²h − damping·h'`). Bubble pops inject impulses. Rise and fall of the whole starter after feeding = slowly changing rest height. The **dome then collapse** at peak is a real readiness signal (see 04-sourdough-science.md), easy to show as a convex surface that sags into a concave one, leaving a "high-water mark" smear on the glass.
- **SPH fluid**: Yusuke Endoh's IOCCC 2012 "Most complex ASCII fluid" is an SPH simulation rendered in ASCII, with a 256-colour variant ([IOCCC endoh1](https://www.ioccc.org/2012/endoh1/hint.html); [deobfuscated](https://github.com/davidedc/ascii-fluid-simulation-deobfuscated)). That is impressive but overkill. Starter is a viscous paste, and metaballs plus a heightfield sell it better.

### 5.3 Cellular automata
- **Crumb formation**: grow gas cells with a CA or Eden growth from noise seeds, then let neighbouring cells merge when "gluten strength" is low. This produces tunnels and big irregular holes for an underproofed loaf and fine, even cells for a well-fermented one.
- **Mould/hooch spread** on a neglected starter: a slow CA creeping over the surface. Hooch is a liquid layer, so a flat band whose height grows with neglect, with colour from clear-amber to near-black (timeline in 04).

### 5.4 Classic fire effect (oven)
- The PSX Doom fire: a bottom row of maximum heat. Each frame, every pixel copies the pixel below with random decay and a random horizontal offset (wind), then maps heat to a 37-entry palette from black → red → orange → yellow → white ([Fabien Sanglard, "How DOOM fire was done"](https://fabiensanglard.net/doom_fire_psx/)). There are many ports, including a POSIX terminal version ([kiedtl/fire](https://github.com/kiedtl/fire)) and a Rust write-up ([rust doom fire](https://notryanb.github.io/rust-doom-fire-fx.html)).
- **Use**: the oven element glow under the Dutch oven, plus a subtle heat-shimmer palette shift on the loaf as it bakes. A dimmer, slower variant becomes the "oven light" through a glass door.

### 5.5 Plasma, gradients and glow
- Plasma = sum of sines over x, y, t, mapped through a palette. Good as a subtle background "warm kitchen" ambience or as a celebration effect after a great bake.
- **Glow**: draw bright sources (oven, sunrise through a window) onto a separate buffer, blur it with a box blur (2 passes ≈ Gaussian), then add it to the scene. At half-block resolution this reads as genuine bloom.
- **Gradients**: interpolate in **OKLab** to avoid muddy midpoints. Crates: `colorgrad` 0.9.0 (CSS-style gradients, presets) and `palette` 0.7.7 (colour spaces including Oklab) (versions from crates.io, Dec 2026).

### 5.6 Easing and spring physics
- Robert Penner's easing curves (in-out-cubic, back, elastic) suit UI motion: panels sliding in, score counters.
- **Damped springs** suit organic motion: a loaf "springing" upward in the oven (oven spring is literally the name), the starter surface settling after a stir, the jar wobbling when poked. Ryan Juckett's closed-form damped spring is the standard reference, used by many libraries (Charm's Harmonica, Godot assets, TS libs) ([search summary of ports](https://gist.github.com/FleshMobProductions/7b523b81d7595e685410be11b24aac3f)). Rust options: `damped-springs` 1.0.0, `easer` 0.3.0, `simple-easing` 1.1.2, `tween` 2.2.0 (crates.io, Dec 2026).

### 5.7 Text effects
- Typewriter (reveal N chars per tick), shimmer (a moving highlight band across text using a cosine window on lightness), gradient text (per-character colour from a gradient), decrypt and scramble, rain, beams.
- terminaltexteffects (Python, 0.15.0) is the canonical catalogue of 37 effects. ttfx is a byte-identical Rust port claiming about 423× speed and 0.8 ms vs 66 ms to first character ([ttfx README](https://raw.githubusercontent.com/omacom/ttfx/master/README.md)). aisling offers 46 effects as an embeddable Rust library ([docs.rs](https://docs.rs/crate/aisling/latest)).
- Use cases: the starter's name reveal on adoption, bake result titles ("A magnificent ear!"), memorial text.

### 5.8 Procedural noise and dithering
- **Perlin/simplex/OpenSimplex2 noise** for crust texture (browning variation, blisters as thresholded high-frequency noise), crumb seeds, flour dusting on the loaf top, and organic jar-wall smears. Use fractal Brownian motion (fBm, 3–5 octaves) for natural texture. Domain warping makes crumb look stretched along the shaping direction.
- Rust crates: `noise` 0.9.0 (last release Mar 2024), `fastnoise-lite` 1.1.1 (Mar 2024), `libnoise` 1.2.0, `noise-functions` 0.8.5 (Apr 2026) (crates.io, Dec 2026).
- **Ordered (Bayer) dithering** for 256/16-colour fallback and for "soft" edges. **Error-diffusion (Floyd–Steinberg)** looks better on static images (loaf card) but shimmers under animation, so avoid it for moving content (general graphics knowledge, unverified source).

### 5.9 3D-ish rotation (optional)
- donut.c-style: parametric surface, rotation matrices, z-buffer, luminance → character ramp `.,-~:;=!*#$@` ([a1k0n, "Donut math"](https://www.a1k0n.net/2011/07/20/donut-math.html)). A rotating boule on a "turntable" in the breadbox is a fun showpiece, with crust colour from noise and an ear from a displaced score line.

---

## 6. Inline (non-alternate-screen) animation — short note

The owner chose a full-screen TUI, so this is secondary. It matters for quick commands like `starter feed --quick` or a post-feed flourish when invoked non-interactively.

- Technique: print N blank lines, move the cursor up N (`ESC[NA`), and redraw that region each frame with relative cursor movement and `ESC[2K` (erase line). On exit, leave the final frame and move the cursor below it. Ratatui supports this with `Viewport::Inline(height)` (unverified API name in 0.30, present in earlier versions).
- Pitfalls: if the region is near the bottom, the terminal scrolls on the first newline. Resizing mid-animation corrupts the region. Wrap each frame in mode 2026 here too.

---

## 7. Sound

- **BEL** (`\x07`). Windows Terminal plays the system sound or flashes, depending on `bellStyle` (unverified current option names). Many users disable it. It is the only universally portable "sound".
- **Real audio** from a CLI is possible with `rodio` 0.23.0 (crates.io), which uses WASAPI on Windows and CoreAudio on macOS (unverified backend detail). It adds binary size and is socially risky: a terminal app making noise is unexpected. Make it opt-in only, e.g. a gentle "pop" when a bubble bursts or an oven ding.
- **OSC 9 / OSC 777 / OSC 99 notifications** can make some terminals show a desktop notification. Windows Terminal does not support kitty's OSC 99 ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)). WT's OSC 9;4 is a progress indicator in the tab (unverified).

---

## 8. Accessibility and safety

- **Reduced motion**: no standard terminal env var exists (unverified that none is emerging). Provide `--reduced-motion` / a config flag, and maybe honour a `REDUCE_MOTION`-like env var of the project's own choosing. Reduced motion = static frames with state changes shown as cross-fades or instant swaps.
- **Screen readers**: full-screen TUIs that repaint constantly make screen readers "go nuts". Spinners and timers get read aloud as noise. A recurring recommendation is a plain CLI mode alongside any TUI ([OSnews, "The text mode lie"](https://www.osnews.com/story/144892/the-text-mode-lie-why-modern-tuis-are-a-nightmare-for-accessibility/); [GitHub CLI accessibility](https://github.blog/engineering/user-experience/building-a-more-accessible-github-cli/)). **This aligns with the agent-facing non-interactive commands** (see 06). The same `starter status --text` output serves screen readers and agents.
- **Colour-blind safety**: don't encode state purely in red-vs-green (e.g. healthy vs sick). Pair colour with shape, motion or text labels. Use lightness contrast, since crust browning is naturally a lightness ramp. Windows Terminal's `adjustIndistinguishableColors` setting may alter your foreground colours when they're close to the background ([WT appearance docs](https://learn.microsoft.com/en-us/windows/terminal/customize-settings/profile-appearance)).
- **Flashing**: WCAG 2.3.1 limits content to no more than three flashes in any one-second period (general WCAG knowledge, unverified link). Oven sparks and celebration effects must not strobe large areas.
- **Non-TTY / CI / piping**: detect `!isatty(stdout)` and never emit escape sequences or enter raw mode there. Print a plain-text summary instead. Same for `TERM=dumb`.

---

## 9. Windows-specific risk register

| Risk | Status | Mitigation |
|---|---|---|
| Duplicate key events | Confirmed ([ratatui FAQ](https://ratatui.rs/faq/)) | Filter `KeyEventKind::Press` |
| Truecolor not detectable via env | Confirmed ([ucs-detect](https://ucs-detect.readthedocs.io/sw_results/windowsterminal.html)) | Assume truecolor on modern Windows |
| Kitty graphics unsupported | Confirmed (same) | Half-block baseline |
| Wide-char / emoji width mismatches | Confirmed, 33.68% wide score (same) | No emoji in canvas |
| Sextant/octant rendering in WT | Font supports them ([Cascadia 2404.23](https://devblogs.microsoft.com/commandline/cascadia-code-2404-23/)); built-in glyph coverage unverified | Capability toggle |
| conhost users | Edge case since 22H2 ([devblog](https://devblogs.microsoft.com/commandline/windows-terminal-is-now-the-default-in-windows-11/)) | Test once, degrade gracefully |
| Symlinks need admin or Developer Mode | Reported ([search summary](https://apidog.com/blog/claude-code-agents-md/)) | Don't rely on symlinks for data |
