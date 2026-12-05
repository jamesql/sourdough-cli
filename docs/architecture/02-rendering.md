# 02 — Rendering

Lives in `sourdough-render`. It turns an `Observation` (or a loaf genome) plus elapsed time into cells in a ratatui `Buffer`. It does no terminal I/O, so every frame can be produced in tests. Grounded in [research 01](../research/01-terminal-graphics.md) and [02](../research/02-stack-comparison.md).

## 1. Pipeline

```
Observation ─┐
             ├─► Scene (owns animation state: particles, heightfield, springs)
elapsed dt ──┘         │ paint
                       ▼
               PixelCanvas  (W × 2H linear-light RGB + per-pixel alpha layers)
                       │ post: glow, vignette, time-of-day tint
                       ▼
               Quantiser    (colour tier: truecolor / 256 / 16 / mono)
                       │ pack two pixels per cell as ▀ with fg+bg
                       ▼
               ratatui Buffer ◄── detail overlay glyphs, text, chrome widgets
                       │ tachyonfx effects (transitions, shimmer)
                       ▼
               terminal.draw(), wrapped in synchronized output
```

- **PixelCanvas** is the one place art is drawn. Each terminal cell holds two vertically stacked pixels, giving roughly square pixels. At 100×30 the scene area is about 70×56 pixels; at 140×40 about 100×76.
- Painting happens in linear light with alpha; conversion to sRGB happens once in the quantiser. Gradients are interpolated in OKLab (`palette`, `colorgrad`).
- **Detail overlay**: after packing, a second pass may replace selected cells with a two-colour glyph for finer shape (bubble outlines, flour specks, crumb holes). Which glyph set is allowed depends on the glyph tier (§2).
- **Chrome** (panels, labels, key hints) is ordinary ratatui widgets drawn around and over the canvas.
- **tachyonfx** runs last, on cells, for scene transitions and text effects.

## 2. Capability tiers

Detected once at startup by `starter` and passed to the renderer as a `Caps` value. `starter doctor` prints it with a test grid. All tiers can be forced by flag, env var or config.

| Axis | Tier | When | Behaviour |
|---|---|---|---|
| Colour | `truecolor` | `COLORTERM=truecolor/24bit`; any Windows 10 1703+ (assumed, since Windows Terminal cannot be detected); Terminal.app on macOS 26+ | Full pipeline |
| | `256` | `TERM` contains `256color`; older Terminal.app | Nearest xterm-256 colour in OKLab with ordered (Bayer 4×4) dithering |
| | `16` | Anything else with colour | A separate hand-authored palette per scene; no gradients, shapes carry the image |
| | `mono` | `NO_COLOR` set | Shapes with bold/dim/reverse and density glyphs (`░▒▓█`) |
| Glyphs | `half` | Always available | `▀▄█` only. The baseline and the design target. |
| | `quad` | Default on | Adds quadrants U+2596–U+259F to the detail overlay |
| | `fine` | Opt-in (`--glyphs fine`) | Adds sextants, octants and braille for monochrome detail. Off by default because font and terminal support is patchy. |
| Sync | on / off | Always emitted; ignored by terminals without it | Each frame wrapped in `ESC[?2026h … ESC[?2026l` |
| Background | dark / light | OSC 11 query with a 50 ms timeout, default dark | Chooses chrome palette so text stays legible on light themes |
| Motion | full / reduced | `--reduced-motion`, `STARTER_REDUCED_MOTION=1`, config | Reduced: no particles, no shimmer; state changes cross-fade; the jar updates once a second |

Rules: no emoji in the canvas (D6); nothing the user needs to understand may depend on the `fine` tier; error-diffusion dithering is never used on moving content.

## 3. Frame loop

- **Fixed-timestep animation** at 60 Hz, decoupled from rendering. All motion is driven by elapsed `Instant`, never frame count.
- **Render rate**: 30 fps ambient; 60 fps during bursts (feed, oven spring, slice); 10 fps when the terminal reports focus lost; 1 fps in reduced motion. When nothing is animating (dead, dried, memorial text settled) the loop blocks on input.
- **Bandwidth guard**: colours are quantised to 6 bits per channel before diffing so near-identical cells compare equal, and only the scene region is animated. Estimated worst case is about 4 MB/s for a full 80×40 repaint at 30 fps; a `--low-bandwidth` setting drops to 10 fps and disables glow for SSH.
- **Resize**: re-layout, rebuild the canvas at the new size, force a full redraw. Animation state is resolution-independent (stored in normalised jar coordinates), so the jar survives a resize without a jump.

## 4. The jar (the hero)

Drawn back to front. Everything marked ◆ is driven by the `Observation`.

| Layer | Technique | Driven by |
|---|---|---|
| Kitchen backdrop | Vertical OKLab gradient wall, a window with sky colour, shelf with loaves from the breadbox | Local time of day; season; ◆ loaf count |
| Window light | Soft additive light cone across the counter and jar, blurred | Time of day |
| Jar back glass | Darkened, slightly tinted copy of the backdrop | — |
| Starter body | Filled region under a **1D heightfield surface**. Body colour with fBm noise for paste texture. | ◆ `fill`, `rise`, `body_colour` |
| Surface | Damped wave equation on the heightfield; rest shape is a dome whose curvature follows ◆ `dome` (convex rising, flat at peak, sagging when falling) | ◆ `dome` |
| Bubbles inside | Metaball field of slow-moving gas cells, denser near the glass; pixels inside a bubble are lightened and rim-shaded | ◆ `activity`, `bubble_size` |
| Rising bubbles and pops | Particles that grow as they rise, pop at the surface into a 3-frame ring, and kick the heightfield | ◆ `activity` |
| High-water smear | Translucent streak on the glass at the highest point reached this cycle | ◆ `high_water` |
| Hooch | A flat liquid band above the body with its own gentler surface wave and a refraction shimmer | ◆ `hooch_depth`, `hooch_darkness` |
| Spoilage | Pink streaks and fuzzy specks spreading by cellular automaton over the surface | ◆ `spoilage` |
| Front glass | Fresnel-style edge highlights, a moving specular streak, condensation droplets when chilled | Storage; time of day |
| Rubber band | The baker's marker at the post-feed level | ◆ feed level |
| Lid, label | Cloth cover or lid; a hand-lettered label with the starter's name | Name |
| Face (optional) | Two eyes and a mouth on the label, expressing mood. Config toggle; default on. | ◆ `mood` |

A viewer should be able to read the state at a glance: lots of big bubbles and a proud dome means feed-or-bake time; a concave surface with a smear above it means it has peaked and fallen; a dark band on top means neglect.

Storage variants: in the fridge the scene shifts to a cool blue interior with a door-light glow and almost no bubbles; dried shows a small jar of flakes on the shelf.

## 5. Effects catalogue

| Effect | Technique | Used for |
|---|---|---|
| Particles | Position, velocity, age, colour ramp; buoyancy or gravity plus noise drift | Bubbles, steam, flour dust on feed, oven sparks, confetti |
| Metaballs | `Σ r²/d²` thresholded on the canvas | Gas cells in the starter; dough blobs during mixing |
| Heightfield wave | 1D damped wave with impulses | Starter surface, hooch surface, water in the float test |
| Springs | Closed-form damped spring | Oven spring, jar wobble when poked, panels and counters |
| Fire | Doom-style heat propagation with a 37-step palette | Oven element; a dim slow variant for the oven light |
| Glow | Bright sources to a side buffer, two-pass box blur, additive composite | Oven, window light, fridge door light |
| Noise | OpenSimplex2 fBm, cellular/Worley, domain warp (`fastnoise-lite`) | Paste texture, crust browning, blisters, crumb, flour dusting |
| Cellular automata | Growth and merge rules | Crumb holes, mould spread |
| Palette shift | HSL shift over the whole scene (tachyonfx) | Dawn, noon, dusk, night |
| Transitions | tachyonfx dissolve, sweep, radial and wave patterns | Scene changes, the knife sweep |
| Text effects | Typewriter, shimmer, gradient text (own code or `aisling`) | Name reveal, bake verdicts, memorial |
| Rotating loaf | Parametric surface with z-buffer, shaded into half-block pixels | Breadbox turntable |

Flashing limit: no effect may change more than a quarter of the screen's luminance more than three times a second.

## 6. Layout breakpoints

| Size | Layout |
|---|---|
| below 60×20 | "Porthole": a small jar and one status line, with a hint to enlarge the window |
| 60×20 to 99×29 | Compact: jar centred, one-line status above, key hints below |
| 100×30 to 139×39 | Comfortable: jar and counter on the left two-thirds; status panel (phase, smell, forecast, streak) on the right |
| 140×40 and up | Luxurious: full kitchen with window, shelf of loaves, second and third jars visible, journal excerpt |

The jar is always drawn from the same normalised description; only the pixel budget and the amount of surrounding kitchen change.

## 7. Determinism and testing

- Scenes take a seeded RNG and a supplied time; nothing reads the wall clock. Frame N of a scene is reproducible.
- **Snapshot tests** render scenes to `TestBackend` at fixed sizes, tiers and times, and snapshot with `insta`. A custom serializer records glyph plus fg/bg per cell, since the default text dump may omit styles (to verify).
- **Tier tests** assert that every scene renders without panicking and without out-of-tier glyphs at each colour and glyph tier and at each breakpoint.
- **Budget tests** measure frame time for the jar at 140×40; target under 4 ms per frame so 60 fps has headroom.
- An image dump helper writes any canvas to PNG for eyeballing during development; it reuses the card exporter.
