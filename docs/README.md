# Sourdough Starter CLI: docs

The design the program was built from, and the research behind it. The code has since been built to these documents; where the two differ in detail, the code and `starter --help` are current.

## Architecture

Read in order. `00` holds the decisions everything else depends on.

| Doc | What it covers |
|---|---|
| [00 Overview](architecture/00-overview.md) | Vision, design principles, decision log, workspace layout, open questions |
| [01 Simulation](architecture/01-simulation.md) | The starter model, real-time catch-up, decline, death, fridge, flakes, calibration scenarios |
| [02 Rendering](architecture/02-rendering.md) | Pixel pipeline, capability tiers, the jar, effects, frame loop, layouts |
| [03 TUI](architecture/03-tui.md) | Screens, keymap, app state machine, input, terminal lifecycle |
| [04 Bake and loaf](architecture/04-bake-and-loaf.md) | Bake sequence, care-to-loaf mapping, loaf genome, crumb and crust generation, loaf cards |
| [05 CLI and data](architecture/05-cli-and-data.md) | Headless command surface, JSON contract, exit codes, save files, locking, prompt integration |
| [06 Agent caretakers](architecture/06-agent-caretakers.md) | Letting AI agents keep their own starter: identity, hints, hooks, guardrails |
| [07 Features and roadmap](architecture/07-features-and-roadmap.md) | Feature tiers, easter eggs, milestones, testing, distribution |

## Research

Source material gathered on 2026-12-05. Claims carry inline links; anything marked "(unverified)" was not confirmed from a source and is tracked in the architecture docs where it matters.

| Doc | What it covers |
|---|---|
| [01 Terminal graphics](research/01-terminal-graphics.md) | Colour, sub-cell glyphs, image protocols, animation mechanics, effects, accessibility |
| [02 Stack comparison](research/02-stack-comparison.md) | Language comparison and the Rust ecosystem in depth, with crate versions |
| [03 Prior art](research/03-prior-art.md) | Terminal pets and visually impressive terminal projects |
| [04 Sourdough science](research/04-sourdough-science.md) | Starter biology, the first 14 days, neglect, the bake, proposed simulation variables |
| [05 Features and easter eggs](research/05-features-and-easter-eggs.md) | Pet design lessons and a tagged feature brainstorm |
| [06 Agent caretakers](research/06-agent-caretakers.md) | AGENTS.md conventions, agent-friendly CLI design, reminder mechanisms |

## Related files outside `docs/`

- [`/README.md`](../README.md): the public README.
- [`/agents/AGENTS.md`](../agents/AGENTS.md): the keeper's guide you hand to an AI agent so it adopts a starter.
