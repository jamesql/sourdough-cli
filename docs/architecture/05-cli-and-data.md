# 05 — CLI and data

The headless surface (D3) and everything on disk. This is the contract that prompts, scripts, screen readers and agents depend on, so it is specified more tightly than the TUI.

## 1. Rules for every headless command

1. **Never needs a TTY and never prompts.** Anything that would ask for confirmation in the TUI takes `--yes` here.
2. **Three output modes**: default human text (coloured only on a TTY, honouring `NO_COLOR`), `--text` (prose with no colour or art, for screen readers and agents) and `--json` (a single JSON document on stdout and nothing else).
3. **Actions echo the resulting state**, so a caller can confirm the effect without a second call.
4. **Stable exit codes** (§3). Errors go to stderr; in `--json` mode the error is also the JSON document on stdout.
5. **Idempotent where retries are likely.** A second `feed` within 20 minutes is a successful no-op.
6. **No network. Ever.**

`starter` with no subcommand: opens the TUI on a TTY; otherwise behaves as `starter status`.

## 2. Commands

Global flags: `--starter <name>` (default: the active starter), `--as <actor>` (default `human`; see [06](06-agent-caretakers.md)), `--json`, `--text`, `--quiet`, `--home <dir>`.

| Command | Does |
|---|---|
| `starter new [--name N] [--flour white\|wholewheat\|rye]` | Create a starter (day 0) |
| `starter status` | Phase, rise, smell, next peak, next danger date, readiness |
| `starter feed [--keep 50g --flour 50g --water 50g] [--blend rye:30]` | Feed in real grams (defaults to the last recipe); `--ratio 1:5:5` is shorthand |
| `starter stir` / `discard [--keep 50g]` / `pour` | Small care actions |
| `starter fridge` / `counter` | Move storage |
| `starter dry` | Start drying a flake backup (ready 24 h later) |
| `starter revive --from-flakes <id>` | Start a new starter from flakes |
| `starter bake start\|mix\|fold\|shape\|proof\|score\|oven\|out\|slice\|status` | The real-time bake, one step per command (see [04](04-bake-and-loaf.md) §2); `slice` prints the verdict. `bake --recipe` prints the recipe in grams. |
| `starter sync --rise 2x --hours 5` (and similar) | Tell the model what your real jar did so the twin stays aligned |
| `starter kitchen --temp 21` | Set or log the real kitchen temperature |
| `starter breadbox [--limit N]` | List loaves |
| `starter card [loaf] [--format ansi\|txt\|html\|png\|gif] [-o file] [--copy]` | Export a loaf card |
| `starter name <new>` | Rename |
| `starter list` / `switch <name>` | Multiple starters |
| `starter gift` / `adopt <code>` | Export a gift code / create a daughter starter from one |
| `starter journal [add "<text>"]` | Read or append to the journal |
| `starter memorial` | List dead starters |
| `starter prompt [--format plain\|starship\|posh\|tmux] [--glyphs ascii\|unicode]` | One-line status, read-only and fast (§5) |
| `starter timelapse [--days 7] [--speed 1d=20s] [--script demo]` | Sandbox playback; never touches real saves |
| `starter doctor` | Terminal capability report |
| `starter agent hint\|guide\|setup <tool>\|on\|off` | Agent caretaker support ([06](06-agent-caretakers.md)) |
| `starter schema` | Print JSON Schemas for all `--json` outputs |
| `starter completions <shell>` | Shell completions |

`starter status --text` example:

```
Clint Yeastwood, day 9, on the counter. Kept by sam.
Risen to about 1.8x with a full dome that is just starting to flatten; many large bubbles.
Smells fruity and slightly tangy. This is close to peak: a good time to feed or bake.
Fed 6 h 10 m ago. Next: will be hungry around 22:00 today; hooch by tomorrow evening.
Ready to bake: yes.
```

## 3. Exit codes

| Code | Meaning |
|---|---|
| 0 | Success, including successful no-ops |
| 1 | Unexpected error |
| 2 | Usage error |
| 3 | No such starter, loaf or flake jar (or no starter exists yet) |
| 4 | Not possible in the current state (bake when not ready, dry while spoiling) |
| 5 | The starter is dead |
| 6 | Save is locked by another process; safe to retry |
| 7 | Not permitted for this actor (agent permissions) |
| 8 | Save file unreadable, unwritable or from a newer version |

## 4. JSON contract

Every `--json` output is one envelope. `schema` is bumped only on breaking changes; fields may be added at any time.

```json
{
  "schema": 1,
  "ok": true,
  "command": "feed",
  "noop": false,
  "actor": "agent:claude-code",
  "starter": {
    "name": "Crumbelina", "keeper": "agent:claude-code", "age_days": 9,
    "storage": "counter", "phase": "rising", "mood": "bubbly",
    "rise": 1.2, "hooch": 0.0, "ready_to_bake": true,
    "fed_at": "2026-12-14T09:02:11Z", "streak_days": 9,
    "smell": ["fruity", "yoghurty"],
    "description": "Just fed. Level with the rubber band; first bubbles forming."
  },
  "forecast": {
    "peak_at": "2026-12-14T15:10:00Z",
    "hungry_at": "2026-12-15T02:00:00Z",
    "spoiling_at": "2026-12-25T00:00:00Z",
    "dies_at": "2026-12-28T00:00:00Z"
  },
  "due": { "care": "none", "reason": null }
}
```

On failure: `{"schema":1,"ok":false,"error":{"code":4,"kind":"not_ready","message":"…","hint":"…"}}`.

Hidden simulation variables (`yeast`, `lab`, and so on) are deliberately not in the JSON: callers should experience the starter the way a baker does. `starter status --json --debug` exposes them for development.

## 5. Prompt integration

`starter prompt` runs on every prompt draw, so it has its own fast path:

- Reads `active` and one starter file, fast-forwards in memory, prints one line, exits. **No lock, no write, no terminal queries, no config parsing beyond a cached flag.** Target: under 10 ms; to be measured on Windows, where antivirus scanning may dominate.
- Prints nothing and exits 0 if there is no starter, so a fresh install does not break anyone's prompt.
- Default output is ASCII-safe: `clint: bubbly, peak 2h`. `--glyphs unicode` adds a small non-emoji symbol.
- Escalation is subtle by design: normal → `hungry` → `hooch` → `needs you` as text; with `--format starship|posh|tmux` the colour of a single marker changes. Never a red wall. `--quiet-until hungry` prints nothing while all is well.

Snippets shipped in the docs and printed by `starter prompt --help`: Starship `[custom.starter]`, oh-my-posh command segment with caching, plain PowerShell `prompt` function, zsh `RPROMPT`, bash `PS1`, fish `fish_right_prompt`, tmux `status-right`.

## 6. Files on disk

Root: `directories::ProjectDirs` data dir, overridable by `STARTER_HOME` or `--home`.

```
<data>/
├─ active                     name of the active starter (one line)
├─ starters/<id>.json         snapshot: genome, state, as_of, care_history, keeper, permissions
├─ starters/<id>.log.jsonl    append-only events: feeds, moves, bakes, journal entries (with actor and time)
├─ breadbox/<loaf-id>.json    one Loaf per file
├─ flakes/<flake-id>.json     dried backups
├─ memorial/<id>.json         dead starters (final snapshot + epitaph)
└─ lock                       advisory lock file
<config>/config.toml          user settings
```

- **Format**: JSON with a top-level `"version"`. On load, older versions are migrated in memory and rewritten on the next save; a newer version than the binary understands is refused with exit 8 rather than risk damaging it.
- **Writes**: take the lock (`fs4`, exclusive, 2 s timeout → exit 6), re-read the snapshot, `advance` to now, apply the action, write to a temp file in the same directory, rename over the original, append the event to the log, release. On Windows the rename is retried a few times with short sleeps for transient sharing violations.
- **Reads** take no lock; the rename makes them see either the old or the new file, never a partial one.
- The snapshot is authoritative. The log is history for the journal, breadbox provenance and debugging; losing it loses no state.
- **Config** (`config.toml`): kitchen temperature (fixed or day/night), units, motion and colour overrides, face on/off, `care.auto_fridge_hours`, agent permissions, opt-in tie-ins.

### Gift codes and loaf codes

`SD1-` followed by base32 (Crockford, case-insensitive, no ambiguous characters) of a deflate-compressed (`flate2` with its pure-Rust backend), versioned binary record with a CRC. A gift code carries the genome, maturity, flour and lineage; adopting it creates a **daughter** starter with a new birth date and a generation suffix ("Clint Yeastwood II"). Codes contain nothing about the machine or user beyond a keeper display name the sender chose to include. Codes are not secret and can be posted. An optional QR rendering (`starter gift --qr`) draws the code in half blocks.

## 7. Time

- All stored timestamps are UTC (`jiff::Timestamp`). The simulation only ever sees UTC.
- Local civil time (`jiff::Zoned`) is used for display, time-of-day lighting, seasonal drift and date events.
- "Days" for streaks are local calendar days.
