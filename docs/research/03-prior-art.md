# 03 — Prior art and inspiration

For each project: what it is, the technique that makes it impressive, and what this project could borrow. Repository links are given for orientation. Where I describe internals I did not verify from a source, I mark "(unverified)".

---

## 1. Terminal pets and Tamagotchi-likes

| Project | What | Notable mechanics | Borrow |
|---|---|---|---|
| **tama96** ([github.com/siegerts/tama96](https://github.com/siegerts/tama96)) | Rust remake of the 1996 Tamagotchi P1: ratatui TUI, Tauri desktop app, **and an MCP server so an AI agent can care for the pet** | 1 real day = 1 pet year. Elapsed-time catch-up from `state.json` on load. Death from old age, from neglect (hunger and happiness both 0 for 12+ h), from untreated sickness, or from overfeeding snacks as a baby. 15-minute care deadline when a meter hits 0. MCP tools `feed`, `play_game`, `discipline`, `give_medicine`, `clean_poop`, `toggle_lights`, `get_status`. **Agent guardrails**: master kill switch, per-action allow/deny, per-action hourly rate limits in `permissions.json`. Single-instance lock file `tama96.lock` ([README](https://github.com/siegerts/tama96)) | **The closest prior art, Rust plus agents.** Copy the permission model (kill switch, per-action allow, rate limits) and the lock file. Study the catch-up model. Avoid needing a background desktop app for the agent to work: their MCP server needs the Tauri app running (same source). |
| **Claude Code `/buddy`** | A terminal companion in Claude Code: species drawn from a set, rarity tiers, stats that are "flavor, not function". Reportedly needed v2.1.89+ and vanished in v2.1.97 (April 2026) ([MindStudio](https://www.mindstudio.ai/blog/what-is-claude-code-buddy-feature); [GitHub issue #45596](https://github.com/anthropics/claude-code/issues/45596)) | Collectible randomness (species, rarity) | Removal claims are **unverified** (blogs and an issue only). Shows strong appetite for pets living *inside* dev tools. A Product Hunt "rescued" clone appeared ([Buddy Tamagotchi](https://www.producthunt.com/products/buddy-tamagotchi)). |
| **termagotchi** (Go, ezeoleaf) ([linuxlinks](https://www.linuxlinks.com/termagotchi-terminal-based-tamagotchi-simulation/)) | Keyboard TUI Tamagotchi: feeding, sleep, decaying stats | Classic stat decay | Baseline. Shows what *not* to stop at: plain bars. |
| **termochi**, **cli-pet**, **gitchi**, **tamago** ([termochi](https://github.com/XyDisorder/termochi), [cli-pet](https://github.com/nherringer/cli-pet), [gitchi](https://pypi.org/project/gitchi/), [tamago](https://github.com/verycracked/tamago)) | Pets driven by GitHub/git activity. tamago has "no negative stats" | Real-world tie-in to dev activity. A positive-only variant | Git activity as a flavour input (see 05). Tamago's no-punishment design is the counterpoint to permadeath. |
| **usik/tamagotchi** (Python) | Hunger, happiness, sickness, evolution, plugin system; "AI agent awareness" planned ([repo](https://github.com/usik/tamagotchi)) | Plugins | Others are converging on "agent-aware pets" too. |
| **DiaryBeast** | A skill where an agent keeps a virtual cat/dog alive by writing daily diary entries (web3, tokens) ([listing](https://skywork.ai/skillhub/diarybeast/)) | Journal-as-care | The "agent keeps a journal" idea exists. Our version should be token-free and local. |

Most of these are small hobby projects with few stars (search summary). **The gap this project fills is visual quality**: none of them render a living, colour-animated scene.

---

## 2. Visually impressive terminal work

| Project | Technique that makes it impressive | What to borrow |
|---|---|---|
| **cbonsai** ([gitlab.com/jallbrit/cbonsai](https://gitlab.com/jallbrit/cbonsai)) | C + ncurses. Random recursive branch growth (trunk, then branches, then leaves) with a **live mode that shows growth step by step**. Port lineage: JS → bonsai.sh → cbonsai ([man page](https://manpages.ubuntu.com/manpages/noble/man6/cbonsai.6.html); [linuxlinks](https://linuxlinks.com/linux-candy-cbonsai-generate-bonsai-trees)). Each run is unique | **Procedural uniqueness plus watching it grow.** Every loaf should be one-of-a-kind and the bake should *grow* on screen. Also "screensaver mode" and a message box beside the art. |
| **pipes.sh** ([github.com/pipeseroni/pipes.sh](https://github.com/pipeseroni/pipes.sh)) | Box-drawing characters, random walks, colour per pipe, endless fill | Box-drawing for the jar outline and kitchen shelves. Idle "screensaver" behaviour. |
| **cmatrix** ([github.com/abishekvashok/cmatrix](https://github.com/abishekvashok/cmatrix)) | Columns of falling glyphs with a bright head and fading tail | Head/tail fading for rising bubbles and steam trails. |
| **asciiquarium** ([robobunny.com](https://robobunny.com/projects/asciiquarium/html/)) | Hand-drawn multi-line sprites with colour masks, depth layering, random spawns (fish, sharks, ships) | **Sprite-plus-colour-mask technique** for the jar, spoon, flour bag. Ambient random events (a fruit fly visits!). Layered depth. |
| **lolcat** ([github.com/busyloop/lolcat](https://github.com/busyloop/lolcat)) | Rainbow gradient via sine waves over (line, column), optional animation | Gradient text for titles. The "pipe anything into it" pattern makes it trivially shareable. |
| **terminaltexteffects** ([github.com/ChrisBuilds/terminaltexteffects](https://www.github.com/ChrisBuilds/terminaltexteffects)) / **ttfx** (Rust port) | 37 named effects (beams, decrypt, rain, burn, smoke, pour, crumble, fireworks, synthgrid, …) built on per-character paths, easing and gradient scenes ([ttfx README](https://raw.githubusercontent.com/omacom/ttfx/master/README.md)) | Effect vocabulary for text: "pour" for flour, "burn" for a burnt loaf, "crumble" for a dead starter's memorial, "smoke" for oven steam. |
| **Doom fire** (PSX) ([Sanglard](https://fabiensanglard.net/doom_fire_psx/)) | Tiny CA fire with a 37-colour palette | Oven glow (01 §5.4). |
| **donut.c** ([a1k0n](https://www.a1k0n.net/2011/07/20/donut-math.html)) | 3D torus via trig, z-buffer and luminance → ASCII ramp | Rotating loaf showpiece. Luminance shading of crust. |
| **Endoh ASCII fluid** ([IOCCC 2012](https://www.ioccc.org/2012/endoh1/hint.html)) | SPH particles rendered with a marching-squares-like ASCII mapping, 256-colour variant | Goo physics inspiration for starter, pouring and stirring. |
| **btop** ([github.com/aristocratos/btop](https://github.com/aristocratos/btop)) | Braille graphs, gradient meters, themeable truecolor, responsive layout, mouse support (unverified feature list detail) | **Status panel**: rise curve graph (starter height over the last 24 h) in braille, gradient meters for vigour and acidity. |
| **neofetch / fastfetch** ([fastfetch](https://github.com/fastfetch-cli/fastfetch)) | Logo art beside a key/value info block. Screenshots get posted everywhere. neofetch was archived in 2024 (unverified date) | The **"starter fetch" card**: ASCII jar beside stats, designed to be screenshotted. Proven share format. |
| **chafa** ([hpjansson.org/chafa](https://hpjansson.org/chafa/)), v1.18.3 (Sep 2026, GitHub API) | Image → terminal with symbol selection across block/sextant/braille/ASCII, dithering, Sixel/Kitty/iTerm2 | Symbol-fit algorithm idea: choose, per cell, the glyph plus fg/bg pair that best matches a pixel block. Useful for converting a high-res procedural loaf into cells. ratatui-image can link it. |
| **timg** ([github.com/hzeller/timg](https://github.com/hzeller/timg)) | Images/video in terminal with half-block, quarter-block, Kitty, iTerm2 and Sixel (unverified list) | Confirms half/quarter blocks as the universal fallback. |
| **Terminal Doom** (Zig, cryptocode) | Real Doom via the Kitty graphics protocol (libvaxis); Ghostty/Kitty/WezTerm; "probably won't work inside tmux" ([ecosyste.ms listing](https://awesome.ecosyste.ms/projects/github.com%2Fcryptocode%2Fterminal-doom)); kitDOOM is a Rust variant ([wensheng/kitdoom](https://github.com/wensheng/kitdoom)) | Wow factor of pixel graphics, but it wouldn't work on Windows Terminal (no Kitty). Supports keeping images optional. |
| **ratatui showcase / tachyonfx demos** ([ratatui.rs/showcase](https://ratatui.rs/showcase/), [TachyonFX FTL](https://junkdog.github.io/tachyonfx-ftl/), [Exabind](https://junkdog.github.io/exabind/)) | Cell post-processing: dissolves, sweeps, glitchy transitions, HSL shifts on real apps | Scene transitions and "juice" on UI panels. |
| **Charm demos** (Bubble Tea examples, VHS GIFs) ([vhs](https://github.com/charmbracelet/vhs)) | Polished pastel palettes, spring animations (Harmonica), every README has a VHS GIF | Palette discipline. **Every feature PR ships a VHS tape.** |
| **sl** (steam locomotive) ([github.com/mtoyoda/sl](https://github.com/mtoyoda/sl)) | Joke command triggered by a typo (`sl` for `ls`) | Easter-egg culture: typo-triggered animations (e.g. `starter fed` does a cute thing). |
| **cava** ([github.com/karlstav/cava](https://github.com/karlstav/cava)) | Audio spectrum bars with gradients, smooth falloff | Smoothing and falloff curves for meters. |
| **aisling** ([docs.rs](https://docs.rs/crate/aisling/latest)) | Rust, 46 effects, 80+ loaders, image transitions (Iris, Dissolve, Spiral, Pixelate) | Drop-in effects for title cards and transitions. |

---

## 3. What makes terminal toys get shared

Synthesised from the projects above. These are observations, not sourced statistics (unverified as causal claims):

1. **A README GIF in the first screen.** Charm made VHS precisely so every project can have one ([VHS](https://github.com/charmbracelet/vhs)). cbonsai, pipes.sh and cmatrix spread largely via GIFs and screenshots.
2. **Uniqueness per run.** cbonsai trees and fastfetch logos with your system's stats make people post "mine looks like this". A loaf generated from *your* care history is inherently personal.
3. **Shareable artefacts outside the terminal.** PNG/GIF cards, copyable ANSI and pasteable plain text. This is the "crumb shot" culture of r/Sourdough translated (see 04 §8).
4. **One-line install** (`brew install`, `winget install`, `cargo binstall`).
5. **Jokes and easter eggs** (`sl`) that people tell each other about.
6. **Living on screen while you work**: btop and cbonsai screensavers, and prompt widgets.
7. **Web presence**: a browser demo via ratzilla/WASM lets people see it without installing (feasibility unverified).
