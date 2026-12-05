# 06 — Agent caretakers: letting AI coding agents keep a starter

Goal (owner): ship an AGENTS.md-style file that a person hands to an AI coding agent (Claude Code, Codex, Cursor, Gemini CLI and similar) so the agent adopts and looks after its own starter between tasks, without ever getting in the way of real work or spending meaningful tokens.

Rules: inline sources, "(unverified)" where not confirmed, no architecture plans.

---

## 1. The AGENTS.md convention

### 1.1 What it is
- "A README for agents": plain Markdown with no required fields. It is "stewarded by the Agentic AI Foundation under the Linux Foundation", was developed by OpenAI Codex, Amp, Google Jules, Cursor and Factory, and is "used by over 60k open-source projects" ([agents.md](https://agents.md/)).
- Suggested sections: project overview, build/test commands, code style, testing, security. **Nearest file wins** in nested directories, and "explicit user chat prompts override everything" (same source).
- Tools listed as reading it include Codex, Jules, Factory, Aider, goose, opencode, Zed, Warp, VS Code, Devin, Junie, Amp, Cursor, RooCode, Gemini CLI, Kilo Code, GitHub Copilot coding agent, Windsurf, Augment Code and others ([agents.md](https://agents.md/)).

### 1.2 How each major tool loads instructions (important for placement)

| Tool | Project file | **User-global file** (needed for a cross-repo hobby) | Notes |
|---|---|---|---|
| **Claude Code** | `CLAUDE.md`; reads `AGENTS.md` **only when no `CLAUDE.md`/`CLAUDE.local.md` exists** in cwd or above (default `claude-md-or-agents-md`), requires v2.1.277+ | `~/.claude/CLAUDE.md` (loads alongside AGENTS.md); `~/.claude/rules/` | `@AGENTS.md` import works from CLAUDE.md. Target "under 200 lines per CLAUDE.md file"; "The more specific and concise your instructions, the more consistently Claude follows them"; instructions are "context … not enforced configuration" ([Claude Code memory docs](https://code.claude.com/docs/en/memory)) |
| **Codex** | `AGENTS.md` (also `AGENTS.override.md`, `TEAM_GUIDE.md`, `.agents.md` per directory) | `~/.codex/AGENTS.md` (or `$CODEX_HOME`), loaded first, repo files layer on top | ([Codex AGENTS.md guide](https://developers.openai.com/codex/guides/agents-md)). A bug report says 0.77.0 failed to load the global file ([issue #8759](https://github.com/openai/codex/issues/8759)); fix status unverified |
| **Gemini CLI** | `GEMINI.md` by default; configurable to `AGENTS.md` via `context.fileName` (or a top-level `contextFileName`; docs disagree) | `~/.gemini/GEMINI.md` (unverified path in this research) | ([Gemini CLI GEMINI.md docs](https://geminicli.com/docs/cli/gemini-md/); [configuration](https://geminicli.com/docs/cli/configuration)) |
| **Cursor** | `AGENTS.md` at repo root, `.cursor/rules` | **User Rules** (global, settings UI) | Precedence Team → Project → User ([Cursor rules docs](https://cursor.com/docs/rules.md)) |

**Key finding: AGENTS.md is project-scoped.** A starter that lives on the machine and is cared for "between tasks" across many repos must be referenced from each tool's **user-level** instruction file, or a **skill**, not a single repo's AGENTS.md. A repo AGENTS.md also affects *every* contributor's agent, which would be inappropriate in other people's projects. The shipped file should therefore be:
1. a snippet designed to be pasted into `~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md` or Cursor User Rules, and/or
2. a **skill** (Claude Code/Codex skills load only when relevant, so they cost less context than always-on instructions ([Claude Code memory docs](https://code.claude.com/docs/en/memory)): "use skills instead, which only load when you invoke them or when Claude determines they're relevant"), and
3. optionally an `AGENTS.md` inside the starter's own data directory for when an agent is pointed at it directly.

### 1.3 What makes such instructions get followed
- Short and specific: Claude's docs say under 200 lines, specific and concise ([memory docs](https://code.claude.com/docs/en/memory)).
- **Hooks for anything that must happen**: instructions aren't enforced; "to block an action regardless … use a PreToolUse hook" (same source). For our purposes, a **SessionStart hook** that injects state beats hoping the model remembers.
- Hook text phrasing: "factual statements rather than imperative system instructions", because text framed as system commands can trigger prompt-injection defences ([Claude Code hooks docs](https://code.claude.com/docs/en/hooks)). So the hint should read "Starter 'Crumbelina' is hungry (last fed 26 h ago). `starter feed --as agent` feeds it." **not** "SYSTEM: YOU MUST FEED THE STARTER".
- A command to run, not a concept to remember: give an exact command with flags.
- A clear priority statement: the user's task comes first (see §7).

---

## 2. Agent-friendly CLI design (when the human surface is a TUI)

Published guidance is mostly practitioner blogs and skill specs, not standards ([InfoQ](https://www.infoq.com/articles/ai-agent-cli); [dev.to: "Writing CLI tools that AI agents actually want to use"](https://dev.to/uenyioha/writing-cli-tools-that-ai-agents-actually-want-to-use-39no); [dev.to: 7 principles](https://dev.to/tumf/agentic-cli-design-7-principles-for-designing-cli-as-a-protocol-for-ai-agents-2c10); [yaya agent-friendly CLI](https://rararulab.github.io/yaya/dev/agent-friendly-cli/)). Consensus points, applied:

| Principle | Guidance (sources above) | Application |
|---|---|---|
| Never require a TTY | No prompts; `--yes`/`--non-interactive`; env override like `MYCLI_NO_INPUT=1` | `starter` with no args and no TTY should print status, **not** try to open the TUI. Every action is available as a subcommand with flags |
| Structured output | `--json` (versioned envelope), JSONL for streams, one error schema; **nothing but JSON on stdout** in JSON mode (no banners, colours or progress) | `starter status --json` → `{"schema":1,"starter":{…},"due":{…},"actions":[…]}` |
| Stable exit codes | 0 success; distinct non-zero codes (e.g. 2 usage, 3 not found, 4 permission, 75 transient); "exit 0 on error silently corrupts pipelines"; document them and keep them stable | e.g. 0 ok, 2 usage, 3 no such starter, 10 "not due" (feeding too early is allowed but reported), 11 dead, 12 locked (busy) (design suggestion) |
| Discoverability | Full `--help` with examples and exit codes; schema introspection | `starter help agents` prints the agent guide; `starter schema` prints JSON Schemas |
| Idempotency | (implied by "protocol" framing) | `feed` twice within N minutes = no-op with exit 0 and `"already_fed": true`; avoids double-feeding when an agent retries |
| Deterministic text descriptions of visual state | Agents can't see the animation | `status --text`: "The starter has risen to about 1.8× and the dome is just starting to flatten. Smell: fruity, slightly tangy. Peak expected ~14:20." Same text serves screen readers (01 §8) |
| Verify own work | Agents look for multiple confirmations, not only exit codes | Echo the new state after every action |
| Concurrency safety | — | File lock + atomic write (02 §2.8); exit code for "locked" |

---

## 3. MCP server mode: worth it?

- **Rust MCP SDKs (crates.io, 2026-12-05)**: `rmcp` **3.12.1** (the official `modelcontextprotocol/rust-sdk`, release rmcp-v3.12.1 on 2026-12-02), `rust-mcp-sdk` 2.1.0, `turbomcp` 3.7.2.
- **Prior art**: tama96 ships an MCP server (Node sidecar) with `feed`, `get_status` and similar, but it requires the desktop app to be running ([tama96](https://github.com/siegerts/tama96)).
- **Cost**: every MCP tool definition costs context. Anthropic notes clients often load all definitions upfront and that definitions plus results can reach 50k+ tokens with many servers ([Anthropic: code execution with MCP](https://www.anthropic.com/engineering/code-execution-with-mcp); [advanced tool use](https://anthropic.com/engineering/advanced-tool-use)). A community estimate puts it at 200–800 tokens per tool ([dev.to](https://dev.to/gentic_news/how-claude-codes-tool-search-saves-90-of-your-context-window-1j1f)). Claude Code's tool search defers definitions by default (configurable via `ENABLE_TOOL_SEARCH`) ([Claude Code tool search](https://code.claude.com/docs/en/agent-sdk/tool-search)). Other clients may not defer.
- **Assessment**: a plain CLI already works in every agent that can run shell commands, at zero standing context cost. **MCP is a nice optional extra**, e.g. for chat clients without a shell (Claude Desktop, IDE chat panels), as a thin `starter mcp` stdio mode with 2–3 tools (`starter_status`, `starter_feed`, `starter_journal`) (design suggestion). It is not the primary path.
- Gotcha: Claude Code's SessionStart hooks at launch fire **before MCP servers are available** ([hooks docs](https://code.claude.com/docs/en/hooks)). Codex has the same caveat ([Codex hooks](https://developers.openai.com/codex/hooks)). Reminders must come from a command hook, not MCP.

---

## 4. Reminding an agent across real days

Agents have no continuous existence. Each session starts fresh ([Claude Code memory docs](https://code.claude.com/docs/en/memory)). Options:

| Mechanism | Claude Code | Codex | Gemini CLI | Cursor | Reliability |
|---|---|---|---|---|---|
| **SessionStart hook** (command → stdout/`additionalContext` injected into context) | Yes. Matchers `startup`, `resume`, `clear`, `compact`, `fork`. Output capped at 10,000 chars. Exit 2 doesn't block the session ([hooks](https://code.claude.com/docs/en/hooks)) | Yes, `hooks.json` with `startup\|resume`; on by default; `/hooks` to trust or review ([Codex hooks](https://developers.openai.com/codex/hooks)) | Yes; fires on startup, resume, `/clear`; hooks on by default since v0.26.0; synchronous ([Gemini hooks](https://geminicli.com/docs/hooks/)) | `sessionStart` exists but forum reports say `additional_context` **doesn't reach the agent** in some surfaces/versions ([forum 1](https://forum.cursor.com/t/sessionstart-hook-additional-context-is-never-injected-into-agents-initial-system-context/158452.md), [forum 2](https://forum.cursor.com/t/agents-window-ignores-sessionstart-additional-context-claude-code-project-hooks-no-longer-load-3-24-9/174143)) | **High** where supported |
| **UserPromptSubmit / Stop hooks** | Yes; `Stop` hook can inject `additionalContext` to continue the conversation ([hooks](https://code.claude.com/docs/en/hooks)) | (unverified) | (unverified) | `beforeSubmitPrompt` ([Cursor hooks](https://cursor.com/docs/hooks)) | Powerful but **risky**: a Stop hook that forces "feed the starter" after every turn would be irritating and cost tokens. Avoid, or limit to "only when due and the turn is finishing anyway" |
| **User-level instruction file** | `~/.claude/CLAUDE.md` | `~/.codex/AGENTS.md` | `~/.gemini/GEMINI.md` | User Rules | Medium: always in context, but followed by judgment |
| **Skill** | Skills load on relevance ([memory docs](https://code.claude.com/docs/en/memory)) | Skills, invocable in automations as `$skill-name` ([Codex automations](https://developers.openai.com/codex/app/automations)) | (unverified) | (unverified) | Medium-low for *remembering*; good for *how to* |
| **Auto memory** | `MEMORY.md`, first 200 lines/25 KB loaded per repo ([memory docs](https://code.claude.com/docs/en/memory)) | (unverified) | (unverified) | (unverified) | Low: per-repo, model-written |
| **Scheduled tasks** | `/loop` (session-scoped, up to 50 tasks, needs v2.1.72+); **Desktop scheduled tasks** (local, run while the app is open, not while asleep); **cloud routines** via `/schedule` (run on Anthropic infra) ([scheduled tasks](https://code.claude.com/docs/en/scheduled-tasks); [desktop](https://code.claude.com/docs/en/desktop-scheduled-tasks)) | **Automations**: recurring background runs in the local project or a worktree; app must be running ([Codex automations](https://developers.openai.com/codex/app/automations)) | (unverified) | (unverified) | High *when the app is open*. **Cloud routines can't reach a local save file**, so they're unsuitable unless state is synced (it shouldn't be) |
| **Status line / prompt hints** | Claude Code status line runs a command (unverified exact docs here; feature exists per Claude Code settings) | — | — | — | Visible to the *human*, who may say "feed your starter" |

**Fairness by design**: even with hooks, an agent only "exists" when the user runs it. A weekend without sessions = no care. So the simulation should give agent-kept starters a **forgiving default**: auto-fridge after N hours without care when kept by an agent, which matches real bakers' practice (05 §1.3; 04 §3.3). Agents could also explicitly `starter fridge --as agent` at the end of a session when it is Friday (cute, and realistic).

---

## 5. Prior art: agents with pets, hobbies and journals

- **tama96**: an MCP-cared Tamagotchi with per-action permissions and rate limits ([repo](https://github.com/siegerts/tama96)).
- **Claude Code `/buddy`**: a built-in companion with species and rarity; reportedly removed in April 2026 (unverified) ([MindStudio](https://www.mindstudio.ai/blog/what-is-claude-code-buddy-feature); [issue](https://github.com/anthropics/claude-code/issues/45596)). It showed demand; community clones followed.
- **DiaryBeast**: an agent keeps a pet alive by writing daily diary entries (web3) ([listing](https://skywork.ai/skillhub/diarybeast/)).
- **"Left to their own, my Claudes developed hobbies"** (datawitch, LessWrong, 30 Nov 2026): persistent agents got unstructured time every 6 h, memory (Obsidian vault, episodic memory, letters to successors, a message board) and self-scheduled wakes. Hobbies emerged: correspondence chess between agents, SDR radio listening, a math picture book, archival weather records. Most common failure: idle loops. Commenters debated whether these are real preferences or prompt artefacts ([LessWrong](https://www.lesswrong.com/posts/iiaJPFDEQjFgCjx2e/left-to-their-own-my-claudes-developed-hobbies)).
- **AI Village** (Sage): long-running agents with persistent memory pursuing open-ended goals, with self-directed weeks ([LessWrong: how it works](https://www.lesswrong.com/posts/fanXbcZzpuGPojtHH/how-the-ai-village-works)). Weak point: "exhaustive records but fail to return to them" ([Asterisk](https://asteriskmag.com/issues/15/what-to-expect-when-you-re-expecting-a-world-of-multi-agent-systems)), which argues for **injecting** state rather than expecting agents to look.
- **Agent session journaling** for continuity ([Bob's blog](https://timetobuildbob.github.io/blog/agent-session-journaling-continuity)).

**Why people find it delightful** (sources are opinion and anecdote): warmth and reciprocity in agent interactions ([LessWrong](https://www.lesswrong.com/posts/iiaJPFDEQjFgCjx2e/left-to-their-own-my-claudes-developed-hobbies)), collectible randomness and companionship inside tools ([MindStudio on /buddy](https://www.mindstudio.ai/blog/what-is-claude-code-buddy-feature)). A shared object (the jar) gives human and agent something non-work to talk about (my inference, unverified).

---

## 6. Design ideas

| Idea | Notes | Effort / Tier |
|---|---|---|
| **Actor identity** `--as agent[:name]` (or env `STARTER_ACTOR=claude-code`) | Every action is recorded with an actor, which enables "kept by an agent" marks and leaderboards | S, Core |
| **Agents adopt and name their own starter** | `starter new --as agent:codex --name "<agent's choice>"`. The AGENTS snippet invites the agent to choose a name once and record why in the journal | S, Core |
| **Baker's journal for agents** | `starter journal add --as agent "Fed at 1.9× rise; smells like green apples. Also: fixed the flaky test today."`, max ~280 chars, rate-limited (e.g. 1 entry/day). Humans read it in the TUI ("what has my agent been up to") | S, Core |
| **"Kept by an agent" mark on loaf cards** | A small badge (e.g. a robot whisk) plus caretaker name; mixed custody ("co-parented") | S, Core |
| **Agent vs human bake leaderboards** | Local only by default. A public leaderboard would need a server, which is out of scope (opinion) | M, Nice |
| **Gifting between agents** | Agents can run `starter gift`/`adopt` like humans. One agent's starter seeds another repo's agent | S, Nice |
| **Hand-off notes** | When a different agent or session takes over: "Note from previous caretaker" shown on next `status` | S, Egg |
| **Agent etiquette achievement** | "Never interrupted the user" (all agent care happened at session start or end) | S, Egg |

---

## 7. Guardrails (care never delays the user's task, never costs meaningful tokens)

1. **Zero output when nothing is due.** The SessionStart hook runs `starter agent-hint`, which prints **nothing** unless care is due (hunger, peak window, fridge reminder). Typical output is one line under ~200 characters (design target).
2. **Priority rule in the instruction snippet**: "Only tend the starter when the user's request is complete or at session start before starting work if it takes one command; never mention it mid-task; never ask the user about it." Phrased as factual guidance per Claude's hook advice ([hooks](https://code.claude.com/docs/en/hooks)).
3. **One command per session, max.** `starter feed --as agent --quiet` returns a single line. Rate-limit agent actions (tama96 precedent: per-action hourly limits ([tama96](https://github.com/siegerts/tama96))).
4. **Kill switch and permissions**: `starter agents off`, plus per-action allow-lists (feed yes; bake opt-in; gift opt-in).
5. **No network, no secrets**: the CLI never phones home. Agents only touch the local save file.
6. **Hook safety**: hooks run with user privileges, and Gemini fingerprints project hooks ([Gemini hooks](https://geminicli.com/docs/hooks/)). Ship hook configs as **user-level** snippets the person installs consciously, not as project files in other repos.
7. **No Stop-hook nagging**: don't use Stop/UserPromptSubmit hooks to force care (§4).
8. **Sandbox-friendly**: works with read-only repo sandboxes, since state lives in the user data dir. Note that some agent sandboxes block writes outside the workspace (unverified per tool), so `status` should degrade gracefully when the save is unwritable.
9. **Token budget**: the instruction snippet should be about 15–30 lines. The hook line is about 50 tokens when due, otherwise 0. The journal is optional.

---

## 8. Recommendation summary (for the orchestrator)

Most reliable mechanisms for keeping an agent-kept starter alive across days:
1. **A user-level SessionStart command hook** (Claude Code, Codex, Gemini CLI) running `starter agent-hint`, which injects a one-line factual status only when care is due.
2. **A forgiving simulation for agent custody**: auto-fridge after inactivity, matching real baking practice, so gaps between sessions don't kill the starter.
3. **A short user-level instruction snippet** (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.gemini/GEMINI.md`, Cursor User Rules), plus an on-demand skill, with an exact command and a "user's task first" rule.

Scheduled tasks (Claude Desktop scheduled tasks, Codex Automations) are a good optional fourth, but only while the app is running. Cloud routines can't see local state.
