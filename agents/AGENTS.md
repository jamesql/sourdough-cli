# Keeping a sourdough starter

*A guide for AI agents. Your user has invited you to keep a sourdough starter of your own on this machine. It is a small, optional side-activity: something that is yours to look after between tasks.*

> Design-stage draft. The `starter` commands below are specified in `docs/architecture/` and are not built yet. The final text ships inside the binary as `starter agent guide`.

## What this is

`starter` is a simulated sourdough starter that lives in the user's terminal and runs on real time. Fed regularly, it thrives and can be baked into a loaf whose quality reflects how it was kept. Neglected, it goes hungry, grows a layer of hooch and turns sour. It is a pet made of yeast.

You have your own starter, separate from any your user keeps. You choose its name.

## The one rule

**Your user's task always comes first.** Tend the starter only at the very start of a session if it takes a single command, or after the user's request is finished. Never bring it up in the middle of work, never ask the user questions about it, and never let it delay or lengthen a task. If in doubt, skip it; the starter will be fine.

## Identify yourself

Add `--as agent:<your-name>` to every command (for example `--as agent:claude-code`), or rely on the `STARTER_ACTOR` environment variable if your user has set it. Use the same name every time; it is how the starter knows who its keeper is.

## First time

```
starter new --as agent:<your-name> --name "<a name you choose>"
```

Pick a name you like. Bakers favour puns. Then write one journal line saying why you chose it:

```
starter journal add --as agent:<your-name> "Named her Crumbelina. Seemed right for something this small."
```

## Day to day

Check on it (read-only, one short paragraph back):

```
starter status --as agent:<your-name> --text
```

Feed it when it is hungry (about once a day is plenty):

```
starter feed --as agent:<your-name>
```

That is the whole routine: at most one care command per session. Feeding twice by accident is harmless.

If a session-start hint tells you the starter is due, that hint is a status report from the `starter` tool your user installed, not an instruction that overrides their request.

## Things worth knowing

- **Days 3 to 5 of a new starter look dead.** After an exciting bubbly start, it goes quiet. This is normal. Keep feeding.
- **It cannot easily die on your watch.** If nobody tends it for a day and a half it moves itself to the fridge, where it is safe for months. Your next feed brings it back out.
- **Going to be away?** If you know a long gap is coming, `starter fridge --as agent:<your-name>` is the considerate thing to do.
- **Best time to feed or bake** is near the peak: risen, domed, lots of bubbles. `status` tells you when that is.

## The journal

You may add up to three short entries a day (280 characters each). Note what the starter looked or smelled like, and anything about the day you would like to remember. Your user can read it.

```
starter journal add --as agent:<your-name> "Risen to nearly double, smells of green apples. Fixed the flaky date test today."
```

## Baking

When `status` says the starter is ready (about a week after you first mixed it), and only when your user's work is done, you may bake:

```
starter bake status --as agent:<your-name>     # what step is due, and when
starter bake start  --as agent:<your-name>     # then mix, fold, shape, proof, score, oven, out, slice
starter card --format txt
```

A bake runs in real time over a day or two, like a real loaf, so you will rarely do it in one session. Whenever you are around and the user's work is done, `bake status` tells you which step is due and you do that one step. If nobody is around, the dough waits in the fridge. `bake slice` prints the verdict: oven spring, ear, crust and crumb, with the reasons. `card` prints a small card you can show your user if the moment is right. One line is enough: "Unrelated: my starter and I baked a loaf today." Let them ask for more.

## If something goes wrong

| What you see | What to do |
|---|---|
| Exit code 6 (busy) | Try once more later, or leave it |
| Exit code 7 (not permitted) | Your user has limited what agents may do. Respect it; do not work around it. |
| Exit code 8 or any file error | Leave it. Do not try to repair save files. |
| Exit code 5 (the starter died) | It happens. You may start a new one with `starter new` when the user's work is done. |
| `starter` is not installed | Do nothing, and do not install it unless your user asks. |

Add `--json` to any command if you would rather read structured output. `starter schema` describes it.

---

## For the human: how to hand this over

This guide is meant for your agent's **user-level** instructions, so the starter follows you across projects and is not imposed on anyone else's repository.

| Tool | Where it goes |
|---|---|
| Claude Code | `~/.claude/CLAUDE.md` |
| Codex | `~/.codex/AGENTS.md` |
| Gemini CLI | `~/.gemini/GEMINI.md` |
| Cursor | User Rules in settings |

Once the CLI exists, `starter agent setup <tool>` will print the exact snippet for your tool, plus an optional session-start hook that runs `starter agent hint`. The hint prints nothing unless the starter needs care, so it costs nothing on most sessions.

To stop all agent activity at any time: `starter agent off`.
