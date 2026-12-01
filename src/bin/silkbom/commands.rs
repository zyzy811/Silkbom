//! Command implementations: parse / project / render / preview / convert / samples.
//!
//! Every command builds its input in memory, calls the shared `Pipeline`, and
//! writes the resulting JSON/HTML to the requested path. All user-visible
//! strings and output formats live here unchanged.

use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use silkbom::error::Error as LibError;
use silkbom::format::{LengthUnit, OutputUnit};
use silkbom::hash::{hex_prefix, sha256_bytes};
use silkbom::html::config::HtmlConfig;
use silkbom::html::template::Template;
use silkbom::ibom::IbomDoc;
use silkbom::ir::BoardIr;
use silkbom::pipeline::{BoardSource, Event, LoadedBoard, Pipeline};

use super::args::{
    ConvertArgs, GlobalArgs, InfoArgs, ParseArgs, PreviewArgs, ProjectArgs, RenderArgs, SamplesArgs,
};
use super::logging::{emit_event, with_pipeline, CliError};

pub(crate) fn write_pretty<T: Serialize>(
    path: &Path,
    value: &T,
    newline: bool,
) -> Result<(), CliError> {
    let file = fs::File::create(path)
        .map_err(|e| CliError::Runtime(format!("create {}: {}", path.display(), e)))?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer_pretty(&mut writer, value)
        .map_err(|e| CliError::Runtime(format!("serialize {}: {}", path.display(), e)))?;
    if newline {
        writeln!(writer)
            .map_err(|e| CliError::Runtime(format!("write {}: {}", path.display(), e)))?;
    }
    writer
        .flush()
        .map_err(|e| CliError::Runtime(format!("flush {}: {}", path.display(), e)))?;
    Ok(())
}

/// Parse `--html-config`; missing means `HtmlConfig::default()`. A leading `@`
/// reads the JSON from a UTF-8 file. Malformed or unknown-field JSON is a usage
/// error (exit 2), never a runtime error.
fn parse_html_config(raw: Option<String>) -> Result<HtmlConfig, CliError> {
    let text = match raw {
        None => return Ok(HtmlConfig::default()),
        Some(text) => text,
    };
    let (json, origin) = match text.strip_prefix('@') {
        None => (text, "--html-config".to_owned()),
        Some(path) if !path.is_empty() => {
            let json = fs::read_to_string(path)
                .map_err(|e| CliError::Usage(format!("--html-config cannot read '{path}': {e}")))?;
            (json, format!("--html-config file '{path}'"))
        }
        Some(_) => {
            return Err(CliError::Usage(
                "--html-config '@' must be followed by a file path".to_owned(),
            ));
        }
    };
    serde_json::from_str(&json)
        .map_err(|e| CliError::Usage(format!("{origin} is not a valid HtmlConfig JSON: {e}")))
}

pub(crate) fn cmd_parse(
    args: ParseArgs,
    progress: super::args::ProgressMode,
) -> Result<(), CliError> {
    let unit = LengthUnit::Nm;
    let source = BoardSource::from_path(&args.input, unit)?;
    let ir = with_pipeline(progress, |p| p.parse(source))?;
    write_pretty(&args.output, &ir, false)?;
    println!(
        "silkbom parse: format=allegro-brd nets={} components={} footprints={} -> {}",
        ir.nets.len(),
        ir.components.len(),
        ir.footprints.len(),
        args.output.display()
    );
    Ok(())
}

/// Probe a BRD header without scanning objects: version, declared unit,
/// divisor and the auto project unit. A CLI-facing use of the shared
/// `silkbom::probe` seam that GUI callers can also use directly.
pub(crate) fn cmd_info(args: InfoArgs) -> Result<(), CliError> {
    let meta = silkbom::probe::probe(&args.input)?;
    println!("silkbom info: {}", args.input.display());
    println!("  type: {}", silkbom::probe::BoardFormat::Allegro.as_str());
    println!("  version: {}", meta.version.label());
    println!("  board_units: {}", meta.units.as_str());
    println!("  unit_divisor: {}", meta.unit_divisor);
    println!("  auto_project_unit: {}", meta.auto_unit().label());
    Ok(())
}

pub(crate) fn cmd_project(
    args: ProjectArgs,
    global: &GlobalArgs,
    progress: super::args::ProgressMode,
) -> Result<(), CliError> {
    let text = fs::read_to_string(&args.input)
        .map_err(|e| CliError::Runtime(format!("read {}: {}", args.input.display(), e)))?;
    let core = silkbom::schema_version::board_ir_from_str(&text)?;
    let projected = with_pipeline(progress, |p| p.project(&core, global.unit))?;
    write_pretty(&args.output, &projected.ibom, true)?;
    println!(
        "silkbom project: {} components -> {}",
        projected.ibom.components.len(),
        args.output.display()
    );
    Ok(())
}

pub(crate) fn with_source_sha(mut config: HtmlConfig, digest: &[u8; 32]) -> HtmlConfig {
    config.source_sha16 = hex_prefix(digest, 16);
    config
}

pub(crate) fn cmd_render(
    args: RenderArgs,
    progress: super::args::ProgressMode,
) -> Result<(), CliError> {
    let bytes = fs::read(&args.input)
        .map_err(|e| CliError::Runtime(format!("read {}: {}", args.input.display(), e)))?;
    let digest = sha256_bytes(&bytes);
    let config = with_source_sha(parse_html_config(args.html_config)?, &digest);
    let text = String::from_utf8(bytes)
        .map_err(|e| CliError::Runtime(format!("read {}: {}", args.input.display(), e)))?;
    let doc: serde_json::Value = serde_json::from_str(&text).map_err(LibError::from)?;
    let template = Template::load(args.template_dir.as_deref())?;
    let html = with_pipeline(progress, |p| p.render_ibom(doc, &template, &config))?;
    fs::write(&args.output, html)
        .map_err(|e| CliError::Runtime(format!("write {}: {}", args.output.display(), e)))?;
    println!("silkbom render -> {}", args.output.display());
    Ok(())
}

fn run_preview(
    board: &Path,
    html: &Path,
    unit: LengthUnit,
    output_unit: OutputUnit,
    tpl_path: Option<&Path>,
    config: &HtmlConfig,
    progress: super::args::ProgressMode,
) -> Result<(), CliError> {
    let loaded = LoadedBoard::read(board, unit)?;
    let source = loaded.source.with_output_unit(output_unit);
    let template = Template::load(tpl_path)?;
    let config = with_source_sha(config.clone(), &loaded.digest);
    let rendered = with_pipeline(progress, |p| p.board_to_html(source, &template, &config))?;
    fs::write(html, rendered)
        .map_err(|e| CliError::Runtime(format!("write {}: {}", html.display(), e)))?;
    println!("silkbom preview -> {}", html.display());
    Ok(())
}

pub(crate) fn cmd_preview(
    args: PreviewArgs,
    global: &GlobalArgs,
    progress: super::args::ProgressMode,
) -> Result<(), CliError> {
    let unit = LengthUnit::Nm;
    let config = parse_html_config(args.html_config)?;
    run_preview(
        &args.input,
        &args.output,
        unit,
        global.unit,
        args.template_dir.as_deref(),
        &config,
        progress,
    )
}

/// Same directory, stable 8-hex suffix, `.html` extension — the drag-and-drop contract.
pub(crate) fn drop_output_path(board: &Path, digest: &[u8; 32]) -> PathBuf {
    silkbom::artifact::output_path(board, "html", None, digest)
}

/// One stop point of `convert`. Only its product is materialised; everything
/// before that stage stays in memory. JSON stages keep the value so writing
/// streams pretty JSON straight to the sink — building a ~11 MB String while
/// the IR tree is still alive cost ~23 MB of extra peak heap on the primary
/// sample. HTML is already a final String.
#[derive(Debug)]
enum ConvertProduct {
    Ir(Box<BoardIr>),
    Ibom(Box<IbomDoc>),
    Html(String),
}

impl ConvertProduct {
    fn extension(&self) -> &'static str {
        match self {
            Self::Ir(_) => "ir.json",
            Self::Ibom(_) => "ibom.json",
            Self::Html(_) => "html",
        }
    }

    fn write_to<W: Write>(&self, writer: &mut W) -> Result<(), CliError> {
        match self {
            Self::Ir(value) => serde_json::to_writer_pretty(writer, value)
                .map_err(|e| CliError::Runtime(format!("serialize IR: {e}"))),
            Self::Ibom(value) => serde_json::to_writer_pretty(writer, value)
                .map_err(|e| CliError::Runtime(format!("serialize IBOM: {e}"))),
            Self::Html(text) => writer
                .write_all(text.as_bytes())
                .map_err(|e| CliError::Runtime(format!("write HTML: {e}"))),
        }
    }
}

/// Parse `--stages` and validate it is a non-empty prefix of the source's plan.
/// Pure: no I/O, no pipeline state — table-driven tested below.
fn parse_stages(
    raw: Option<String>,
    plan: &[silkbom::pipeline::Stage],
) -> Result<Vec<silkbom::pipeline::Stage>, CliError> {
    use silkbom::pipeline::Stage;

    let Some(list) = raw else {
        return Ok(plan.to_vec());
    };
    let mut parsed = Vec::new();
    for token in list.split(',') {
        let stage = match token.trim() {
            "parse" => Stage::Parse,
            "project" => Stage::Project,
            "render" => Stage::Render,
            other => {
                return Err(CliError::Usage(format!(
                    "unknown stage '{other}'; expected parse/project/render"
                )))
            }
        };
        parsed.push(stage);
    }
    if parsed.is_empty()
        || parsed.len() > plan.len()
        || !parsed.iter().zip(plan.iter()).all(|(a, b)| a == b)
    {
        return Err(CliError::Usage(format!(
            "--stages must be a prefix of {:?} for this input",
            plan.iter().map(|s| s.as_str()).collect::<Vec<_>>()
        )));
    }
    Ok(parsed)
}

/// Default output path: shared stable-suffix naming with the GUI.
fn convert_output_path(input: &Path, extension: &str, digest: &[u8; 32]) -> PathBuf {
    silkbom::artifact::output_path(input, extension, None, digest)
}

fn product_from_source(
    pipeline: &Pipeline<'_>,
    source: BoardSource,
    output_unit: OutputUnit,
    last: silkbom::pipeline::Stage,
    template_dir: Option<&Path>,
    config: &HtmlConfig,
) -> Result<ConvertProduct, CliError> {
    use silkbom::pipeline::Stage;

    let ir = pipeline.parse(source)?;
    if last == Stage::Parse {
        return Ok(ConvertProduct::Ir(Box::new(ir)));
    }
    let projected = pipeline.project(&ir, output_unit)?;
    if last == Stage::Project {
        return Ok(ConvertProduct::Ibom(Box::new(projected.ibom)));
    }
    let template = Template::load(template_dir)?;
    Ok(ConvertProduct::Html(
        pipeline.render(projected, &template, config)?,
    ))
}

fn product_from_ibom(
    pipeline: &Pipeline<'_>,
    text: &str,
    template_dir: Option<&Path>,
    config: &HtmlConfig,
) -> Result<ConvertProduct, CliError> {
    let doc: serde_json::Value = serde_json::from_str(text).map_err(LibError::from)?;
    let template = Template::load(template_dir)?;
    Ok(ConvertProduct::Html(
        pipeline.render_ibom(doc, &template, config)?,
    ))
}

/// Stop after a chosen stage and emit that stage's product. Everything before
/// the chosen stage stays in memory, only the final product is materialised.
pub(crate) fn cmd_convert(args: ConvertArgs, global: &GlobalArgs) -> Result<(), CliError> {
    use silkbom::pipeline::SourceKind;

    let config = parse_html_config(args.html_config)?;
    let unit = LengthUnit::Nm;
    let sink = |event: Event| emit_event(event, global.progress);
    let never_cancel: fn() -> bool = || false;
    let pipeline = Pipeline::new(&sink, &never_cancel);

    let input = args.input.as_path();
    let kind = SourceKind::for_path(input);
    let plan = Pipeline::plan(kind);
    let stages = parse_stages(args.stages, &plan)?;
    let template_dir = args.template_dir.as_deref();
    // 两种输入都只读一次：摘要与解析/渲染来自同一份字节快照。
    let (product, digest) = match kind {
        SourceKind::Board => {
            let loaded = LoadedBoard::read(input, unit)?;
            let source = loaded.source.with_output_unit(global.unit);
            let config = with_source_sha(config, &loaded.digest);
            let last = stages
                .last()
                .copied()
                .ok_or_else(|| CliError::Usage("--stages must not be empty".to_owned()))?;
            let product =
                product_from_source(&pipeline, source, global.unit, last, template_dir, &config)?;
            (product, loaded.digest)
        }
        SourceKind::Ibom => {
            // IBOM JSON 同样只读一次：摘要与 JSON 文本来自同一份字节。
            let bytes = fs::read(input)
                .map_err(|e| CliError::Runtime(format!("read {}: {}", input.display(), e)))?;
            let digest = sha256_bytes(&bytes);
            let config = with_source_sha(config, &digest);
            let text = std::str::from_utf8(&bytes)
                .map_err(|e| CliError::Runtime(format!("read {}: {}", input.display(), e)))?;
            (
                product_from_ibom(&pipeline, text, template_dir, &config)?,
                digest,
            )
        }
    };

    let extension = product.extension();
    if args.stdout {
        let stdout = std::io::stdout();
        let mut lock = stdout.lock();
        product.write_to(&mut lock)?;
        lock.flush()
            .map_err(|e| CliError::Runtime(format!("flush stdout: {e}")))?;
        return Ok(());
    }
    let out = args
        .out
        .unwrap_or_else(|| convert_output_path(input, extension, &digest));
    let file = fs::File::create(&out)
        .map_err(|e| CliError::Runtime(format!("create {}: {}", out.display(), e)))?;
    let mut writer = BufWriter::new(file);
    product.write_to(&mut writer)?;
    writer
        .flush()
        .map_err(|e| CliError::Runtime(format!("flush {}: {}", out.display(), e)))?;
    if global.progress == super::args::ProgressMode::Text {
        println!("silkbom convert -> {}", out.display());
    }
    Ok(())
}

pub(crate) fn cmd_samples(args: SamplesArgs) -> Result<(), CliError> {
    use silkbom::manifest::{format_results, SampleField, SampleManifest, SampleQuery};

    let filters = [
        args.role.is_some(),
        args.name.is_some(),
        args.selector.is_some(),
        args.group.is_some(),
        args.supported,
    ];
    if filters.iter().filter(|b| **b).count() > 1 {
        return Err(CliError::Usage(
            "sample query flags are mutually exclusive".to_string(),
        ));
    }

    let manifest_path = args
        .manifest
        .unwrap_or_else(|| PathBuf::from("tests/samples_manifest.json"));
    let manifest = SampleManifest::load(&manifest_path)?;
    let query = if let Some(role) = args.role {
        SampleQuery::Role(role)
    } else if let Some(name) = args.name {
        SampleQuery::Name(name)
    } else if let Some(selector) = args.selector {
        SampleQuery::Selector(selector)
    } else if let Some(group) = args.group {
        SampleQuery::Group(group)
    } else if args.supported {
        SampleQuery::Supported17
    } else {
        SampleQuery::All
    };
    let field = match args.field.as_deref().unwrap_or("name") {
        "id" => SampleField::Id,
        "name" => SampleField::Name,
        "group" => SampleField::Group,
        "golden-name" => SampleField::GoldenName,
        "path" => SampleField::Path,
        "role" => SampleField::Role,
        "version" => SampleField::Version,
        "json" => SampleField::Json,
        other => {
            return Err(CliError::Usage(format!(
                "unknown sample field '{other}'; expected id/name/group/golden-name/path/role/version/json"
            )))
        }
    };
    let repo_root = if args.absolute {
        Some(args.root.as_deref().unwrap_or_else(|| Path::new(".")))
    } else {
        None
    };
    let results = manifest.query(&query);
    print!("{}", format_results(&manifest, &results, field, repo_root)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn html_config_at_file_keeps_omitted_defaults() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "silkbom-html-config-{}-{nanos}.json",
            std::process::id()
        ));
        fs::write(&path, r#"{"theme":"dark"}"#).expect("write temp config");
        let parsed = parse_html_config(Some(format!("@{}", path.display())))
            .unwrap_or_else(|e| panic!("config file parses: {}", e.message()));
        fs::remove_file(&path).expect("remove temp config");
        assert_eq!(parsed.theme, "dark");
        assert_eq!(parsed.layer_view, HtmlConfig::default().layer_view);

        let err = parse_html_config(Some("@".to_owned())).unwrap_err();
        assert!(err.message().contains("file path"), "{}", err.message());
    }

    #[test]
    fn parse_stages_accepts_only_a_non_empty_prefix() {
        use silkbom::pipeline::{SourceKind, Stage};

        type StageCase<'a> = (Option<&'a str>, &'a [Stage], Option<&'a [Stage]>, &'a str);
        let board = Pipeline::plan(SourceKind::Board);
        let ibom = Pipeline::plan(SourceKind::Ibom);
        let cases: &[StageCase<'_>] = &[
            (None, &board, Some(&board), "default plan"),
            (Some("parse"), &board, Some(&[Stage::Parse]), "first stage"),
            (
                Some(" parse , project "),
                &board,
                Some(&[Stage::Parse, Stage::Project]),
                "trimmed prefix",
            ),
            (
                Some("parse,project,render"),
                &board,
                Some(&board),
                "full plan",
            ),
            (None, &ibom, Some(&ibom), "ibom default"),
            (Some("render"), &ibom, Some(&ibom), "ibom full"),
            (Some("project"), &board, None, "skipped stage"),
            (Some("parse,render"), &board, None, "non-prefix"),
            (
                Some("parse,project,render,render"),
                &board,
                None,
                "too long",
            ),
            (Some(""), &board, None, "empty token"),
            (Some("unknown"), &board, None, "unknown stage"),
            (Some("parse"), &ibom, None, "wrong source plan"),
        ];
        for (raw, plan, expected, label) in cases {
            let got = parse_stages(raw.map(str::to_owned), plan);
            match expected {
                Some(expected) => {
                    assert_eq!(
                        got.unwrap_or_else(|e| panic!("{label}: {}", e.message())),
                        *expected,
                        "{label}"
                    );
                }
                None => {
                    let err = got.unwrap_err();
                    assert!(
                        err.message().contains("stage") || err.message().contains("--stages"),
                        "{label}: {}",
                        err.message()
                    );
                }
            }
        }
    }

    #[test]
    fn convert_output_path_uses_stable_suffix_without_timestamps() {
        let cases = [
            ("C:/boards/beaglebone_ai.brd", "ir.json", "beaglebone_ai"),
            ("board.json", "html", "board"),
            ("C:/a b/x y.BRD", "ibom.json", "x y"),
        ];
        let digest = [0x12u8; 32];
        for (input, extension, stem) in cases {
            let path = convert_output_path(Path::new(input), extension, &digest);
            assert_eq!(path.parent(), Path::new(input).parent());
            let name = path.file_name().unwrap().to_string_lossy();
            let rest = name
                .strip_prefix(&format!("{stem}_"))
                .unwrap_or_else(|| panic!("unexpected name: {name}"));
            let (digits, got_extension) = rest.split_once('.').unwrap();
            assert_eq!(digits.len(), 8);
            assert!(digits.bytes().all(|b| b.is_ascii_hexdigit()));
            assert_eq!(got_extension, extension);
            assert_eq!(
                path,
                convert_output_path(Path::new(input), extension, &digest)
            );
        }
        // 只有与真实摘要一致的后缀才剥掉；伪后缀和日期名都要原样保留。
        let generated = convert_output_path(Path::new("board_12121212.brd"), "html", &digest);
        assert_eq!(generated.file_name().unwrap(), "board_12121212.html");
        let fake = convert_output_path(Path::new("board_9f3a2c17.brd"), "html", &digest);
        assert_eq!(fake.file_name().unwrap(), "board_9f3a2c17_12121212.html");
        let dated = convert_output_path(Path::new("board_20261201.brd"), "html", &digest);
        assert_eq!(dated.file_name().unwrap(), "board_20261201_12121212.html");
        assert_eq!(ConvertProduct::Ir(Box::default()).extension(), "ir.json");
        assert_eq!(ConvertProduct::Html("{}".to_owned()).extension(), "html");
        let mut buf = Vec::new();
        assert!(ConvertProduct::Html("{}".to_owned())
            .write_to(&mut buf)
            .is_ok());
        assert_eq!(String::from_utf8(buf).unwrap(), "{}");
    }

    #[test]
    fn drop_output_stays_in_same_directory_with_stable_suffix() {
        let cases = [
            ("C:/boards/beaglebone_ai.brd", "beaglebone_ai"),
            ("C:/my.board/v1.BRD", "v1"),
            ("board.brd", "board"),
            ("C:/a b/x y.brd", "x y"),
        ];
        for (input, stem) in cases {
            let output = drop_output_path(Path::new(input), &[0x34u8; 32]);
            assert_eq!(output.parent(), Path::new(input).parent());
            assert!(output
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("{stem}_")));
            assert!(output.to_string_lossy().ends_with(".html"));
        }
    }
}
