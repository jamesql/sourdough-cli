# 01 — Simulation

Lives in `sourdough-sim`. Pure: no clock, no file access, no terminal. Given a state, a time span and the events inside it, it returns the next state. Grounded in [research 04](../research/04-sourdough-science.md); every constant here is a tuning starting point, and the **calibration scenarios in §8 are the contract**.

## 1. Shape of the API

```rust
pub struct Starter { pub genome: Genome, pub state: State, pub as_of: Timestamp }

pub fn advance(s: &Starter, to: Timestamp, env: &Env) -> Starter;      // pure fast-forward
pub fn apply(s: &Starter, at: Timestamp, action: Action, env: &Env) -> (Starter, Outcome);
pub fn observe(s: &Starter, env: &Env) -> Observation;                  // what a person could see and smell
pub fn forecast(s: &Starter, env: &Env) -> Forecast;                    // next peak, next danger threshold, with times
```

- `advance` never mutates and never reads a clock. Callers pass `to`.
- Every command, including read-only ones, calls `advance(saved, now)` in memory. Only mutating commands write the result back (D11).
- If `to < as_of` (clock moved backwards), elapsed time is zero.
- If the gap is implausibly large relative to file modification times, nothing special happens; time travel is allowed and merely noted (an easter egg hook, see 07).

`Env` carries the kitchen temperature and the caretaker policy (human or agent).

### Realism (D7, D8, D20)

The model is meant to be a twin of a real starter kept the same way. That sets these rules:

- **Real inputs.** Feeds are in grams of starter kept, flour and water. Flour is a real type (white, wholemeal, rye, or a blend). Kitchen temperature is what the keeper tells it: a fixed value, a day/night pair, or a logged reading whenever they update it. There is no invented seasonal drift; if the kitchen gets colder in winter, the keeper says so.
- **No gameplay tuning.** Constants are fitted to published timelines and measurements (research 04), never to make the experience shorter or kinder.
- **Honest about variance.** Real starters under the same schedule differ by days. The genome's seed places each starter within that real spread, so two starters do not behave identically, and the docs do not claim the model predicts any one jar exactly.
- **Sync.** `Action::Sync { observed }` lets the keeper report what their real jar did ("doubled in 5 hours", "no rise today", "hooch"). The model nudges its hidden state toward the nearest state consistent with that observation, so twin and jar stay together over weeks.

## 2. State

| Field | Range | Meaning |
|---|---|---|
| `yeast` | 0–1 | Leavening power |
| `lab` | 0–1 | Lactic acid bacteria; acid production and mould defence |
| `bloom` | 0–1 | Early gas-producing bacteria behind the false rise |
| `aab` | 0–1 | Acetic bacteria; vinegar note, slightly suppresses rise |
| `established` | 0–1 | How settled the culture is; gates yeast growth during creation |
| `food` | 0–1 | Available sugars; reset by feeding |
| `lactic`, `acetic` | ≥ 0 | Acid pools; `ph` is derived from their sum |
| `hydration` | 50–125 % | From feeding choices |
| `flour` | white / whole wheat / rye fractions | Food richness, speed, acetic lean, colour |
| `mass_g` | grams | Grows with feeds, shrinks with discard and bakes; drives jar fill level |
| `rise` | 0–3× | Height relative to post-feed level |
| `high_water` | 0–3× | Highest `rise` since the last feed (the smear on the glass) |
| `hooch` | 0–1 | Liquid layer depth and darkness |
| `spoilage` | 0–1 | Mould or pink streak progress; 1.0 is death |
| `maturity` | days | Count of successful feed cycles, capped growth per day |
| `storage` | counter / fridge / dried | Sets temperature and rate multipliers |
| `fed_at`, `peaked_at` | timestamps | For hunger, peak-timing scores and streaks |
| `born_at`, `died_at` | timestamps | Lifecycle |

`Genome` is fixed at birth: a 64-bit seed, a personality (dramatic, stoic, greedy, night owl) giving small offsets to rates, lineage (parent name and generation), and the birth flour.

A bounded `care_history` (last 30 cycles: feed time relative to peak, ratio, flour, storage) is kept with the starter for the bake.

## 3. Time stepping

- Fixed step: 10 minutes on the counter, 60 minutes in the fridge, none while dried.
- Two weeks on the counter is 2,016 steps; six months in the fridge is about 4,400. Both are well under a millisecond of work, which is what makes the lock-free prompt path viable.
- Any randomness inside a step (small rate jitter) comes from `fastrand` seeded with `genome.seed ^ step_index`, where `step_index` counts steps since birth. Two readers fast-forwarding from the same snapshot reach the same state.
- Steps are aligned to `born_at`, so splitting a span across several `advance` calls gives the same result as one call.

## 4. Dynamics

Per step, with temperature factor `θ(T) = Q10^((T − T_ref)/10)`, Q10 ≈ 3, clamped above an optimum (yeast ≈ 27 °C, LAB ≈ 32 °C; sources disagree on exact optima).

```
gate         = 0.05 + 0.95 · established
d yeast      = r_y · θ_y · yeast · food · gate · (1 − yeast)  −  starve_y
d lab        = r_b · θ_b · lab · food · (1 − lab)             −  starve_b
d bloom      = r_g · bloom · food · (1 − bloom)  −  k_kill · max(0, 4.5 − ph) · bloom
d established= k_est · max(0, 4.2 − ph) · (1 − established)
d food       = −k_f · (yeast·θ_y + lab·θ_b + bloom) · food
d acid       = k_a · lab · θ_b · food        split lactic/acetic by temperature, hydration, flour, aab
gas          = (yeast · θ_y · gate + 1.5 · bloom) · food · (1 − 0.3·aab)
d rise       = k_r · gas  −  k_c · rise · (1 − food_headroom)
```

- `starve_*` is zero while food remains and small afterwards. Once acid has been high for many days, `starve_b` accelerates; this is the "lactics kill themselves" mechanism that opens the door to spoilage.
- `ph` is a monotone map from total acid to roughly 6.0 → 3.4.
- **Dome and collapse.** `rise` climbs while gas outpaces collapse and falls once food is nearly gone. `observe` reports `dome` as the sign and size of `d rise`: convex while climbing, flat at peak, concave when falling.
- **Hooch** grows only when `food < ε`, at a temperature-scaled rate, and darkens with its own age.
- **Spoilage** grows only when `lab` has fallen below a floor *and* food has been absent for a long time; it is slower in the fridge and impossible when dried.

### Actions

| Action | Effect |
|---|---|
| `Sync { observed }` | Nudge hidden state toward what the keeper's real jar did (see Realism). Logged as an event. |
| `Feed { keep_g, flour_g, water_g, flour }` | Ratio and hydration follow from the grams. Dilute populations and acids by `1/(1+2r)`; `food = 1`; pH resets toward flour pH; `rise = 0`, `high_water = 0`; hooch stirred in (adds a little acid); mass increases; append to `care_history`. Rye and whole wheat feed faster and lean acetic. |
| `Discard { keep_g }` | Reduce mass. No change to concentrations. Required before feeding only when the jar would overflow. |
| `Stir` | Knocks `rise` down by a third, mixes hooch in. Mostly cosmetic and satisfying. |
| `PourHooch` | Removes hooch without adding its acid. |
| `Move { fridge \| counter }` | Changes storage. Moving out of the fridge leaves the starter sluggish for one cycle. |
| `Dry` | Starts a 24 h real-time drying process producing a dated flake jar. Does not consume the starter. |
| `TakeLevain` | Removes a portion for a bake and records the starter's state at that moment. |

Feeding twice within 20 minutes is a no-op that reports `already_fed` (idempotency for agent retries).

## 5. The first week

Birth state: high `bloom`, tiny `yeast`, small `lab`, `established = 0`, pH ≈ 6.

| Day | What the model does | What the keeper sees |
|---|---|---|
| 0–1 | Little activity | A paste. An occasional bubble. |
| 2–3 | `bloom` produces lots of gas | The **false rise**: dramatic, fast, smells funky |
| 3–5 | pH passes 4.5, `bloom` crashes; `established` still low so yeast is gated | The **quiet period**: "is it dead?" It is not. |
| 5–7 | `established` climbs, yeast takes off | Real, predictable rises with a clean dome |
| 7+ | `maturity` accumulates | Rises get stronger; flavour deepens for weeks |

The day numbers above are for the standard published schedule at 20–24 °C (daily feeds for two days, then every 12 hours). They are an outcome of the model, not a target: a cold kitchen, white flour only, or once-a-day feeding all push the real rise later, and the model follows.

**Readiness** (unlocks baking, D7): the real criterion, doubling within 6–8 hours of feeding on two consecutive cycles. There is no day gate.

During the quiet period the kitchen shows a small reassurance line the first time it happens ("Quiet is normal around now. Keep feeding."). This is the one tutorial moment the game insists on.

## 6. Decline, death and revival

Phases are derived from state, not timers. The table shows where the tuning should put them.

| Phase | Counter (≈22 °C) | Fridge (≈4 °C) | Signals |
|---|---|---|---|
| Hungry | ~1 day after feed | ~1 week | Collapsed, concave surface, acetone note |
| Hooch | 1–3 days | 1–4 weeks | Clear, then amber layer |
| Sluggish | 3–7 days | 1–2 months | Dark hooch, few bubbles, needs several feeds |
| Sour and weak | 7–10 days | 2–5 months | Grey cast, near-black hooch |
| Spoiling | 10–14 days | many months | First pink streak or mould speck; still recoverable by feeding |
| Dead | ~14 days+ | ≥ 6–12 months | Mould takes the jar |

Feeding during the spoiling phase halts spoilage growth and lets it recede slowly if the culture recovers. Drying is refused while spoiling (you cannot back up a mouldy starter). Once `spoilage` reaches 1.0 the starter is dead and no action brings it back.

- **Death is permanent** (D4). The starter moves to the memorial with its age, loaf count and best loaf.
- **Flakes.** `Dry` produces a flake jar holding the genome, maturity and flour. Reviving from flakes creates a new living starter with the same genome and name, lineage unchanged, starting dormant; it takes 3–5 days of feeding to reach readiness. Flakes older than 18 months wake a day or two slower. A flake jar is consumed when it is used, so keeping more than one is worthwhile.
- **Revival from neglect** is not a separate mode. A sluggish starter simply has low `yeast` and `lab`, so each feed recovers part of the population; it takes several daily feeds to produce a strong rise again, and loaves baked meanwhile reflect that.
- **Forecast.** `forecast` returns the time of the next phase change and the projected time of death if nothing is done. The TUI, `status` and JSON output always show it ("will start to spoil around Tue 16 Dec").

## 7. Caretaker policy

`Env.policy` changes two things only:

- **Agent-kept starters auto-fridge** when 36 hours pass with no care action (D16). This is applied inside `advance` as a synthetic `Move { fridge }` at that moment, so it is deterministic. On the next feed the starter returns to the counter.
- **Streaks** count days with a feed, or days spent in the fridge, for both humans and agents.

Humans can enable the same auto-fridge in config (`care.auto_fridge_hours`), default off.

## 8. Calibration scenarios (the contract)

These are scenario tests in `sourdough-sim`. Constants are tuned until all pass, at base temperature 22 °C, white flour, 1:1:1 unless stated.

| # | Scenario | Must hold |
|---|---|---|
| C1 | New wholemeal starter at 21 °C on the standard schedule (feeds at 24 h and 48 h, then every 12 h, 1:1:1) | False rise peaks on day 2–3 with `rise ≥ 1.8`; a quiet stretch of at least two days follows with no cycle above `rise 1.3`; readiness between day 5 and day 8 across 50 seeds, median day 6–7 |
| C2 | Same, fed once every 24 h throughout | Readiness later than C1 for the same seed; median day 8–11 |
| C3 | Same as C1 at 17 °C | Readiness median later than day 9; some seeds beyond day 14 |
| C3b | Same as C1 at 26 °C | Readiness median day 5–6; never before day 4 |
| C4 | Mature starter, fed, then left on the counter | Peak 5–8 h after feed; visible hooch by 36 h; spoiling begins day 10–12; dead day 13–16 |
| C5 | Mature starter, fed, then left in the fridge | Alive and revivable at 60 days; dead no earlier than 180 days |
| C6 | Mature starter neglected 6 days on the counter, then fed daily | Reaches `rise ≥ 2.0` within 8 h again after 3–4 feeds |
| C7 | Kitchen at 27 °C vs 18 °C | Time to peak is roughly 40 % shorter at 27 °C and 50 % longer at 18 °C |
| C8 | 1:5:5 feed vs 1:1:1 | Peak arrives later (10–14 h) and holds longer |
| C9 | `advance(a→c)` vs `advance(a→b)` then `advance(b→c)` | Identical state, bit for bit |
| C10 | Agent policy, no care for 5 days | Starter is in the fridge from hour 36 and nowhere near spoiling |

## 9. What `observe` returns

The renderer and the text describer both consume the same `Observation`, which is how the picture and the words stay in agreement.

```rust
pub struct Observation {
    pub phase: Phase,            // Newborn, FalseRise, Quiet, Rising, Peak, Falling, Hungry, Hooch, Sluggish, Sour, Spoiling, Dead, Chilled, Dried
    pub mood: Mood,              // sleepy, bubbly, proud, deflated, hangry, sulking, chilly, groggy
    pub fill: f32,               // jar fill fraction from mass and rise
    pub rise: f32, pub high_water: f32,
    pub dome: f32,               // −1 concave … +1 convex
    pub activity: f32,           // bubble spawn rate driver
    pub bubble_size: f32,        // bigger near peak and during false rise
    pub hooch_depth: f32, pub hooch_darkness: f32,
    pub body_colour: Rgb,        // from flour mix, acid, greyness
    pub spoilage: f32,           // drives pink streaks and mould specks
    pub smell: &'static [Note],  // "fruity", "yoghurty", "acetone", "gym sock", …
    pub ready_to_bake: bool,
}
```
