<div align="center">

# starter

**A sourdough starter that lives in your terminal and runs on real days.**

Feed it. Forget it and it goes hoochy and sour. Look after it and bake a loaf that shows exactly how well you did.

*A Tamagotchi for people who live in their terminal.*

<img src="docs/media/hero.gif" alt="A jar of sourdough starter bubbling in a terminal" width="720">

*That is a terminal. Every pixel is a text character.*

</div>

---

## What it is

Run `starter` and a kitchen opens in your terminal. On the counter is a jar, and in the jar is something alive: bubbles form against the glass, rise and pop; the surface swells into a dome after a feed and sags when the food runs out. Everything you see comes from the simulation. If you know sourdough, you can read the jar the way you'd read a real one.

It keeps time while you're away. Close the terminal, come back tomorrow, and it has spent the night doing what starter does.

<div align="center">
<img src="docs/media/states.png" alt="The jar in eight states: fed, rising, peak, fallen, hooch, sluggish, spoiling, fridge" width="820">
</div>

## It's a simulation of the real thing

Not a game with a sourdough skin. Under the jar is a model of the yeast and bacteria in a real starter, fitted to published baking timelines, running in real time:

- You feed it in **real grams**. Ratios, flour type and hydration all matter.
- You tell it your **real kitchen temperature**. A cold kitchen is slower. Rye is faster.
- A new starter does what a new starter does: an exciting **false rise** around day two, then several **dead-quiet days** that convince every beginner they've killed it, then the real thing.
- It's ready to bake when a real one is: when it **doubles within about eight hours of a feed, twice running**. Usually around a week. Sometimes two.

<div align="center">
<img src="docs/media/week.gif" alt="A starter's first week as a time-lapse" width="620">

*A starter's first week, compressed. The real one takes a week.*
</div>

Start a real jar on the same day, keep both the same way, and they should keep pace. Real starters vary, so when yours does something different, tell it:

```
starter sync --rise 2x --hours 5      # "mine doubled in five hours"
starter kitchen --temp 19             # "it got colder"
```

## The bake

When your starter is ready, you bake. A bake takes what a bake takes: build the levain, mix, come back to stretch and fold, judge the bulk, shape, proof (overnight in the fridge if you like), score, and into the oven. A day or two, in real time, with the recipe in grams so you can make the real loaf alongside.

Then the moment every baker waits for.

<div align="center">
<img src="docs/media/bake.gif" alt="The lid lifts, the loaf springs in the oven, and the knife reveals the crumb" width="720">
</div>

Your loaf is the sum of what you did and when:

- **Fed at peak, bulk judged right?** Tall loaf, proud ear, open glossy crumb.
- **Ended the bulk too early?** Fool's crumb: dense, with tunnels up top.
- **Forgot the dough overnight on a warm counter?** Flat, pale, collapsed at the base.
- **Cold-retarded in the fridge?** A blistered crust and deeper flavour.
- **Starter only a week old?** A real loaf, but a simple one. Depth comes with months.
- **Left it in the oven?** Yes, it burns.

There's no score. You get a verdict the way bakers give one, attribute by attribute, with the reasons in plain words.

<div align="center">
<img src="docs/media/crumbs.png" alt="Ten different crumb cross-sections from ten different bakes" width="820">
</div>

Every loaf goes in your **breadbox**, and any of them can be exported as a card to share:

```
starter card --format png        # also: ansi, txt, html, gif
```

<div align="center">
<img src="docs/media/cards.png" alt="Six loaf cards from different bakes" width="820">
</div>

## Neglect

Real starters are forgiving, and so is this one, up to a point.

| Left on the counter for | You'll find |
|---|---|
| a day | Hungry and deflated, with a dried ring on the glass where it peaked |
| a few days | A layer of hooch on top, getting darker |
| a week | Sluggish and sour. Revivable, with a few days of patience. |
| about two weeks | A pink streak. Then mould. Then a memorial plaque. |

**Death is permanent.** Unless you dried some flakes as a backup (`starter dry`), which is what real bakers do.

Going away? **Put it in the fridge.** Everything slows right down and it will wait months for you. The starter always tells you the date trouble starts, so nothing happens behind your back.

## Install

You need a [Rust toolchain](https://rustup.rs/) (1.86 or newer).

```
cargo install --git https://github.com/jamesql/sourdough-cli sourdough
```

That installs one binary, `starter`. Or from a clone:

```
git clone https://github.com/jamesql/sourdough-cli
cd sourdough-cli
cargo install --path crates/starter
```

Then:

```
starter doctor      # check what your terminal can do
starter             # open the kitchen and mix your first starter
```

Not ready to commit to a week? Watch one in a minute. This runs in a sandbox and never touches your saves:

```
starter timelapse --script demo
```

## Day to day

In the kitchen, everything is one key: `f` feed, `s` stir, `r` fridge, `b` bake, `l` breadbox, `j` journal, `t` time-lapse, `?` for the rest.

Everything the kitchen can do is also a plain command, with `--json` output and stable exit codes for scripts:

```
starter status                          # how it's doing, and when it next needs you
starter feed                            # same recipe as last time
starter feed --keep 20g --flour 100g --water 100g
starter fridge
starter bake status                     # what the dough is doing and which step is due
starter breadbox
```

**In your prompt.** A one-line status that stays quiet until it matters:

```
~/code/project  clint: bubbly, peak 2h  ❯
```

`starter prompt` is read-only and takes under a millisecond beyond process start-up. See `starter prompt --help` for Starship, oh-my-posh, PowerShell, zsh, bash, fish and tmux.

**More than one.** Keep a shelf of starters with different flours and temperaments. Give one to a friend with `starter gift`; they `starter adopt` the code, and theirs grows up as *Clint Yeastwood II*.

**Private.** A few local files. No account, no network, no telemetry, no notifications.

## Give your agent a starter

AI coding agents can keep one too. Hand your agent the [keeper's guide](agents/AGENTS.md) and it adopts a starter of its own, picks a name, feeds it when it's around, and keeps a baker's journal you can read.

```
Day 9. Risen to nearly double, smells of green apples.
Fixed the flaky date test today.
                                        — agent:claude-code
```

```
starter agent setup claude-code     # or: codex, gemini, cursor
```

That prints a short instruction snippet and an optional session-start hook for your tool. It writes nothing unless you ask it to.

It's built so this never costs you anything:

- **Your task always comes first.** The guide tells the agent so, and care is a single command.
- **Silent unless needed.** The hook prints nothing at all unless the starter is due for care.
- **Hard to kill by absence.** An agent only exists while you're running it, so an agent-kept starter tucks itself into the fridge after a day and a half alone.
- **Yours stays yours.** Agents keep their own starter and can't touch yours unless you allow it.
- **One switch.** `starter agent off`.

Loaves baked by agents get their own mark on the card. Yes, you can have a bake-off.

## How it looks like that

No image protocols and no special terminal required. The scene is drawn with half-block characters in 24-bit colour, which gives two full-colour pixels per character cell, and animated at up to 60 frames a second:

- bubbles as gas cells and particles whose rate follows real fermentation activity
- the starter's surface as a damped wave that domes, pops and collapses
- the oven as flickering flames with blurred glow, and a loaf that rises on a spring
- crumb grown from cellular noise, different for every loaf and always the same for the same loaf
- crust browned along a perceptual colour gradient, with crackle, flour and blisters

A full frame takes about 2 ms to draw. It looks its best in a truecolor terminal (Windows Terminal, iTerm2, kitty, WezTerm, Ghostty, Alacritty) and degrades to 256 colours, 16 colours and a monochrome mode under `NO_COLOR`. There's a reduced-motion setting (`STARTER_REDUCED_MOTION=1`), and `starter status --text` describes the jar in prose for screen readers.

## Under the hood

A Rust workspace of five crates:

| Crate | What it does |
|---|---|
| `sourdough-sim` | The starter and the bake: pure, deterministic, no I/O. The same saved state and the same clock always give the same jar. |
| `sourdough-store` | Save files: lock-free reads, atomic locked writes, gift and loaf codes, agent permissions |
| `sourdough-render` | The pixel canvas, colour tiers and every scene |
| `sourdough-export` | Loaf cards as ANSI, text, HTML, PNG and GIF |
| `sourdough` | The `starter` binary: the kitchen and the commands |

Built with [ratatui](https://ratatui.rs/) and [crossterm](https://github.com/crossterm-rs/crossterm).

- [Architecture](docs/README.md#architecture): the simulation, rendering, the bake, the command contract, agents
- [Research](docs/README.md#research): terminal graphics, sourdough science and sources, prior art
- The simulation's constants, with the source each was fitted to and which ones are honest guesses, are in [`model.rs`](crates/sourdough-sim/src/model.rs) and [`bake_model.rs`](crates/sourdough-sim/src/bake_model.rs)

Every image on this page is generated from the real renderer and simulation:

```
cargo run --release -p sourdough-export --example media
```

## Licence

[MIT](LICENSE)

---

<div align="center">

*Bread takes time. So does this.*

</div>
