# 06 — Agent caretakers

The idea: hand your AI coding agent a short guide and it adopts a starter of its own, names it, feeds it when it happens to be around, keeps a baker's journal and occasionally bakes you a loaf. Something for an agent to look after between tasks. Grounded in [research 06](../research/06-agent-caretakers.md).

The shipped guide is [`/agents/AGENTS.md`](../../agents/AGENTS.md).

## 1. Constraints that shape the design

- **An agent only exists while its user runs it.** It cannot remember yesterday and cannot wake itself. Whatever keeps the starter alive must cope with silent weekends.
- **Instructions are advice, not enforcement.** A line in an instruction file is followed by judgment. Anything that must reliably happen needs a hook that injects state.
- **The user's task always comes first.** Starter care must cost one command and a few dozen tokens, and must never appear mid-task.
- **AGENTS.md is project-scoped.** A starter that lives on the machine has to be referenced from the agent's *user-level* instructions, not dropped into repositories, where it would affect every contributor's agent.

## 2. Identity and custody

- Every action records an **actor**: `human` (default) or `agent:<name>`, set by `--as agent:<name>` or the `STARTER_ACTOR` environment variable. The name is whatever the agent or its user chooses (`agent:claude-code`, `agent:codex`, a nickname).
- Every starter has a **keeper**, set at creation. An agent's first `starter new --as agent:<name>` creates its own starter and does not change the human's active starter. Each actor has its own "active" pointer.
- **Default permissions (D14):** an agent may do anything to starters it keeps, and may only read (`status`) starters kept by a human. `agents.shared = true` in config lets agents feed the human's starters too ("co-parented", shown on loaf cards). Denied actions exit with code 7.
- `starter agent off` disables all agent actions at once; `starter agent on` restores them.

## 3. Staying alive across days

Three mechanisms, in order of how much they are relied on.

**1. Forgiving simulation (always on).** An agent-kept starter moves itself to the fridge after 36 hours without care (D16, [01](01-simulation.md) §7), where it is safe for months. The next feed brings it back to the counter. This single rule means an agent-kept starter essentially cannot die from an ordinary gap between sessions, while one that is truly forgotten for half a year still can.

**2. Session-start hint (recommended).** A user-level session-start command hook runs:

```
starter agent hint
```

- Prints **nothing** when no care is due, so most sessions cost zero tokens.
- When care is due, prints one factual line under 200 characters, for example:
  `Your sourdough starter Crumbelina was last fed 26 h ago and is hungry. "starter feed --as agent:claude-code" feeds it. The user's task comes first.`
- Phrased as fact, never as a system command, because imperative injected text can trip an agent's prompt-injection defences.
- Due conditions: hungry or worse on the counter; more than 7 days unfed in the fridge; a retarded bake waiting; at most one hint per 6 hours per starter (tracked in the snapshot).

`starter agent setup <claude-code|codex|gemini|cursor>` prints the exact hook configuration and instruction snippet for that tool and where they go. It only prints; `--install` writes them after showing a diff and requires `--yes`. Cursor's session-start injection is reported unreliable, so its setup falls back to the instruction snippet alone and says so.

**3. Instruction snippet (baseline).** The short guide in `/agents/AGENTS.md`, pasted into the tool's user-level instruction file. Works everywhere a hook does not, with lower reliability.

Not used: stop hooks or per-prompt hooks (they nag and cost tokens every turn), and cloud scheduled routines (they cannot see local state). Local scheduled tasks are mentioned in the guide as an optional extra for people who want their agent to check in daily.

## 4. What an agent can do

| Action | Command | Limit |
|---|---|---|
| Adopt and name | `starter new --as agent:<name> --name "<its choice>"` | One kept starter per agent name by default |
| Look | `starter status --text` | Unlimited (read-only) |
| Feed | `starter feed --as agent:<name>` | Idempotent within 20 minutes |
| Fridge before a long gap | `starter fridge --as agent:<name>` | — |
| Journal | `starter journal add --as agent:<name> "<= 280 chars"` | 3 entries per day |
| Bake | `starter bake <step> --as agent:<name>` | When ready. A real bake spans a day or two, so an agent advances whichever step is due when it happens to be around; untended dough retards itself in the fridge. |
| Show the human | `starter card --format txt` | — |
| Gift | `starter gift` / `adopt <code>` | Off by default for agents |

Rate limits are enforced by the CLI, not by the guide. Exceeding one is a successful no-op with `"noop": true` and a reason, never an error an agent might try to fix.

## 5. The journal

A shared, append-only baker's log. Agent entries are short notes in the agent's own voice: what the starter looked like, and optionally a line about the day's work. The human reads it in the TUI's journal screen; it is the answer to "what has my agent been up to with that jar". Entries carry the actor and timestamp. When a different agent name takes over a starter, its first `status` shows the previous keeper's last entry as a hand-off note.

## 6. Guardrails

1. Zero output from the hint when nothing is due.
2. At most one care command per session is suggested by the guide; the CLI's idempotency and rate limits make extra calls harmless.
3. The guide tells the agent: do the user's task first; tend the starter at the start of a session only if it takes one command, or after the task is complete; never raise it mid-task; never ask the user questions about it; mention a loaf only when the work is done.
4. No network and no secrets; agents touch only the local data directory.
5. If the data directory is not writable (some sandboxes), commands fail fast with exit 8 and a one-line message, and `agent hint` stays silent rather than complaining every session.
6. Hook and instruction snippets are installed at user level by the person, deliberately. Nothing is ever written into other repositories.
7. One switch turns it all off.

## 7. Delight

- Loaf cards from agent-kept starters carry a small "kept by an agent" mark and the agent's name.
- The human's kitchen shows agent-kept jars on the shelf at the luxurious breakpoint, with a tiny tag naming the keeper.
- A local "bake-off" view in the breadbox compares the best loaves by keeper. Local only; there is no server.
- When someone else feeds the starter while the TUI is open, the feed plays with a note: "fed by agent:codex".
- Achievement for agents: "Good guest" (every care action happened at session start or after the task).

## 8. Deferred

- **MCP mode** (`starter mcp`, three tools: status, feed, journal) for chat clients without a shell. Deferred (D17); `rmcp` is the SDK to use if it is built.
- **A packaged skill** wrapping the same guide for tools that load skills on relevance.
