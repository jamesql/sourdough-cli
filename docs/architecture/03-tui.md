# 03 — TUI

Lives in the `starter` binary. Running `starter` with no arguments on a TTY opens it. With no TTY it prints `status` text instead and never emits escape sequences.

## 1. Screens

| Screen | Purpose | Enter |
|---|---|---|
| **Kitchen** | Home. The living jar, status, forecast. | Startup |
| **Adoption** | First run or new starter: pick flour, mix flour and water, name it (name reveal effect) | No starters exist, or `n` on the shelf |
| **Feed** | Not a separate screen: an overlay sequence on the kitchen. Discard pour, flour dust burst, water, stir, rubber band snaps to the new level. About 4 seconds, skippable. | `f` |
| **Feed options** | Small panel: ratio (1:1:1, 1:2:2, 1:5:5), flour mix, hydration. Remembers the last recipe. | `F` |
| **Bake** | The current step of a real-time bake; between steps the dough sits in the kitchen beside the jar (see [04](04-bake-and-loaf.md)) | `b` when ready, or when a bake is in progress |
| **Slice reveal** | The crumb shot. Knife sweep, then the cross-section. Built to be screenshotted. | End of bake; `enter` on a loaf |
| **Breadbox** | Gallery of every loaf: rotating loaf, crumb view, attributes, care summary | `l` |
| **Card** | Preview a loaf card and export it | `c` on a loaf |
| **Shelf** | All starters as jars; switch, adopt, gift, see flake jars | `tab` |
| **Journal** | Timeline of feeds, bakes and notes, including agent entries | `j` |
| **Memorial** | Plaques for dead starters | `m`, or automatically on death |
| **Time-lapse** | Sandbox playback of a week | `t` |
| **Doctor** | Capability report and glyph test grid | `starter doctor` or `D` |
| **Help** | Key reference overlay | `?` |

## 2. Keymap (kitchen)

| Key | Action |
|---|---|
| `f` / `F` | Feed with last recipe / open feed options |
| `s` | Stir |
| `d` | Discard |
| `h` | Pour off hooch |
| `r` | Move to fridge or back to counter |
| `x` | Dry flakes (backup) |
| `b` | Bake (shows why not, if not ready) |
| `n` | Rename |
| `l` `j` `m` `tab` `t` | Breadbox, journal, memorial, shelf, time-lapse |
| `space` or click on jar | Poke: the jar wobbles on a spring and a few bubbles release |
| `?` | Help |
| `q`, `esc`, `ctrl+c` | Quit (state is saved first) |

Every action has a visible key hint at the comfortable breakpoint and up. Destructive actions (discarding everything, deleting flakes) ask for a second keypress.

## 3. Structure

A small Elm-style loop, hand-rolled on ratatui.

```rust
struct App { store: Store, starter: Starter, screen: Screen, caps: Caps, clock: Box<dyn Clock>, fx: EffectStack }

enum Msg { Key(KeyEvent), Mouse(MouseEvent), Resize(u16, u16), Focus(bool), Tick(Duration), SimMinute, Quit }

fn update(app: &mut App, msg: Msg) -> Vec<Cmd>;   // Cmd: Persist, PlayEffect, SwitchScreen, Export, …
fn view(app: &mut App, frame: &mut Frame);
```

- **One thread owns the terminal.** A second thread reads crossterm events into a channel; the main loop selects between events and the frame timer.
- **Simulation cadence.** While the TUI is open, `advance(starter, clock.now())` runs once a second in memory so the jar tracks real time. The result is persisted only when the user acts, every 5 minutes, and on exit.
- **External changes.** The save file's modification time is checked every 2 seconds. If an agent or another terminal fed the starter, the TUI reloads and plays the feed overlay with a note saying who did it.
- **Clock** is a trait: `SystemClock` normally, `VirtualClock` for time-lapse, demos and tests.

## 4. Terminal lifecycle

- Enter: raw mode, alternate screen, hide cursor, enable mouse (SGR) and focus events. Use `ratatui::init()`-style setup with a panic hook that restores the terminal before printing the panic.
- Exit paths that must all restore the terminal **and** persist state: `q`/`esc`/`ctrl+c` (a key event in raw mode), SIGTERM and SIGHUP on Unix, console close on Windows (`signal-hook` / console control handler), and panics.
- **Windows**: accept only `KeyEventKind::Press`; otherwise every key fires twice.
- The window title is set to a short status ("Clint · peak soon") via OSC 0 while open and restored on exit.

## 5. Tone

All copy lives in one module with a small phrase bank keyed by phase and mood, chosen deterministically from the starter's seed and the day so it does not flicker between frames. The voice is a microbe colony with a sense of humour: warm, a little smug at peak, self-deprecating when neglected. It never says "you abandoned me".

## 6. Accessibility

- Reduced motion is honoured throughout (see [02](02-rendering.md) §2).
- State is never carried by hue alone: phases also differ in shape (dome vs sag, band of hooch) and in a text label.
- A screen reader user is pointed at the headless commands; `starter status --text` gives a full prose description of what the jar looks like. The TUI itself does not try to be screen-reader friendly.
