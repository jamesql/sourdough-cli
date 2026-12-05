# 04 — Bake and loaf

The bake is the payoff. It turns a week (or a year) of care into one loaf with a visible verdict: oven spring, ear, crust and, above all, the crumb. Baking does not end the starter; it uses a portion and the starter lives on. Grounded in [research 04](../research/04-sourdough-science.md) §6 and §8.

## 1. Inputs

At the moment of `TakeLevain` the simulation records a **levain snapshot**:

| Input | From |
|---|---|
| `vigour` | `yeast` × how close to peak the starter was when taken (best just before or at the dome) |
| `acid_total`, `acetic_share` | Acid pools |
| `over_ripe` | How far past peak (proteases weaken gluten) |
| `maturity` | Days of successful cycles |
| `flour` | Flour mix |
| `care` | From `care_history`: fraction of recent feeds near peak, longest neglect in the last 14 days, fridge days |

The bake then adds **process inputs** from what the keeper actually did and when, each 0–1.

## 2. The sequence

The bake runs in **real time** (D9). A real sourdough loaf takes one to two days from levain to slicing, and so does this one. Each step opens a short scene with a decision or a small interaction; between steps the dough sits in the kitchen, visibly fermenting, and the simulation keeps running whether or not the terminal is open. The kitchen always shows what the dough is doing and when the next step is likely due. Timing is judged the way it is in a real kitchen: by when you actually came back.

The recipe is in real grams, shown at the start and exportable (`starter bake --recipe`), so a keeper can bake a real loaf alongside.

| Step | Real duration | Scene | Keeper's part | Produces |
|---|---|---|---|---|
| Levain build | 4–12 h, by temperature and ratio | A second small jar rising beside the starter | Build it; use it near its peak | Levain snapshot (§1) |
| Mix and autolyse | 30–60 min | Flour and water fold into a shaggy mass (metaballs) | Choose flour blend and hydration (grams) | `hydration`, `flour` |
| Add levain and salt | minutes | Pinched and squeezed in | — | Bulk clock starts |
| Stretch and fold | Every ~30 min over the first 2–3 h | Dough in a tub, stretching further each round | Come back and fold; each fold done near its time adds strength | `gluten` |
| Bulk fermentation | 4–12 h, by dough temperature | Dough climbing a marked tub, bubbles on top and at the edges | Decide when it is done. The right rise depends on temperature (about 30 % at 27 °C, 75–100 % at 21 °C). Nothing stops it for you. | `bulk_error` (signed) |
| Shape | minutes, plus 20–30 min bench rest | Hands tighten the dough | Boule or batard; gentle or tight | `shape`, `shaping` |
| Final proof | 1–4 h on the counter, **or** 8–48 h cold retard in the fridge | Banneton; a poke test you can run | Choose counter or fridge; decide when to bake | `retard`, proof error |
| Score | minutes | Top-down view of the loaf | Pick or draw a pattern; choose blade angle | `score_pattern`, `scoring` |
| Bake | ~20 min lid on, ~20–25 min lid off | Dutch oven on a glowing element; oven spring when the lid lifts | Take the lid off; pull the loaf when the crust is where you want it | `bake_colour` |
| Cool | 1–2 h | Loaf on a rack, steam thinning | Wait, or slice early (a hot loaf slices gummy) | `sliced_hot` |
| Slice | — | Knife sweep, crumb reveal, verdict | — | The loaf |

Consequences of absence are the real ones. Forget the bulk overnight on a warm counter and the dough overproofs. Leave a retard past about 48 hours and it overproofs in the fridge. Leave the loaf in the oven and it burns. The dough is only dough, though: a ruined bake costs the loaf, never the starter.

**Oven scene.** The fire effect drives the element and a glow buffer lights the oven walls. When the lid lifts, the loaf rises on a damped spring whose target height is the loaf's computed oven spring, the score opens into an ear in proportion to its computed size, and the crust runs along the browning gradient as the real minutes pass. The physical outcome is determined by the state going in; the animation shows it.

**Headless bake.** Each step is its own command so scripts and agents can bake across sessions: `starter bake start`, `bake mix`, `bake fold`, `bake shape`, `bake proof [--retard]`, `bake score`, `bake oven`, `bake out`, `bake slice`, plus `bake status`. Interactions that need hands at a keyboard (scoring, shaping finesse) take flags, with a competent default of 0.7. An agent-kept dough moves itself to the fridge at the end of its bulk window if nobody is there, mirroring the starter's auto-fridge.

**Time-lapse.** `starter timelapse --script bake` plays a whole bake in a minute in a sandbox. It is the only place a bake is compressed.

## 3. Care-to-loaf mapping

Each attribute is 0–1 unless noted. Weights are tuning values.

| Attribute | Formula sketch | Reads as |
|---|---|---|
| `proof` (signed) | `bulk_error` + proof error + over-long retard; negative under, positive over | Root cause of most crumb outcomes |
| `spring` | `vigour × gluten × (1 − |proof|) × steam`, reduced by `over_ripe`; underproofed loaves get height plus ruptures | Loaf height and dome |
| `ear` | `vigour × gluten × (1 − |proof|) × scoring`, reduced by `over_ripe` | Size of the flap along the score |
| `crumb_open` | `vigour × fermentation × hydration factor × gentle shaping` | Mean hole size |
| `crumb_type` | From `proof` and `vigour`: see below | Which crumb generator runs |
| `crust_colour` | `bake_colour × residual sugar` (overproofing lowers sugar, so paler) | Position on cream → mahogany → near-black |
| `blisters` | `retard × vigour` | Blister density on the crust |
| `sour` | `acid_total`, sharpened by `acetic_share`, raised by retard | Tasting note |
| `depth` | `maturity` (saturating over about 60 days) + retard | Rarity of complex tasting notes |
| `gummy` | `sliced_hot` or strongly underproofed | Glossy dense patches in the crumb |

Crumb types:

| Type | Condition | Look |
|---|---|---|
| Open and even | `|proof|` small, good vigour and gluten | Glossy, irregular-but-balanced holes |
| Tight | Low hydration, tight shaping, or mild overproof | Small even cells |
| Fool's crumb | Underproofed | Dense crumb with large tunnels in the upper half |
| Collapsed | Overproofed | Flat loaf, dense layer at the bottom, torn large holes |
| Dense | Weak or neglected starter | Brick; few holes; gummy |

The verdict screen lists attributes separately with plain causes ("Tunnels up top: the bulk ended early. Your starter was strong; the timing wasn't."). There is no single score. A short tasting note is composed from `sour`, `depth` and flour.

A week-old starter makes a real but modest loaf: `depth` is low and vigour is not yet at its ceiling. Loaves visibly improve over the first month, which is the reason to keep going.

## 4. Loaf genome

A loaf is stored as data, not pixels.

```rust
pub struct Loaf {
    pub id: LoafId, pub seed: u64, pub render_version: u16,
    pub baked_at: Timestamp, pub starter: StarterRef,   // name, age in days, lineage, keeper (human or agent name)
    pub shape: Shape, pub score_pattern: ScorePattern, pub flour: FlourMix,
    pub attrs: LoafAttrs,                               // everything in §3
    pub causes: Vec<Cause>,                             // the explanations shown at the verdict
    pub tasting_note: String,
}
```

- The same `Loaf` always renders the same image. `render_version` is bumped whenever a generator changes in a way that would alter old loaves; old versions are either kept or old loaves are accepted to change, decided per change.
- `starter card --from-seed` style sharing works because a loaf is fully described by a compact code (same encoding as gift codes, see [05](05-cli-and-data.md) §6).

## 5. Generating the picture

**Exterior (side view).** A superellipse profile whose height comes from `spring` and whose spread comes from overproofing. Crust colour from the browning gradient modulated by fBm noise, darker on the ear's edge and the base. Blisters are thresholded high-frequency noise. A flour dusting follows the banneton's spiral rings as a masked pale noise layer, broken by the score. The ear is a displaced ridge along the score line casting a small shadow.

**Crumb (cross-section).** Inside the loaf outline:

1. Seed gas cells with cellular (Worley) noise; mean cell size from `crumb_open`, variance from irregularity.
2. Domain-warp the field upward and outward so holes stretch the way the loaf expanded.
3. Run a few cellular-automaton merge passes where gluten is weak; this is what produces tunnels and torn holes.
4. Apply the crumb type: fool's crumb biases large merges to the upper half and compresses the rest; collapsed flattens the outline and compacts the bottom band; dense suppresses nearly all cells.
5. Shade: hole interiors darker with a lit lower rim (glossy membrane), crumb in a warm cream that shifts with flour, a thin dark crust line, `gummy` adds glossy grey patches.

At the luxurious breakpoint the crumb is about 90×50 pixels, enough for the structure to read clearly.

**Rotating loaf (breadbox).** A parametric lumpy ellipsoid with the crust texture mapped on, lit from the window side, z-buffered into half-block pixels.

## 6. Loaf cards

Built by `sourdough-export`. One layout, several encoders.

```
┌──────────────────────────────────────────────────────────────┐
│  [ loaf exterior ]   Clint Yeastwood · loaf #12              │
│                      baked 14 Dec 2026 · starter age 9 days  │
│  [ crumb slice   ]   spring ▰▰▰▰▱   ear ▰▰▰▱▱   crumb: open  │
│                      crust: deep golden · blistered          │
│                      "tangy, wheaty, a little green apple"   │
│                      kept by: sam             code: SD1-…    │
└──────────────────────────────────────────────────────────────┘
```

| Format | How |
|---|---|
| `ansi` | The card as SGR-coloured text; pastes into terminals |
| `txt` | Plain Unicode, no colour, density glyphs for the art |
| `html` | A `<pre>` with coloured spans |
| `png` | Art region drawn as exact rectangles per pixel at an integer scale; text rasterised with a bundled OFL monospace font via `fontdue` |
| `gif` | The slice reveal or the rotating loaf, a few seconds, encoded with the `gif` crate using a per-card fixed palette |

- Cards for loaves from agent-kept starters carry a small "kept by an agent" mark and the agent's name; mixed custody shows both keepers.
- Export never touches the network. `--copy` puts the ANSI or text form on the clipboard via OSC 52 where supported.
