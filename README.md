<div align="center">

```
            ╭──────────────╮
           ╭┴──────────────┴╮
           │                │
           │  ·        °    │
           │     ╭─────╮    │
           │~~~~~╯ ° · ╰~~~~│   ─ ─ rubber band
           │ ○  ·   ○    °  │
           │   °  ○   ·  ○  │
           │ ·   ○  °   ·   │
           ╰────────────────╯
```

# starter

**A sourdough starter that lives in your terminal and runs on real days.**

Feed it. Forget it and it goes hoochy and sour. Look after it for a week and bake a loaf that shows exactly how well you did.

*A Tamagotchi for people who live in their terminal.*

</div>

> [!NOTE]
> **Status: design stage.** Nothing is installable yet. This README describes what is being built; the full plan is in [`docs/`](docs/README.md). The jar above is a placeholder sketch. The real one is rendered in 24-bit colour and animated.

<!-- HERO RECORDING: the living jar bubbling, a feed, the rise to a dome. Generated from tapes/hero.tape once the TUI exists. -->

---

## What it is

Run `starter` and a kitchen opens in your terminal. On the counter is a jar, and in the jar is something alive: bubbles form against the glass, rise and pop; the surface swells into a dome after a feed and sags when the food runs out. Everything you see is the simulation. If you know sourdough, you can read the jar the way you'd read a real one.

It keeps time while you're away. Close the terminal, come back tomorrow, and it has spent the night doing what starter does.

## A week in the life

| Day | In the jar |
|---|---|
| **0** | Flour and water. You give it a name. Bakers favour puns. |
| **2–3** | It erupts. Bubbles everywhere. You feel like a natural. (This is the false rise. It's bacteria, not yeast.) |
| **4–5** | Nothing. Flat. Silent. You are certain you've killed it. You haven't. Keep feeding. |
| **6** | Real bubbles. A proper dome. It smells like green apples and yoghurt. |
| **7 or so** | It doubles in six hours, twice running. **Bake day.** |

Those days aren't a script. It's a simulation of the real thing, running in real time: tell it your flour, your grams and your kitchen temperature, and it behaves the way a starter kept that way would. A cold kitchen takes longer. Rye goes faster. Start a real jar on the same day and the two should keep pace; if they drift, tell it what yours did and it re-syncs.

After that it's yours for as long as you keep it alive, and it only gets better with age.

## The bake

When your starter is ready you take it through a bake, and a bake takes what a bake takes: build the levain, mix, come back to stretch and fold, judge the bulk, shape, proof (overnight in the fridge if you like), score, and into the oven. A day or two, in real time, with the recipe in grams so you can make the real loaf alongside. The loaf springs up while the element glows underneath. Then the moment every baker waits for: the knife comes down and you see the crumb.

<!-- RECORDING: oven spring and slice reveal, from tapes/bake.tape -->

Your loaf is the sum of your care:

- **Fed at peak all week?** Tall loaf, proud ear, open glossy crumb.
- **Ended the bulk too early?** Fool's crumb: dense, with tunnels up top.
- **Left it too long?** Flat, pale, collapsed at the bottom.
- **Cold-retarded overnight?** A blistered crust and deeper flavour.
- **Neglected it for five days first?** It'll tell you. Puckeringly.

No single score. You get a verdict the way bakers give one, attribute by attribute, with the reasons. Every loaf goes in your **breadbox**, and any of them can be exported as a card:

<!-- IMAGE: grid of loaf cards from different care histories -->

```
starter card --format png      # also: ansi, txt, html, gif
```

## Neglect

Real starters are forgiving, and so is this one, up to a point.

| Left on the counter for | You'll find |
|---|---|
| a day | Hungry. A bit deflated. Smells faintly of nail polish. |
| a few days | A layer of hooch on top, getting darker |
| a week | Sluggish and sour. Revivable, with a few days of patience. |
| about two weeks | A pink streak. Then mould. Then a memorial plaque. |

**Death is permanent.** Unless you dried some flakes as a backup, which is what real bakers do.

Going away? **Put it in the fridge.** Time slows to a crawl and it will wait months for you. The starter always tells you the date trouble starts, so nothing happens behind your back.

## For people who live in their terminal

**In your prompt.** A one-line status that stays quiet until it matters:

```
~/code/project  clint: bubbly, peak 2h  ❯
```

Works with Starship, oh-my-posh, PowerShell, zsh, bash, fish and tmux.

**Scriptable.** Everything the kitchen can do is also a plain command with `--json` output and stable exit codes.

```
starter status
starter feed --ratio 1:5:5
starter fridge
```

**More than one.** Keep a shelf of starters with different flours and temperaments. Give one to a friend with a gift code, and theirs grows up as *Clint Yeastwood II*.

**Private.** A few local files. No account, no network, no telemetry, no notifications unless you ask for them.

## Give your agent a starter

AI coding agents can keep one too. Hand your agent [`agents/AGENTS.md`](agents/AGENTS.md) and it adopts a starter of its own, picks a name, feeds it when it's around, and keeps a baker's journal you can read.

```
Day 9. Risen to nearly double, smells of green apples.
Fixed the flaky date test today.
                                        — agent:claude-code
```

It's built so this never costs you anything: your task always comes first, care is a single command, and an agent-kept starter tucks itself into the fridge when nobody's been around for a day and a half. Loaves baked by agents get their own mark on the card. Yes, you can have a bake-off.

## How it looks this good

No image protocols and no special terminal required. The whole scene is drawn with half-block characters in 24-bit colour, which gives two full-colour pixels per character cell, then animated at up to 60 frames a second:

- bubbles as a particle system and metaballs, their rate driven by real fermentation activity
- the starter's surface as a damped wave that domes and collapses
- the oven as a classic fire effect with blurred glow
- crumb grown from cellular noise and automata, different for every loaf
- crust browned along a perceptual colour gradient with noise-thresholded blisters

It looks its best in Windows Terminal, iTerm2, kitty, WezTerm, Ghostty and Alacritty, and degrades gracefully to 256 colours, 16 colours and a monochrome mode under `NO_COLOR`. There is a reduced-motion setting, and `starter status --text` describes the jar in prose for screen readers.

## Install

Not yet. Planned for release: one-line installers for Windows (PowerShell), macOS and Linux (shell, Homebrew), plus `cargo install` and winget. This section will be filled in when there is something to install.

## Documentation

- [Architecture](docs/README.md#architecture): simulation, rendering, the bake, the CLI contract, agents, roadmap
- [Research](docs/README.md#research): terminal graphics, sourdough science, prior art
- [Keeper's guide for agents](agents/AGENTS.md)

## Built with

Rust, [ratatui](https://ratatui.rs/), [crossterm](https://github.com/crossterm-rs/crossterm) and [tachyonfx](https://github.com/junkdog/tachyonfx).

## Licence

[MIT](LICENSE)

---

<div align="center">

*Bread takes time. So does this.*

</div>
