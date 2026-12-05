//! Command-line shape (05-cli-and-data §2). Behaviour lives in `commands`.
//!
//! Adding a command later (`bake`, `card`, `breadbox`, `timelapse`,
//! `agent setup`): add a variant here, a `Command::name` arm, and a function
//! in `commands` that returns a `Reply`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "starter",
    version,
    about = "A sourdough starter that lives in your terminal and runs on real days",
    long_about = "A sourdough starter that lives in your terminal and runs on real days.\n\n\
        Run with no command to open the kitchen (on a terminal) or print its status (anywhere else).",
    max_term_width = 100
)]
pub struct Cli {
    #[command(flatten)]
    pub global: Global,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Clone, Args, Default)]
pub struct Global {
    /// Which starter (default: your active one)
    #[arg(long, global = true, value_name = "NAME")]
    pub starter: Option<String>,
    /// Who is acting: human (default) or agent:<name>; also read from STARTER_ACTOR
    #[arg(long = "as", global = true, value_name = "ACTOR")]
    pub actor: Option<String>,
    /// One JSON document on stdout
    #[arg(long, global = true, conflicts_with = "text")]
    pub json: bool,
    /// Plain prose: no colour, no art (screen readers, agents)
    #[arg(long, global = true)]
    pub text: bool,
    /// Print nothing on success
    #[arg(long, short, global = true)]
    pub quiet: bool,
    /// Data directory (default: STARTER_HOME, then the platform's data directory)
    #[arg(long, global = true, value_name = "DIR")]
    pub home: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum FlourArg {
    #[value(alias = "wholemeal")]
    Wholewheat,
    White,
    Rye,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Mix a new starter (day 0)
    New {
        /// Its name (a pun is traditional)
        #[arg(long)]
        name: Option<String>,
        /// The flour it starts on
        #[arg(long, value_enum, default_value = "wholewheat")]
        flour: FlourArg,
    },
    /// Phase, rise, smell, next peak, next danger, readiness
    Status {
        /// Include hidden simulation state in --json (for development)
        #[arg(long, hide = true)]
        debug: bool,
    },
    /// Feed in real grams (defaults to the last recipe)
    Feed(FeedArgs),
    /// Stir it down
    Stir,
    /// Discard down to a weight (default: the last recipe's keep)
    Discard {
        /// Grams to keep, like 50g
        #[arg(long, value_parser = grams)]
        keep: Option<f64>,
        /// Confirm discarding everything
        #[arg(long)]
        yes: bool,
    },
    /// Pour off the hooch
    Pour,
    /// Move it to the fridge
    Fridge,
    /// Bring it back to the counter
    Counter,
    /// Start drying a flake backup (ready 24 h later)
    Dry,
    /// Start a new starter from dried flakes
    Revive {
        /// The flake jar id (see `starter list`)
        #[arg(long = "from-flakes", value_name = "ID")]
        from_flakes: String,
    },
    /// Tell the model what your real jar did, so the twin stays aligned
    Sync(SyncArgs),
    /// Set or show the real kitchen temperature
    Kitchen {
        /// Kitchen temperature, degrees C
        #[arg(long, allow_negative_numbers = true)]
        temp: Option<f64>,
        /// Day temperature, degrees C (with --night)
        #[arg(long, requires = "night", conflicts_with = "temp")]
        day: Option<f64>,
        /// Night temperature, degrees C (with --day)
        #[arg(long, requires = "day")]
        night: Option<f64>,
    },
    /// Rename the starter
    Name {
        /// The new name
        name: String,
    },
    /// All starters, flake jars and the memorial
    List,
    /// Make another starter your active one
    Switch {
        /// Its name
        name: String,
    },
    /// Print a gift code for a daughter of this starter
    Gift {
        /// A keeper name to include in the code
        #[arg(long, value_name = "NAME")]
        from: Option<String>,
    },
    /// Adopt a daughter starter from a gift code
    Adopt {
        /// The SD1- gift code
        code: String,
        /// Name it yourself (default: the parent's name with a generation number)
        #[arg(long)]
        name: Option<String>,
    },
    /// Read the journal, or add to it
    Journal {
        #[command(subcommand)]
        action: Option<JournalCmd>,
        /// How many recent entries to show
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Dead starters, remembered
    Memorial {
        /// Lay a dead starter to rest
        #[arg(long)]
        bury: bool,
        /// A few words for the plaque (with --bury)
        #[arg(long, requires = "bury")]
        epitaph: Option<String>,
        /// Confirm --bury
        #[arg(long)]
        yes: bool,
    },
    /// One-line status for shell prompts: read-only and fast
    #[command(after_long_help = crate::copy::PROMPT_HELP)]
    Prompt(PromptArgs),
    /// Agent caretaker support
    Agent {
        #[command(subcommand)]
        cmd: AgentCmd,
    },
    /// Print JSON Schemas for all --json outputs
    Schema,
    /// Print shell completions
    Completions {
        /// bash, zsh, fish, powershell or elvish
        shell: clap_complete::Shell,
    },
    /// Report terminal capabilities and print a colour / glyph test card
    Doctor,
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Command::New { .. } => "new",
            Command::Status { .. } => "status",
            Command::Feed(_) => "feed",
            Command::Stir => "stir",
            Command::Discard { .. } => "discard",
            Command::Pour => "pour",
            Command::Fridge => "fridge",
            Command::Counter => "counter",
            Command::Dry => "dry",
            Command::Revive { .. } => "revive",
            Command::Sync(_) => "sync",
            Command::Kitchen { .. } => "kitchen",
            Command::Name { .. } => "name",
            Command::List => "list",
            Command::Switch { .. } => "switch",
            Command::Gift { .. } => "gift",
            Command::Adopt { .. } => "adopt",
            Command::Journal {
                action: Some(JournalCmd::Add { .. }),
                ..
            } => "journal add",
            Command::Journal { .. } => "journal",
            Command::Memorial { .. } => "memorial",
            Command::Prompt(_) => "prompt",
            Command::Agent { cmd } => match cmd {
                AgentCmd::Hint => "agent hint",
                AgentCmd::Guide => "agent guide",
                AgentCmd::On => "agent on",
                AgentCmd::Off => "agent off",
            },
            Command::Schema => "schema",
            Command::Completions { .. } => "completions",
            Command::Doctor => "doctor",
        }
    }
}

#[derive(Debug, Clone, Args, Default)]
pub struct FeedArgs {
    /// Starter to keep, like 50g (the rest is discarded)
    #[arg(long, value_parser = grams)]
    pub keep: Option<f64>,
    /// Fresh flour, like 50g
    #[arg(long, value_parser = grams)]
    pub flour: Option<f64>,
    /// Fresh water, like 50g
    #[arg(long, value_parser = grams)]
    pub water: Option<f64>,
    /// keep:flour:water shorthand, like 1:5:5 (applied to the keep)
    #[arg(long, value_name = "K:F:W")]
    pub ratio: Option<String>,
    /// Flour type or blend: white, wholewheat, rye, rye:30, white:70,rye:30
    #[arg(long)]
    pub blend: Option<String>,
}

#[derive(Debug, Clone, Args, Default)]
pub struct SyncArgs {
    /// How high your real jar rose, like 2x
    #[arg(long, value_parser = rise, requires = "hours")]
    pub rise: Option<f64>,
    /// Hours after the last feed that you saw that rise
    #[arg(long, requires = "rise")]
    pub hours: Option<f64>,
    /// No visible rise this cycle
    #[arg(long, conflicts_with_all = ["rise", "hooch"])]
    pub no_rise: bool,
    /// There is hooch on your real jar
    #[arg(long, conflicts_with = "rise")]
    pub hooch: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Default)]
pub enum PromptFormat {
    #[default]
    Plain,
    Starship,
    Posh,
    Tmux,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Default)]
pub enum Glyphs {
    #[default]
    Ascii,
    Unicode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum QuietUntil {
    Hungry,
    Hooch,
    NeedsYou,
}

#[derive(Debug, Clone, Args, Default)]
pub struct PromptArgs {
    #[arg(long, value_enum, default_value = "plain")]
    pub format: PromptFormat,
    #[arg(long, value_enum, default_value = "ascii")]
    pub glyphs: Glyphs,
    /// Print nothing until care reaches this level
    #[arg(long, value_enum)]
    pub quiet_until: Option<QuietUntil>,
}

#[derive(Debug, Subcommand)]
pub enum JournalCmd {
    /// Add an entry (at most 280 characters; 3 a day per keeper)
    Add {
        /// What to note
        #[arg(id = "entry", value_name = "TEXT")]
        text: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum AgentCmd {
    /// One factual line if care is due, otherwise nothing (for a session-start hook)
    Hint,
    /// Print the keeper's guide for agents
    Guide,
    /// Allow agents to look after starters
    On,
    /// Stop all agent actions
    Off,
}

fn grams(s: &str) -> Result<f64, String> {
    crate::recipe::parse_grams(s)
}

fn rise(s: &str) -> Result<f64, String> {
    let t = s.trim().trim_end_matches(['x', 'X']);
    t.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 1.0)
        .ok_or_else(|| crate::copy::bad_rise(s))
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    #[test]
    fn cli_is_well_formed() {
        super::Cli::command().debug_assert();
    }
}
