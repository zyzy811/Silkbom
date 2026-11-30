//! Argument definitions: clap derive types and the two parser shapes.
//!
//! `Cli` is the script-facing subcommand parser; `DropCli` is the Explorer
//! drag-and-drop parser (bare `.brd` paths). `Invocation` unifies them so the
//! port has one dispatch path. No behaviour here: parsing only.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

use silkbom::format::OutputUnit;

pub(crate) const LONG_ABOUT: &str = "\
silkbom - external board -> BoardIR -> IBOM -> interactive HTML (in-memory pipeline)

parse/preview are EDA entry points: the input format is detected from the file
extension (.brd = Cadence Allegro). project/render are format-neutral and operate
only on the neutral BoardIR / IBOM JSON layers.

IR 1.0.0 uses fixed integer nanometres. --unit auto|mm|mil selects the unit
                    used when projecting BoardIR into IBOM: auto follows the
                    BRD header's declared unit (default), mm/mil force one.
--template-dir <dir>  HTML template directory override (render/preview/convert).
                    Without it, the compiled-in template is used.
--html-config <json>  HtmlConfig JSON override (preview/render/convert).
                    Fields align with the bundled fork template; unknown fields
                    are rejected and omitted fields keep defaults. `theme` and
                    `language` are tri-state: system|light|dark and system|zh-CN|en
                    (`system` follows the system/browser). Prefix with @ to read
                    JSON from a UTF-8 file; invalid JSON exits with code 2.
--print-default-config
                    Print the full default HtmlConfig JSON to stdout and exit.
                    Use as the starting point for --html-config @<file>.
--log-file <path>   JSONL sink: log records + fatal error details. Required with
                    --progress json; never installed by the library itself.
--progress text|json  text keeps the familiar stderr form; json emits only
                    Event::to_json_line() on stderr.
--jobs N            Batch (drag-and-drop) conversion workers, 1..=2, default 1.

Allegro 17.2, 17.4 and 17.5 are supported. Other formats/versions are interfaces only.
Exit codes: 0 success, 1 runtime error, 2 usage error.";

pub(crate) const USAGE_HINT: &str = "\
usage: silkbom parse|project|render|preview <in> <out> [options]
       silkbom convert <in> [options]
       silkbom info <in.brd>      (probe version/unit without a full scan)
       silkbom samples [options]
       silkbom <in.board>...   (drag-and-drop, same-name .html)
       silkbom --help | --version
";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub(crate) enum ProgressMode {
    #[default]
    Text,
    Json,
}

#[derive(Debug, Clone, Args)]
pub(crate) struct GlobalArgs {
    /// IBOM output unit: auto follows the BRD's declared unit, mm/mil force one.
    #[arg(long, global = true, value_parser = parse_output_unit, default_value = "auto", value_name = "auto|mm|mil")]
    pub(crate) unit: OutputUnit,
    /// JSONL sink for technical log records and error details.
    #[arg(long, global = true, value_name = "PATH")]
    pub(crate) log_file: Option<PathBuf>,
    /// Progress stream format on stderr.
    #[arg(long, global = true, value_enum, default_value_t = ProgressMode::Text, value_name = "MODE")]
    pub(crate) progress: ProgressMode,
    /// Batch conversion workers (1 or 2).
    #[arg(long, global = true, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=2), value_name = "N")]
    pub(crate) jobs: u32,
}

fn parse_output_unit(s: &str) -> std::result::Result<OutputUnit, String> {
    OutputUnit::parse(s)
}

#[derive(Debug, Args)]
pub(crate) struct ParseArgs {
    pub(crate) input: PathBuf,
    pub(crate) output: PathBuf,
}

#[derive(Debug, Args)]
pub(crate) struct ProjectArgs {
    pub(crate) input: PathBuf,
    pub(crate) output: PathBuf,
}

#[derive(Debug, Args)]
pub(crate) struct RenderArgs {
    pub(crate) input: PathBuf,
    pub(crate) output: PathBuf,
    #[arg(long, value_name = "DIR")]
    pub(crate) template_dir: Option<PathBuf>,
    #[arg(long, value_name = "JSON")]
    pub(crate) html_config: Option<String>,
}

#[derive(Debug, Args)]
pub(crate) struct PreviewArgs {
    pub(crate) input: PathBuf,
    pub(crate) output: PathBuf,
    #[arg(long, value_name = "DIR")]
    pub(crate) template_dir: Option<PathBuf>,
    #[arg(long, value_name = "JSON")]
    pub(crate) html_config: Option<String>,
}

#[derive(Debug, Args)]
pub(crate) struct ConvertArgs {
    pub(crate) input: PathBuf,
    #[arg(long, value_name = "LIST")]
    pub(crate) stages: Option<String>,
    #[arg(long, value_name = "PATH")]
    pub(crate) out: Option<PathBuf>,
    #[arg(long)]
    pub(crate) stdout: bool,
    #[arg(long, value_name = "DIR")]
    pub(crate) template_dir: Option<PathBuf>,
    #[arg(long, value_name = "JSON")]
    pub(crate) html_config: Option<String>,
}

#[derive(Debug, Args)]
pub(crate) struct InfoArgs {
    pub(crate) input: PathBuf,
}

#[derive(Debug, Args)]
pub(crate) struct SamplesArgs {
    #[arg(long, value_name = "PATH")]
    pub(crate) manifest: Option<PathBuf>,
    #[arg(long, value_name = "DIR")]
    pub(crate) root: Option<PathBuf>,
    #[arg(long)]
    pub(crate) role: Option<String>,
    #[arg(long)]
    pub(crate) name: Option<String>,
    #[arg(long)]
    pub(crate) selector: Option<String>,
    #[arg(long)]
    pub(crate) group: Option<String>,
    #[arg(long)]
    pub(crate) supported: bool,
    #[arg(long, value_name = "FIELD")]
    pub(crate) field: Option<String>,
    #[arg(long)]
    pub(crate) absolute: bool,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Commands {
    /// external board -> faithful BoardIR 1.0.0 JSON
    Parse(ParseArgs),
    /// BoardIR 1.0.0 JSON -> IBOM JSON
    Project(ProjectArgs),
    /// IBOM JSON -> interactive HTML
    Render(RenderArgs),
    /// external board -> interactive HTML (memory-direct)
    Preview(PreviewArgs),
    /// stage-selectable in-memory conversion
    Convert(ConvertArgs),
    /// probe a .brd header for version/declared unit (no object scan)
    Info(InfoArgs),
    /// query tests/samples_manifest.json
    Samples(SamplesArgs),
}

#[derive(Debug, Parser)]
#[command(
    name = "silkbom",
    version,
    about = "external board -> BoardIR -> IBOM -> interactive HTML",
    long_about = LONG_ABOUT,
    arg_required_else_help = true
)]
pub(crate) struct Cli {
    #[command(flatten)]
    pub(crate) global: GlobalArgs,
    /// Print the default HtmlConfig JSON and exit without a conversion.
    #[arg(long)]
    pub(crate) print_default_config: bool,
    #[command(subcommand)]
    pub(crate) command: Option<Commands>,
}

/// Explorer drag-and-drop has no subcommand: every bare token is an existing
/// `.brd` path. It gets its own parser so known subcommands never compete with
/// the variadic positional list.
#[derive(Debug, Parser)]
#[command(name = "silkbom", version, about = "drag-and-drop BRD conversion", long_about = LONG_ABOUT)]
pub(crate) struct DropCli {
    #[command(flatten)]
    pub(crate) global: GlobalArgs,
    pub(crate) boards: Vec<PathBuf>,
}

pub(crate) enum Invocation {
    Commands(Cli),
    Drop {
        global: GlobalArgs,
        boards: Vec<PathBuf>,
    },
}

impl Invocation {
    pub(crate) fn global(&self) -> &GlobalArgs {
        match self {
            Self::Commands(cli) => &cli.global,
            Self::Drop { global, .. } => global,
        }
    }

    pub(crate) fn prints_default_config(&self) -> bool {
        matches!(self, Self::Commands(cli) if cli.print_default_config)
    }
}
