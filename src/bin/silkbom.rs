//! Thin CLI port over the in-memory Silkbom pipeline.
//!
//! Every conversion runs in memory (`silkbom::pipeline`); this port only:
//!   - parses arguments (clap derive, in `args`),
//!   - supplies input bytes / JSON text,
//!   - writes the resulting HTML or JSON to the requested path,
//!   - maps structured events to stderr text or JSONL and library errors to
//!     exit codes / the optional `--log-file` JSONL (in `logging`).
//!
//! Subcommands:
//!   silkbom parse   <in.board> <out.ir.json>
//!   silkbom project <in.ir.json> <out.ibom.json>
//!   silkbom render  <in.ibom.json> <out.html> [--template-dir <dir>]
//!   silkbom preview <in.board> <out.html> [--template-dir <dir>]
//!   silkbom convert <in.board|in.ibom.json> [--stages parse,project,render] ...
//!   silkbom samples [--role <role>|--name <name>|...] [--field <field>] ...
//!   silkbom <in.board>...  drag-and-drop: same-stem .html beside each board
//!
//! Global flags (usable after a subcommand):
//!   --log-file <path>  JSONL sink for diagnostic log records and error details
//!   --progress text|json  json keeps stderr as a pure Event JSONL stream
//!   --jobs N           batch conversion workers, 1..=2 (default 1)
//!
//! Exit codes: 0 success, 1 runtime error, 2 usage error.

use std::env;

use clap::Parser;
use silkbom::html::config::HtmlConfig;

#[path = "silkbom/args.rs"]
mod args;
#[path = "silkbom/batch.rs"]
mod batch;
#[path = "silkbom/commands.rs"]
mod commands;
#[path = "silkbom/logging.rs"]
mod logging;

use args::{Cli, Commands, DropCli, Invocation, ProgressMode};
use logging::{error_json_line, install_logger, usage_exit, validate_global, CliError, LogSink};

fn dispatch(invocation: Invocation, logs: Option<&LogSink>) -> Result<(), CliError> {
    match invocation {
        Invocation::Commands(cli) => {
            if cli.print_default_config {
                if cli.command.is_some() {
                    return Err(CliError::Usage(
                        "--print-default-config cannot be combined with a subcommand".to_owned(),
                    ));
                }
                println!("{}", HtmlConfig::default_json_pretty());
                return Ok(());
            }
            let progress = cli.global.progress;
            match cli.command {
                Some(Commands::Parse(args)) => commands::cmd_parse(args, progress),
                Some(Commands::Project(args)) => commands::cmd_project(args, &cli.global, progress),
                Some(Commands::Render(args)) => commands::cmd_render(args, progress),
                Some(Commands::Preview(args)) => commands::cmd_preview(args, &cli.global, progress),
                Some(Commands::Info(args)) => commands::cmd_info(args),
                Some(Commands::Convert(args)) => commands::cmd_convert(args, &cli.global),
                Some(Commands::Samples(args)) => commands::cmd_samples(args),
                None => Err(CliError::Usage(String::new())),
            }
        }
        Invocation::Drop { global, boards } => batch::cmd_drop(&global, logs, boards),
    }
}

fn main() {
    let raw: Vec<String> = env::args().skip(1).collect();
    let dropped = batch::detect_drop(&raw);
    let invocation = if dropped {
        let mut argv = vec!["silkbom".to_owned()];
        argv.extend(raw);
        match DropCli::try_parse_from(argv) {
            Ok(parsed) => Invocation::Drop {
                global: parsed.global,
                boards: parsed.boards,
            },
            Err(err) => err.exit(),
        }
    } else {
        Invocation::Commands(Cli::parse())
    };

    // A pure config dump has no progress/log protocol to validate.
    if !invocation.prints_default_config() {
        if let Err(err) = validate_global(invocation.global()) {
            usage_exit(err.message());
        }
    }
    let progress = invocation.global().progress;
    let logs = install_logger(invocation.global());
    let result = dispatch(invocation, logs.as_deref());

    if let Err(err) = result {
        let message = err.message().to_owned();
        if let Some(logs) = logs.as_deref() {
            logs.write_line(&error_json_line(&message));
        }
        match err {
            CliError::Usage(msg) => {
                // Keep the JSON stderr stream pure; argument errors that
                // happen before the logger exists go through `usage_exit`.
                if progress == ProgressMode::Text {
                    if !msg.is_empty() {
                        eprintln!("error: {msg}");
                    }
                    eprint!("{}", args::USAGE_HINT);
                }
                if dropped {
                    batch::pause_on_drag_and_drop();
                }
                std::process::exit(2);
            }
            CliError::Runtime(msg) => {
                if progress == ProgressMode::Text {
                    eprintln!("error: {msg}");
                }
                if dropped {
                    batch::pause_on_drag_and_drop();
                }
                std::process::exit(1);
            }
        }
    } else if dropped {
        batch::pause_on_drag_and_drop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging::log_json_line;
    use clap::Parser;
    use log::kv::Value;
    use log::{Level, Record};
    use serde_json::Value as JsonValue;
    use std::path::PathBuf;

    #[test]
    fn jsonl_lines_have_the_documented_shape() {
        let kvs = [
            ("stage", Value::from("build_graphics")),
            ("elapsed_ms", Value::from(12.5f64)),
        ];
        let record = Record::builder()
            .level(Level::Debug)
            .target("silkbom::field_reader")
            .args(format_args!("stage timing"))
            .key_values(&kvs)
            .build();
        let line = log_json_line(
            record.level(),
            record.target(),
            &record.args().to_string(),
            record.key_values(),
        );
        let parsed: JsonValue = serde_json::from_str(&line).expect("log line is JSON");
        assert_eq!(parsed["stream"], "log");
        assert_eq!(parsed["level"], "DEBUG");
        assert_eq!(parsed["target"], "silkbom::field_reader");
        assert_eq!(parsed["message"], "stage timing");
        assert_eq!(parsed["stage"], "build_graphics");
        assert_eq!(parsed["elapsed_ms"], 12.5);

        let error = error_json_line("boom \"quoted\"");
        let parsed: JsonValue = serde_json::from_str(&error).expect("error line is JSON");
        assert_eq!(parsed["stream"], "error");
        assert_eq!(parsed["message"], "boom \"quoted\"");
    }

    #[test]
    fn progress_mode_validation() {
        let cli = Cli::try_parse_from([
            "silkbom",
            "parse",
            "in.brd",
            "out.json",
            "--progress",
            "json",
        ])
        .expect("json progress parses");
        assert_eq!(cli.global.progress, ProgressMode::Json);
        assert!(Cli::try_parse_from(["silkbom", "--progress", "pretty", "samples"]).is_err());
        assert!(Cli::try_parse_from(["silkbom", "--progress", "json"]).is_ok());
    }

    #[test]
    fn print_default_config_is_a_standalone_flag() {
        let cli = Cli::try_parse_from(["silkbom", "--print-default-config"])
            .expect("standalone config dump parses");
        assert!(cli.print_default_config);
        assert!(cli.command.is_none());
        let with_command = Cli::try_parse_from([
            "silkbom",
            "--print-default-config",
            "preview",
            "in.brd",
            "out.html",
        ])
        .expect("combination parses; dispatch rejects it as a usage error");
        assert!(with_command.command.is_some());
    }

    #[test]
    fn jobs_range_validation() {
        for jobs in ["0", "3", "10"] {
            assert!(
                Cli::try_parse_from(["silkbom", "--jobs", jobs, "parse", "in.brd", "out.json"])
                    .is_err(),
                "jobs={jobs} must be rejected"
            );
        }
        for jobs in ["1", "2"] {
            let cli =
                Cli::try_parse_from(["silkbom", "parse", "in.brd", "out.json", "--jobs", jobs])
                    .unwrap_or_else(|e| panic!("jobs={jobs} accepted: {e}"));
            assert_eq!(cli.global.jobs, jobs.parse::<u32>().unwrap());
        }
    }

    #[test]
    fn global_flags_may_follow_subcommands() {
        let cli = Cli::try_parse_from([
            "silkbom",
            "preview",
            "in.brd",
            "out.html",
            "--template-dir",
            "tpl",
            "--log-file",
            "run.jsonl",
            "--jobs",
            "2",
        ])
        .expect("global flags after subcommand");
        assert_eq!(cli.global.jobs, 2);
        assert_eq!(cli.global.log_file, Some(PathBuf::from("run.jsonl")));
        assert!(matches!(cli.command, Some(Commands::Preview(_))));
    }
}
