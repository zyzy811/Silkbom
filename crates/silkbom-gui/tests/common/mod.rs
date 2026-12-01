//! 集成测试共用的临时目录与 CLI parity 工具（不引入 tempfile 依赖）。
// 各测试文件只用到 helper 的子集，未引用的项不构成死代码。
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use silkbom::html::config::HtmlConfig;
use silkbom_gui::core::{ConvertOptions, Runner, UiMessage};

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("silkbom-gui-{tag}-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// 按优先级查找 CLI 二进制：显式环境变量 > debug 构建产物 > dist 副本。
pub fn find_cli_binary(root: &Path) -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(path) = std::env::var("SILKBOM_BIN") {
        if !path.trim().is_empty() {
            candidates.push(PathBuf::from(path));
        }
    }

    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    let debug = target_dir.join("debug/silkbom_cli");
    candidates.push(debug.with_extension("exe"));
    candidates.push(debug);
    candidates.push(root.join("dist/silkbom_cli.exe"));

    candidates.into_iter().find(|path| path.is_file())
}

/// 用同一个 `HtmlConfig` 分别跑 GUI Runner 与 CLI `preview`，逐字节比对产物。
/// CLI 不存在时 skip 并打印清晰提示，不伪装成通过。
pub fn assert_cli_parity(root: &Path, input: &Path, config: &HtmlConfig, tag: &str) {
    let Some(cli) = find_cli_binary(root) else {
        eprintln!(
            "[{tag}] SKIP: 未找到 silkbom CLI 二进制（已尝试 SILKBOM_BIN、\
             CARGO_TARGET_DIR/debug/silkbom_cli(.exe)、dist/silkbom_cli.exe）；\
             设置 SILKBOM_BIN 后重跑即可启用本项检查"
        );
        return;
    };
    eprintln!("[{tag}] CLI binary: {}", cli.display());

    let digest = silkbom::hash::sha256_file(input).expect("hash input for parity");
    let file_name = format!("{}.html", silkbom::artifact::artifact_stem(input, &digest));

    // GUI 侧：同一配置 + 输出重定向到临时目录。
    let gui_tmp = TempDir::new("cli-parity-gui");
    let options = ConvertOptions {
        output_dir: Some(gui_tmp.path().to_path_buf()),
        html_config: config.clone(),
        ..ConvertOptions::default()
    };
    let runner = Runner::new(options).expect("runner");
    let rx = runner.state_rx();
    runner.enqueue([input.to_path_buf()]);
    while let Ok(msg) = rx.recv_timeout(Duration::from_secs(180)) {
        if matches!(msg, UiMessage::FinishedAll) {
            break;
        }
    }
    let gui_file = gui_tmp.path().join(&file_name);
    assert!(
        gui_file.exists(),
        "GUI HTML not written: {}",
        gui_file.display()
    );

    // CLI 侧：同一输入、同一 HtmlConfig JSON。
    let cli_tmp = TempDir::new("cli-parity-cli");
    let cli_file = cli_tmp.path().join(&file_name);
    let config_json = serde_json::to_string(config).expect("serialize HtmlConfig");
    let status = Command::new(&cli)
        .arg("preview")
        .arg(input)
        .arg("--html-config")
        .arg(&config_json)
        .arg(&cli_file)
        .status()
        .expect("spawn silkbom preview");
    assert!(status.success(), "silkbom preview failed: {status}");
    assert!(
        cli_file.exists(),
        "CLI HTML not written: {}",
        cli_file.display()
    );

    let gui_bytes = std::fs::read(&gui_file).expect("read GUI HTML");
    let cli_bytes = std::fs::read(&cli_file).expect("read CLI HTML");
    assert_eq!(
        gui_bytes, cli_bytes,
        "byte mismatch for [{tag}] with --html-config {config_json}"
    );
}
