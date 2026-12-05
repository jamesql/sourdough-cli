# 05 — Features and easter eggs (opinionated brainstorm)

Grounded in 01–04. Each idea is tagged:

- **Effort**: S (≤ 1 day), M (days), L (week+). These are rough guesses.
- **Tier**: **Core**, **Nice** (nice-to-have) or **Egg** (easter egg).
- ⚠ marks ideas that risk being irritating.

Owner decisions folded in: full-screen TUI as the main interface; persistent starter with permanent death from long neglect unless dried flakes exist; in scope for the first design are loaf cards (ANSI + PNG/GIF), shell prompt integration, multiple named starters with gifting codes, and a time-lapse/demo mode.

---

## 1. Virtual pet design lessons (research)

### 1.1 What makes pets sticky
- **Real time keeps going without you.** The original Tamagotchi's defining trait was that time passed and neglect mattered. Care mistakes accumulated and shaped evolution ([Tamagotchi wiki: Care](https://tamagotchi.fandom.com/wiki/Care)).
- **Visible growth and uniqueness**: evolution branches in Tamagotchi, per-run uniqueness in cbonsai (03).
- **Light daily ritual + loss aversion.** Duolingo says users who reach a 7-day streak are 2.4× more likely to continue the next day ([Duolingo blog](https://blog.duolingo.com/how-duolingo-streak-builds-habit)). It explicitly leans on loss aversion and added "slack" via Streak Freeze, citing a Penn/UCLA study that slack can motivate more than rigid rules ([Duolingo](https://blog.duolingo.com/how-duolingo-streak-builds-habit)). Counterpoint: a former Duolingo product leader reportedly saw no retention gain from one counter redesign ([search summary](https://dev.to/pocket_linguist/why-duolingos-gamification-works-and-when-it-doesnt-1d4)). Duolingo's figures are self-reported.
- **Collection**: Tamagotchi characters, Neko Atsume cats (unverified source), loaf collections here.

### 1.2 What makes them guilt-inducing or annoying
- **Brutal timers**: an original Tamagotchi could die after "five or six hours" of neglect. The first models had no pause; later models added one ([Anime News Network](https://www.animenewsnetwork.com/interest/2016-06-01/nostalgic-fans-recall-when-taking-care-of-a-tamagotchi-wasnt-so-easy/.102704); [Wikipedia/Medium via search](https://www.wikiwand.com/en/Tamagotchi)). The single-source figure is approximate.
- **Guilt-based design**: Animal Crossing villagers bemoan your absence or move away ([All The Tropes](https://AllTheTropes.org/wiki/Guilt_Based_Gaming)). Players still report lasting guilt over abandoned Nintendogs ([GFinity](https://www.gfinityesports.com/article/i-left-my-nintendogs-decades-ago-and-the-guilt-is-eating-me-alive)).
- **Interruptions**: notifications and bells at bad times, prompts blocking real work.
- **Positive-only alternative**: some terminal pets have "no negative stats" ([tamago](https://github.com/verycracked/tamago)). Finch (self-care pet app) is often cited as non-punishing (unverified).

### 1.3 How real-time games handle long absences fairly (applied to this project)
1. **A "vacation mode" that exists in the fiction**: the fridge. Real bakers refrigerate before trips. Fridge starters survive weeks to months ([KA](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter)). `starter fridge` slows time about 10–20× (tunable), which is both realistic and fair. **Core, S.**
2. **Drying flakes = permanent insurance**: dried starter stays viable for years ([KA on hold](https://www.kingarthurbaking.com/blog/2015/05/01/putting-your-sourdough-starter-on-hold)). Owner decision: death is permanent unless flakes were saved. Reviving from flakes takes "days" in real time ([Homestead & Chill](https://homesteadandchill.com/how-to-dehydrate-dry-sourdough-starter/)), so it's a meaningful but not punishing cost.
3. **Generous, legible decline stages** with long gaps. On the counter (04 §3.3): hungry (~1 day), hooch (1–3 days), sluggish (3–7 days), sour and weak (7–10 days), spoilage risk (10–14 days), dead (~14+ days). In the fridge: hooch at about 1 week, sluggish at 1–2 months, dead after many months. **Death should require roughly two weeks of total neglect on the counter**, which matches reality (~2 weeks to mould, [Scienceline](https://scienceline.org/2021/01/death-of-a-sourdough/)).
4. **No death while the user can't know**: show the next danger threshold with a date in `status`, the prompt widget and `--json` ("will spoil around Tue 16 Dec").
5. **Revival is always possible until spoilage** (KA: neglect alone is "just taking a very long nap" ([KA](https://www.kingarthurbaking.com/blog/2021/09/02/did-i-kill-my-sourdough-starter))). Revival costs several feeds over days, and loaf quality suffers for a while.
6. **Compare tama96**: death after 12+ h at zero meters ([tama96](https://github.com/siegerts/tama96)). This is much harsher than real sourdough. Don't copy that pacing.
7. **No "streak broken" shaming**: streaks pause in the fridge. Consider a "grace day" token like Streak Freeze.
8. **Clock honesty**: ignore backwards clock jumps. Forward jumps (time travel cheating) are allowed but flagged as an easter egg ("this starter seems to have aged unusually fast…").

---

## 2. Command surface

The human surface is the full-screen TUI (`starter` with no args). Subcommands serve quick pokes, scripts, prompts and agents (06).

| Command | Behaviour | Effort | Tier |
|---|---|---|---|
| `starter` | Open the TUI: living jar, kitchen, shelf of loaves, keyboard actions (`f` feed, `b` bake, `s` stir, `d` discard, `r` fridge, `?` help) | L | Core |
| `starter new [--name X]` | Adopt: the Day 0 flour-and-water scene, choose flour (whole wheat/rye/white) | M | Core |
| `starter feed [--ratio 1:5:5] [--flour rye:30] [--hydration 100]` | Feed. Defaults to sensible 1:1:1 or the last-used recipe. TUI shows the flour-dust burst and stir | M | Core |
| `starter status` / `look` | One-screen summary (non-interactive). `--json`, `--text` (screen-reader friendly), `--short` (prompt) | S | Core |
| `starter bake` | Bake sequence in the TUI: levain → bulk (stretch & fold mini-interaction) → shape → retard choice → score → oven (fire effect, rising loaf on a spring) → cool → **slice reveal** | L | Core |
| `starter name <new>` | Rename, with a typewriter/shimmer reveal | S | Core |
| `starter discard` | Pour off. Unlocks discard recipes (pancakes, crackers) as side-collectibles | S | Nice |
| `starter fridge` / `counter` | Move storage (slow time / normal time) | S | Core |
| `starter dry` | Make flakes (backup). Takes real time (spread → dry 1–2 days, unverified), produces a "flake jar" item | M | Core |
| `starter revive [--from-flakes]` | Revival flow | M | Core |
| `starter float` | Float test mini-game, deliberately unreliable with an explanation (04 §4) | S | Egg |
| `starter breadbox` | Loaf collection gallery with rotate/zoom and crumb views | M | Core |
| `starter card [--png|--gif|--ansi|--txt|--html] [loaf-id]` | Shareable loaf card | M | Core |
| `starter gift` / `starter adopt <code>` | Export/import a starter as a code (see §8) | M | Core |
| `starter list` / `switch <name>` | Multiple starters | M | Core |
| `starter timelapse [--days 7] [--speed 1d=20s]` / `starter demo` | Compressed simulation for demos and README recording; never touches real saves | M | Core |
| `starter memorial` | Grave/memorial wall for dead starters | S | Core |
| `starter journal` | Baker's log of feeds, notes, bakes (also agent journals, see 06) | S | Nice |
| `starter prompt [--format starship|posh|tmux|plain]` | Ultra-fast one-line status for prompts (§6) | S | Core |
| `starter remind` | Print the next feed time. Optionally install an OS reminder (§7) | M | Nice |
| `starter doctor` | Terminal capability report (truecolor, sync, glyph test grid, sixel) plus a fix-it guide | S | Core |
| `starter completions <shell>` | clap completions | S | Nice |

---

## 3. Moods, personality, time and season

- **Moods derived from simulation, not random**: *sleepy* (lag phase), *bubbly* (rising), *proud* (dome at peak), *deflated* (collapsed), *hangry* (hooch), *sulking* (sluggish after neglect), *chilly* (fridge), *zombie* (revived). The face/eyes on the jar plus a short status line. **Core, M.**
- **Personality traits fixed at birth** (seeded): dramatic (extra-big false rise), stoic, greedy (peaks fast), night owl (peaks later). This affects flavour text and small sim offsets. **Nice, M.**
- **Time of day**: kitchen window light changes (dawn pink, noon white, dusk orange, night with moon and stars) using an `hsl_shift` palette. Midnight feeds get a sleepy yawn. **Nice, M.**
- **Seasonal**: room temperature drifts with month and hemisphere (warmer summer = faster peaks; winter = slower), which is real (04 §1.3). The user sets hemisphere and climate in config, or picks a "kitchen temperature" slider (unverified whether to infer it). **Nice, M.**
- **Date events**: 16 Oct World Bread Day (unverified date), Pi day pie-crust gag, Halloween "jack-o'-lantern loaf" scoring pattern, winter holidays with snow on the window, the user's starter birthday ("Happy 1st birthday, Clint Yeastwood!"). **Egg, S each.**

---

## 4. Real-world tie-ins (without being creepy)

Rule of thumb (design opinion): use only local, non-identifying signals; never send anything off-machine; disclose them in `starter doctor`; make each opt-out-able.

| Signal | Use | Effort/Tier |
|---|---|---|
| System clock and local time zone | Day/night, seasons, birthdays | S, Core |
| Terminal size | Bigger window = more kitchen; tiny window = jar peeks through a porthole | S, Core |
| Uptime (`uptime_lib`) | "Your computer has been up 23 days. So has my hooch." | S, Egg |
| Git activity in cwd (`gix`, read-only, local commits only) | Flavour: busy-week commits get "stress-baking" lines; a commit on the starter's birthday triggers confetti. **Never** affects health (no punishing people for not coding) | M, Egg ⚠ (opt-in) |
| OS (`os_info`) | Kitchen decor changes: Windows/macOS/Linux mugs on the shelf | S, Egg |
| Locale (`sys-locale`) | Units (g vs cups), °C vs °F | S, Nice |
| Battery/CPU temp | Avoid; it feels creepy and is flaky (opinion) | — |

---

## 5. Streaks, achievements and the breadbox

- **Feed streaks** (days with at least one feed, or "fridge days" counting as kept-alive). **Core, S.**
- **Achievements** (Nice, M): "Survived the quiet period" (fed through days 3–6), "Peak perfection" (fed within 30 min of dome 5 times), "Hooch hero" (revived from black hooch), "Ear of the year", "Fool me once" (baked a fool's crumb), "Archivist" (dried flakes), "Generous" (gifted a starter), "Century" (100-day-old starter), "Boudin envy" (starter older than 1 year). ⚠ Keep them quiet: no popups during work, just a badge in the TUI.
- **Breadbox**: every loaf stored with seed, care summary, attributes and date. Each loaf renders identically forever from its seed (deterministic generation, see 02 testing). A rotating loaf view (donut.c-style) and a crumb view. **Core, M.**

---

## 6. Shell prompt and status bar integrations (owner in scope)

**Constraint**: prompts run the command on every prompt draw, so `starter prompt` must be **very fast** (target < 10 ms (design target, unverified feasibility on Windows with AV scanning)). It should read the save file, compute state in closed form, print one line and never take the write lock. Starship's global `command_timeout` defaults to **500 ms** ([starship config](https://starship.rs/config/)).

| Integration | How | Notes |
|---|---|---|
| **Starship** | `[custom.starter]` with `command = "starter prompt --format starship"`, `when = true`, `format`, `style` | On Windows the default custom shell is `cmd /C`. PowerShell gets `-NoProfile -Command -` automatically, and the docs show `shell = ['pwsh.exe','-NoProfile','-Command','-']` ([starship custom commands](https://starship.rs/config/)). Calling the exe directly avoids a shell hop (unverified starship option). |
| **oh-my-posh** | `command` segment with `cache: {duration: "5m", strategy: "session"}` | Cache keys and durations use Go durations ([oh-my-posh segment docs](https://ohmyposh.dev/docs/configuration/segment)). Command segment details unverified beyond the community example ([guide](https://nick2bad4u.github.io/OhMyPosh-Atomic-Enhanced/docs/PERFORMANCE-OPTIMIZATION-GUIDE.html)). |
| **PowerShell (plain)** | Wrap `prompt` function: `function prompt { "$(starter prompt) PS $($PWD)> " }` | Standard PowerShell prompt customisation (general knowledge) |
| **zsh / bash / fish** | `RPROMPT='$(starter prompt)'` / `PS1` with `$(…)` / `fish_right_prompt` | General shell knowledge |
| **tmux** | `set -g status-right '#(starter prompt --format tmux)'` with `status-interval 60` | tmux `#()` runs commands periodically (general knowledge) |
| **Claude Code status line / agent hints** | See 06 | |

Prompt content ideas: an icon + mood + countdown (`🫙 bubbly · peak in 2h`) and a plain-ASCII variant (`[jar] bubbly, peak 2h`), since emoji width varies (01 §2.1). ⚠ **Never print warnings in red on every prompt.** Escalate subtly (a single dot changes colour), and allow `--quiet-until hungry`.

---

## 7. Notifications and reminders

- **Pull, not push, by default**: prompt widget, `status`, and the TUI title (OSC 0 sets the window title, e.g. "Clint 🫧 peak soon"). **Core, S.**
- **Opt-in OS reminders**: Windows Task Scheduler / cron / launchd entry that runs `starter remind --notify` with a `notify-rust` toast at the predicted peak (Nice, M). ⚠ Default **off**, with quiet hours, and at most 1–2 per day.
- **Terminal bell** only when the TUI is open and the user enabled it (Egg, S).
- **Weekly fridge nudge** for fridge starters ("feed weekly" is the real rule ([KA](https://www.kingarthurbaking.com/blog/2023/10/18/forgot-to-feed-starter))).

---

## 8. Death, memorial, revival, flakes, multiple starters, gifting

- **Death** (owner decision): permanent after spoilage (pink streak or mould animation; text-effect "crumble"). **Core, M.**
- **Memorial**: a gravestone or memorial plaque in the kitchen with name, age, loaves baked and best loaf thumbnail. Keep it gentle and slightly funny; the 1996 Japanese Tamagotchi used a ghost by a gravestone, while US/EU units used a sanitised alien angel ([Tamagotchi history via search](https://www.wikiwand.com/en/Tamagotchi)). Offer "start anew from this starter's flakes" if available. **Core, S.**
- **Flakes**: the inventory item "flake jar (dated)". Reviving takes ~3–5 real days with a slow-wake animation. Flakes older than N months revive slower (vendors suggest 12–18 months best ([You Knead](https://www.youkneadsourdough.com.au/blogs/faq/how-long-do-dried-starter-and-flour-last))).
- **Multiple named starters**: a shelf of jars, each with its own sim. ⚠ Multiple starters multiply care burden; suggest the fridge for the others.
- **Gifting via export code**: serialize starter genome (seed, traits, maturity, lineage, microbe balance) → compress → base64url, optionally a QR (`qrcode` crate) for in-person sharing. The recipient gets a *daughter* starter (new age, inherits traits and lineage name "Clint Yeastwood II"). Include a checksum. Not secret, so codes can be posted publicly. **Core, M.**
  - Anti-cheat isn't important (single-player). Duplicated gifts are fine, which mirrors real starter sharing.
  - **Lineage tree** in the breadbox: "descended from a starter gifted by …" (the name is user-entered, not an account). **Egg, M.**

---

## 9. Shareable output (owner in scope)

- **Loaf card** (Core, M): a neofetch-style layout with the loaf portrait (half blocks) and crumb slice on the left; name, starter age, days fed, ear/crumb/crust ratings and a flavour line on the right; footer with a tiny watermark and the `starter` URL.
  - `--ansi`: paste into terminals or chat that preserves ANSI. `--txt`: plain Unicode, no colour. `--html`: spans. `--png`: rasterised (half-block pixels as rects + bundled font). `--gif`: the slice reveal or a rotating loaf (02 §2.12).
- **"Crumb shot" mode**: a full-screen slice reveal with the knife sweep (tachyonfx `sweep_in`) and crumb CA. Designed to be screenshotted. **Core, M.**
- **Time-lapse GIF**: 7 days compressed into 10 s of jar rising and falling. Excellent README material. **Nice, M.**
- **Verified seed**: cards include the loaf seed, so `starter card --from-seed X` re-renders it. Shareable "recipes" let others see the same loaf. **Egg, S.**

---

## 10. Time-lapse / demo mode (owner in scope)

- Separate sim instance with a virtual clock (`--speed 1d=20s`). Scripted user actions (feed at peak, one neglect episode, fridge week, bake) show the whole arc, including the **false rise and quiet period**. **Core, M.**
- Deterministic (seeded) so VHS tapes are reproducible (02 §2.11). Doubles as an onboarding tutorial ("watch a week in a minute").
- `starter demo --kiosk` loops forever as a conference/booth screensaver. **Egg, S.**

---

## 11. Hidden commands and secrets (Egg)

| Idea | Effort |
|---|---|
| `starter fed` / `starter feeed` → the jar burps (sl-style typo joke) | S |
| `starter pet` → the jar purrs (bubbles), "it's yeast, but thank you" | S |
| `starter hooch --drink` → refuses: "please don't." | S |
| `starter boudin` → claims lineage to 1849, then admits it's lying ([Boudin 1849](https://assets.atlasobscura.com/foods/sourdough-starter-san-francisco)) | S |
| Konami code in the TUI → disco oven (plasma palette) | S |
| Naming the starter "Clint Yeastwood" unlocks a cowboy hat sprite; "Bread Pitt" (unverified as common) a sunglasses sprite | S |
| `starter library` → a nod to the Puratos Sourdough Library with a "donate a sample" achievement ([Puratos](https://puratos.com/sustainability/heritage)) | S |
| Starter reaches 1,000 feeds → becomes a "mother", golden jar | S |
| `starter banana` → "pandemic mode": banana bread instead | S |
| Running `starter` at exactly 03:14 → pi loaf | S |
| `starter --version` shows the starter's age instead of the version, with the real version in small print ⚠ (could confuse scripts, so only when TTY) | S |
| Hidden "aliquot jar" view (bakers' rise-tracking trick) | S |
| `STARTER_THEME=1849` → sepia gold-rush palette | S |

---

## 12. Ideas flagged as potentially irritating (summary)

1. Notifications/bells by default ⚠ → opt-in only.
2. Red prompt warnings on every prompt ⚠ → subtle.
3. Death timers shorter than real sourdough ⚠ → ~2 weeks on counter, months in fridge.
4. Guilt messaging ("you abandoned me") ⚠ → keep tone warm and self-deprecating. The starter is a microbe colony with a sense of humour.
5. Requiring 12-hourly feeds to make a good loaf ⚠ → 1×/day should be enough for a good loaf; peak-timed feeds give a *great* one.
6. Git-activity tie-ins that judge productivity ⚠ → flavour only, opt-in.
7. Achievements popping up mid-work ⚠ → TUI-only.
8. Multiple starters multiplying chores ⚠ → fridge them.
9. Agents spending the user's tokens or interrupting tasks ⚠ → see 06 guardrails.
