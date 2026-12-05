//! The full-screen kitchen (03-tui).
//!
//! `app` holds the state and `update`; `view` draws it; this module owns the
//! terminal: setup and restore on every exit path (normal quit, Ctrl+C,
//! SIGTERM/SIGHUP, console close on Windows, panics), the input thread, the
//! frame loop with synchronized output, and saving on the way out.

pub mod app;
pub mod bake;
pub mod dump;
pub mod fixture;
pub mod view;
pub mod view_bake;

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    self, DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture, Event,
    KeyEventKind,
};
use ratatui::crossterm::terminal::{
    BeginSynchronizedUpdate, EndSynchronizedUpdate, EnterAlternateScreen, LeaveAlternateScreen,
    SetTitle, disable_raw_mode, enable_raw_mode,
};
use ratatui::crossterm::{cursor, execute, queue};
use ratatui::{Terminal, backend::CrosstermBackend};
use sourdough_render::{Background, Caps, ColorTier, GlyphTier, Motion};
use sourdough_store::{Actor, ColorOverride, Store};

use crate::clock::SystemClock;
use crate::detect::{self, Detect};
use app::{App, Cmd, Msg};

/// Maps terminal detection onto the renderer's capabilities.
pub fn caps_from(d: &Detect) -> Caps {
    Caps {
        color: match d.color {
            detect::ColorTier::Truecolor => ColorTier::TrueColor,
            detect::ColorTier::Ansi256 => ColorTier::Ansi256,
            detect::ColorTier::Ansi16 => ColorTier::Ansi16,
            detect::ColorTier::Mono => ColorTier::Mono,
        },
        glyphs: GlyphTier::Quad,
        background: match d.background {
            detect::Background::Light => Background::Light,
            _ => Background::Dark,
        },
        motion: if d.reduced_motion {
            Motion::Reduced
        } else {
            Motion::Full
        },
    }
}

/// Applies `config.toml`'s display overrides on top of detection.
pub fn caps_with_config(mut caps: Caps, cfg: &sourdough_store::Config) -> Caps {
    caps.color = match cfg.display.color {
        ColorOverride::Auto => caps.color,
        ColorOverride::Never => ColorTier::Mono,
        ColorOverride::Ansi16 => ColorTier::Ansi16,
        ColorOverride::Ansi256 => ColorTier::Ansi256,
        ColorOverride::Truecolor => ColorTier::TrueColor,
    };
    match cfg.display.motion {
        sourdough_store::Motion::Reduced | sourdough_store::Motion::Off => {
            caps.motion = Motion::Reduced
        }
        sourdough_store::Motion::Full => caps.motion = Motion::Full,
        sourdough_store::Motion::Auto => {}
    }
    caps
}

pub fn caps_name(c: &Caps) -> String {
    format!(
        "{} {:?} {:?} {:?}",
        c.color.name(),
        c.glyphs,
        c.background,
        c.motion
    )
    .to_lowercase()
}

/// Set by signal and console handlers; the loop saves and leaves when it sees it.
static STOP: AtomicBool = AtomicBool::new(false);
/// Set once the loop has saved and restored the terminal (the Windows console
/// handler waits for it before letting the process die).
static DONE: AtomicBool = AtomicBool::new(false);

/// Leaves the terminal as it was found. Safe to call more than once.
fn restore_terminal() {
    let mut out = io::stdout();
    let _ = execute!(
        out,
        EndSynchronizedUpdate,
        DisableMouseCapture,
        DisableFocusChange,
        LeaveAlternateScreen,
        cursor::Show
    );
    // XTPOPTITLE: restore the title pushed on entry (ignored where unsupported).
    let _ = write!(out, "\x1b[23;0t");
    let _ = out.flush();
    let _ = disable_raw_mode();
}

/// Restores the terminal when dropped, so early returns and unwinding are covered.
struct TermGuard;

impl Drop for TermGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        prev(info);
    }));
}

#[cfg(unix)]
fn install_signal_handlers() {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use std::sync::Arc;
    let flag = Arc::new(AtomicBool::new(false));
    for sig in [SIGTERM, SIGHUP, SIGINT] {
        let _ = signal_hook::flag::register(sig, Arc::clone(&flag));
    }
    std::thread::spawn(move || {
        loop {
            if flag.load(Ordering::Relaxed) {
                STOP.store(true, Ordering::Relaxed);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

#[cfg(windows)]
fn install_signal_handlers() {
    use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;

    unsafe extern "system" fn handler(_ctrl: u32) -> windows_sys::core::BOOL {
        STOP.store(true, Ordering::Relaxed);
        // Console close gives a few seconds before the process is ended: wait
        // for the loop to save and restore the terminal.
        let start = Instant::now();
        while !DONE.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(20));
        }
        1
    }
    // SAFETY: registering a plain function with the documented signature.
    unsafe {
        SetConsoleCtrlHandler(Some(handler), 1);
    }
}

#[cfg(not(any(unix, windows)))]
fn install_signal_handlers() {}

/// Opens the kitchen. Returns the process exit code.
pub fn run(store: Store, actor: Actor, starter: Option<String>) -> i32 {
    let detect = Detect::probe();
    let mut caps = caps_from(&detect);
    if let Ok(cfg) = store.config() {
        caps = caps_with_config(caps, &cfg);
    }
    let size = ratatui::crossterm::terminal::size().unwrap_or((80, 24));

    let Some((guard, mut terminal)) = enter() else {
        return crate::output::exit::UNEXPECTED;
    };

    let mut app = App::new(
        store,
        actor,
        starter.as_deref(),
        Box::new(SystemClock),
        caps,
        size,
    );
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        event_loop(&mut terminal, &mut app)
    }));
    // Save first, then hand the terminal back, on every way out of the loop.
    app.persist();
    drop(guard);
    DONE.store(true, Ordering::Relaxed);
    let res = match res {
        Ok(r) => r,
        Err(panic) => std::panic::resume_unwind(panic),
    };
    match res {
        Ok(()) => {
            println!("{}", crate::copy::SAVED_ON_EXIT);
            crate::output::exit::OK
        }
        Err(e) => {
            eprintln!("starter: {e}");
            crate::output::exit::UNEXPECTED
        }
    }
}

type Term = Terminal<CrosstermBackend<io::Stdout>>;

/// Takes over the terminal: raw mode, the alternate screen, mouse and focus
/// events, with every way out covered by the guard and the hooks.
fn enter() -> Option<(TermGuard, Term)> {
    install_panic_hook();
    install_signal_handlers();
    enable_raw_mode().ok()?;
    let guard = TermGuard;
    let mut out = io::stdout();
    // XTPUSHTITLE, so the original title comes back on exit.
    let _ = write!(out, "\x1b[22;0t");
    execute!(
        out,
        EnterAlternateScreen,
        cursor::Hide,
        EnableMouseCapture,
        EnableFocusChange
    )
    .ok()?;
    let terminal = Terminal::new(CrosstermBackend::new(io::stdout())).ok()?;
    Some((guard, terminal))
}

/// `starter timelapse`: plays a sandbox story in the terminal. Touches no saves.
pub fn run_timelapse(args: &crate::cli::TimelapseArgs) -> i32 {
    let detect = Detect::probe();
    let caps = caps_from(&detect);
    let size = ratatui::crossterm::terminal::size().unwrap_or((80, 24));
    let Some((guard, mut terminal)) = enter() else {
        return crate::output::exit::UNEXPECTED;
    };
    let rx = spawn_input();
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        timelapse_loop(&mut terminal, &rx, args, size, caps)
    }));
    drop(guard);
    DONE.store(true, Ordering::Relaxed);
    match res {
        Ok(Ok(())) => crate::output::exit::OK,
        Ok(Err(e)) => {
            eprintln!("starter: {e}");
            crate::output::exit::UNEXPECTED
        }
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// Plays a time-lapse until it ends (or loops, with `--kiosk`), or until
/// q, esc or ctrl+c. Space pauses.
fn timelapse_loop<W: Write>(
    terminal: &mut Terminal<CrosstermBackend<W>>,
    rx: &mpsc::Receiver<Msg>,
    args: &crate::cli::TimelapseArgs,
    mut size: (u16, u16),
    caps: Caps,
) -> io::Result<()> {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};
    let new = |size| crate::timelapse::Player::new(args, size, caps).map_err(io::Error::other);
    let mut player = new(size)?;
    let mut last = Instant::now();
    let mut paused = false;
    terminal.clear()?;
    loop {
        if STOP.load(Ordering::Relaxed) {
            return Ok(());
        }
        let now = Instant::now();
        let dt = (now - last).as_secs_f64().min(0.25);
        last = now;
        if !paused {
            player.step(dt);
        }
        if player.done() {
            if args.kiosk {
                player = new(size)?;
            } else {
                return Ok(());
            }
        }
        queue!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
        terminal.draw(|f| view::draw(&mut player.app, f))?;
        execute!(terminal.backend_mut(), EndSynchronizedUpdate)?;
        let deadline = now + Duration::from_millis(33);
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(Msg::Key(k)) => match k.code {
                    KeyCode::Char('q') | KeyCode::Esc => return Ok(()),
                    KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                        return Ok(());
                    }
                    KeyCode::Char(' ') => paused = !paused,
                    _ => {}
                },
                Ok(Msg::Resize(w, h)) => {
                    size = (w, h);
                    player.app.update(Msg::Resize(w, h));
                    terminal.autoresize()?;
                    terminal.clear()?;
                }
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }
}

fn spawn_input() -> mpsc::Receiver<Msg> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        loop {
            let msg = match event::read() {
                // Press only: on Windows every key also reports a release.
                Ok(Event::Key(k)) if k.kind == KeyEventKind::Press => Msg::Key(k),
                Ok(Event::Key(_)) => continue,
                Ok(Event::Mouse(m)) => Msg::Mouse(m),
                Ok(Event::Resize(w, h)) => Msg::Resize(w, h),
                Ok(Event::FocusGained) => Msg::Focus(true),
                Ok(Event::FocusLost) => Msg::Focus(false),
                Ok(_) => continue,
                Err(_) => return,
            };
            if tx.send(msg).is_err() {
                return;
            }
        }
    });
    rx
}

fn event_loop<W: Write>(
    terminal: &mut Terminal<CrosstermBackend<W>>,
    app: &mut App,
) -> io::Result<()> {
    let rx = spawn_input();
    let mut last = Instant::now();
    loop {
        if STOP.load(Ordering::Relaxed) {
            return Ok(());
        }
        let now = Instant::now();
        let dt = now - last;
        last = now;
        for cmd in app.update(Msg::Tick(dt)) {
            if handle(terminal, &rx, app, cmd)? {
                return Ok(());
            }
        }

        queue!(terminal.backend_mut(), BeginSynchronizedUpdate)?;
        terminal.draw(|f| view::draw(app, f))?;
        execute!(terminal.backend_mut(), EndSynchronizedUpdate)?;

        let deadline = now + app.frame_interval();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match rx.recv_timeout(left.min(Duration::from_millis(100))) {
                Ok(msg) => {
                    let redraw = matches!(msg, Msg::Key(_) | Msg::Resize(..));
                    for cmd in app.update(msg) {
                        if handle(terminal, &rx, app, cmd)? {
                            return Ok(());
                        }
                    }
                    if redraw {
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if STOP.load(Ordering::Relaxed) {
                        return Ok(());
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }
}

/// Carries out a command, playing the time-lapse from the kitchen in this
/// terminal; `true` means leave the loop.
fn handle<W: Write>(
    terminal: &mut Terminal<CrosstermBackend<W>>,
    rx: &mpsc::Receiver<Msg>,
    app: &mut App,
    cmd: Cmd,
) -> io::Result<bool> {
    if cmd != Cmd::Timelapse {
        return apply(terminal, cmd);
    }
    let args = crate::cli::TimelapseArgs {
        script: crate::cli::ScriptArg::Demo,
        seed: 7,
        ..Default::default()
    };
    timelapse_loop(terminal, rx, &args, app.size, app.caps)?;
    terminal.clear()?;
    app.say(crate::copy::TIMELAPSE_DONE);
    Ok(STOP.load(Ordering::Relaxed))
}

/// Carries out a command; `true` means leave the loop.
fn apply<W: Write>(terminal: &mut Terminal<CrosstermBackend<W>>, cmd: Cmd) -> io::Result<bool> {
    match cmd {
        Cmd::Quit => return Ok(true),
        Cmd::Title(t) => {
            let _ = execute!(terminal.backend_mut(), SetTitle(t));
        }
        Cmd::Clear => {
            terminal.autoresize()?;
            terminal.clear()?;
        }
        // Played by `event_loop`, which owns the app.
        Cmd::Timelapse => {}
    }
    Ok(false)
}
