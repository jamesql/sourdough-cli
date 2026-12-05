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

The bake sequence then adds **skill inputs**, each 0–1.

## 2. The sequence

About two to three minutes at the keyboard. Each stage is a short scene with one decision or one small interaction. Every stage is skippable, which takes a middling result for it.

| Stage | Scene | Interaction | Produces |
|---|---|---|---|
| Levain | A spoonful lifted from the jar, stringy if ripe | None; shows how ripe it is and what that will mean | Levain snapshot |
| Mix and autolyse | Flour and water fold into a shaggy mass (metaballs) | Choose flour blend and hydration (70 / 75 / 80 %) | `hydration`, `flour` |
| Stretch and fold | Dough in a tub, four folds | Press on the beat as the dough relaxes; four rounds | `gluten` |
| Bulk | Dough rising against a marked tub, clock spinning | Stop the bulk when you judge it right. The correct target depends on kitchen temperature and vigour, and is hinted, not shown. | `bulk_error` (signed: under or over) |
| Shape | Hands tighten the dough | Choose boule or batard; gentle or tight shaping | `shape`, `shaping` |
| Proof | Banneton | Choose: bake now, or **cold retard** overnight | `retard`, and proof error from the poke test read |
| Score | Top-down view of the loaf | Pick a pattern (single slash, cross, wheat, spiral, custom with arrow keys) and a blade angle | `score_pattern`, `scoring` |
| Oven | Dutch oven on a glowing element; lid comes off halfway | Decide when to pull it out as the crust darkens | `bake_colour` |
| Cool | Loaf on a rack, steam rising | Wait 20 real seconds or slice early (slicing hot makes the crumb gummy) | `sliced_hot` |
| Slice | Knife sweep, crumb reveal, verdict text | — | The loaf |

**Cold retard** (D9, open question 3). Choosing it ends the session's bake at the proof stage with the dough in the fridge. Any time from 8 to 48 real hours later, the bake resumes at scoring. It earns blisters and flavour depth. Left longer than 48 hours it overproofs.

**Oven scene.** The fire effect drives the element and a glow buffer lights the oven walls. When the lid lifts, the loaf rises on a damped spring whose target height is the loaf's computed oven spring, the score opens into an ear in proportion to its computed size, and the crust colour runs along the browning gradient as time passes. The outcome is determined before the scene plays; the animation shows it.

**Headless bake.** `starter bake` outside the TUI takes the same decisions as flags (`--hydration 75 --shape batard --retard --score wheat`). Interaction-based skills (`gluten`, bulk and proof timing, scoring) are fixed at 0.7, a competent but not masterful baker, unless given explicitly. A retarded headless bake is completed with `starter bake --resume`.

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
