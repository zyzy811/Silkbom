//! 更新检查：读取所选源（Gitee / GitHub）的 latest.json，比较版本。
//!
//! 用户在「关于」页显式选择更新源，默认 Gitee。清单与下载资产都来自同一源，
//! 检查结果携带该清单的 setup 资产，避免中途换源或版本漂移。
//! sha256 只做下载完整性校验，不是来源认证（开发阶段无外部用户，不做签名验签）。
//!
//! 网络请求在调用方后台线程执行，避免阻塞 egui 主线程。

use std::fmt;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

/// 清单源，按顺序尝试：Gitee 优先（国内直连），失败回退 GitHub。
/// 两者的 `latest.json` 由同一份产物生成，资产 URL 各指向本源，sha256 一致。
pub const MANIFEST_URLS: [&str; 2] = [
    "https://gitee.com/zy811/Silkbom/raw/main/latest.json",
    "https://github.com/zyzy811/Silkbom/releases/latest/download/latest.json",
];
const REPO_URL: &str = "https://github.com/zyzy811/Silkbom";
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const TIMEOUT_SECS: u64 = 10;

/// 更新源。默认 Gitee（国内直连），可在「关于」页切换到 GitHub。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UpdateSource {
    #[default]
    Gitee,
    GitHub,
}

impl UpdateSource {
    pub const ALL: [Self; 2] = [Self::Gitee, Self::GitHub];

    pub fn manifest_url(self) -> &'static str {
        match self {
            Self::Gitee => MANIFEST_URLS[0],
            Self::GitHub => MANIFEST_URLS[1],
        }
    }

    /// 文案 key；枚举只表达身份，翻译交给 UI 层的 `tr()`。
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Gitee => "app.source.gitee",
            Self::GitHub => "app.source.github",
        }
    }
}

/// latest.json 的资产条目（阶段 3 下载用 url/size/sha256）。
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Asset {
    pub kind: String,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// 发布清单。未知字段忽略，便于将来加字段不破旧客户端。
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    pub schema: u32,
    pub version: String,
    pub pub_date: String,
    pub channel: String,
    pub assets: Vec<Asset>,
}

impl Manifest {
    /// 取指定 kind 的资产；清单里同名 kind 取第一个。
    pub fn asset(&self, kind: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.kind == kind)
    }
}

/// 检查结果。错误用字符串承载，便于 UI 直接显示，不引入 thiserror。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckResult {
    UpToDate,
    Available {
        current: String,
        latest: String,
        url: String,
        /// 检查时所用清单的 setup 资产；下载与检查同源，避免中途换源或版本漂移。
        setup: Option<Asset>,
    },
    Failed(String),
}

impl fmt::Display for CheckResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UpToDate => write!(f, "up to date"),
            Self::Available { latest, .. } => write!(f, "available: {latest}"),
            Self::Failed(e) => write!(f, "failed: {e}"),
        }
    }
}

/// 解析清单文本。单独暴露便于离线测试，不依赖网络。
pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let manifest: Manifest =
        serde_json::from_str(text).map_err(|e| format!("invalid manifest: {e}"))?;
    if manifest.schema != 1 {
        return Err(format!("unsupported manifest schema: {}", manifest.schema));
    }
    if manifest.assets.is_empty() {
        return Err("manifest has no assets".to_owned());
    }
    Ok(manifest)
}

/// 从清单文本判断当前版本是否需要更新。
pub fn compare(current: &str, manifest: &Manifest) -> CheckResult {
    if version_greater(&manifest.version, current) {
        let url = manifest
            .asset("setup")
            .or_else(|| manifest.asset("portable"))
            .map(|a| a.url.clone())
            .unwrap_or_else(|| format!("{REPO_URL}/releases"));
        CheckResult::Available {
            current: current.to_owned(),
            latest: manifest.version.clone(),
            url,
            setup: manifest.asset("setup").cloned(),
        }
    } else {
        CheckResult::UpToDate
    }
}

/// 语义版本比较：`MAJOR.MINOR.PATCH`，忽略前导 `v` 与预发布后缀。
/// 无法解析的段按 0 处理，保证比较是总序且不 panic。
pub fn version_greater(lhs: &str, rhs: &str) -> bool {
    let a = version_triplet(lhs);
    let b = version_triplet(rhs);
    a > b
}

fn version_triplet(s: &str) -> (u64, u64, u64) {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let mut get = || -> u64 { parts.next().unwrap_or("0").parse().unwrap_or(0) };
    (get(), get(), get())
}

/// 阻塞式拉取清单。调用方必须在后台线程执行。
pub fn fetch_manifest(url: &str) -> Result<Manifest, String> {
    // http_status_as_error 默认 true；4xx/5xx 直接作为错误处理。
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(TIMEOUT_SECS)))
        .build();
    let agent: ureq::Agent = config.into();

    let mut response = agent
        .get(url)
        .header("User-Agent", concat!("silkbom/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("request failed: {e}"))?;

    let mut body = String::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_string(&mut body)
        .map_err(|e| format!("read failed: {e}"))?;
    if body.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("manifest too large".to_owned());
    }
    parse_manifest(&body)
}

/// 从指定源拉取清单；注入 fetch 便于离线测试源选择。
pub fn fetch_for_source<F>(source: UpdateSource, mut fetch: F) -> Result<Manifest, String>
where
    F: FnMut(&str) -> Result<Manifest, String>,
{
    fetch(source.manifest_url())
}

/// 对指定源执行「拉取 + 比较」。在后台线程调用。
pub fn check_source(source: UpdateSource, current: &str) -> CheckResult {
    match fetch_for_source(source, fetch_manifest) {
        Ok(manifest) => compare(current, &manifest),
        Err(e) => CheckResult::Failed(e),
    }
}

/// 使用当前 UI 选择的源检查一次。供测试与非 UI 调用方使用。
pub fn check(current: &str) -> CheckResult {
    check_source(source(), current)
}

/// UI 侧检查状态。全局单例避免改动 `SilkbomApp` 的构造（多处测试字面初始化）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    Done(CheckResult),
}

static UPDATE_STATE: OnceLock<Mutex<UpdateState>> = OnceLock::new();

fn state_slot() -> &'static Mutex<UpdateState> {
    UPDATE_STATE.get_or_init(|| Mutex::new(UpdateState::Idle))
}

/// 读取当前检查状态；锁中毒时按 Idle 处理，不 panic。
pub fn state() -> UpdateState {
    state_slot()
        .lock()
        .map(|s| s.clone())
        .unwrap_or(UpdateState::Idle)
}

static UPDATE_SOURCE: OnceLock<Mutex<UpdateSource>> = OnceLock::new();
static SOURCE_GENERATION: AtomicU64 = AtomicU64::new(0);

fn source_slot() -> &'static Mutex<UpdateSource> {
    UPDATE_SOURCE.get_or_init(|| Mutex::new(UpdateSource::default()))
}

/// 当前 UI 选择的更新源；默认 Gitee。
pub fn source() -> UpdateSource {
    source_slot().lock().map(|s| *s).unwrap_or_default()
}

/// 换源会让在途检查 / 下载的结果失效：递增代号并清空两组状态。
pub fn set_source(next: UpdateSource) {
    if source() == next {
        return;
    }
    if let Ok(mut slot) = source_slot().lock() {
        *slot = next;
    }
    SOURCE_GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut slot) = state_slot().lock() {
        *slot = UpdateState::Idle;
    }
    if let Ok(mut slot) = install_slot().lock() {
        *slot = InstallState::Idle;
    }
}

fn generation() -> u64 {
    SOURCE_GENERATION.load(Ordering::SeqCst)
}

/// 启动一次后台检查（当前版本编译期固定）。重复点击时若正在检查则忽略。
/// 源与代号在启动瞬间锁定；换源后旧结果会被丢弃，不覆盖新源状态。
pub fn spawn_check() {
    let selected = source();
    let gen = generation();
    {
        let mut slot = state_slot().lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*slot, UpdateState::Checking) {
            return;
        }
        *slot = UpdateState::Checking;
    }
    let current = env!("CARGO_PKG_VERSION").to_owned();
    thread::spawn(move || {
        let result = check_source(selected, &current);
        if gen != generation() {
            return;
        }
        if let Ok(mut slot) = state_slot().lock() {
            *slot = UpdateState::Done(result);
        }
    });
}

// ---------------------------------------------------------------------------
// 阶段 3：下载 → 校验 → 启动安装器
// ---------------------------------------------------------------------------

/// 安装的阶段状态，供 UI 显示进度与结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallState {
    Idle,
    Downloading,
    Verifying,
    Launching,
    /// 安装器已启动，GUI 应当退出让出文件锁。
    Launched,
    Failed(String),
}

static INSTALL_STATE: OnceLock<Mutex<InstallState>> = OnceLock::new();

fn install_slot() -> &'static Mutex<InstallState> {
    INSTALL_STATE.get_or_init(|| Mutex::new(InstallState::Idle))
}

pub fn install_state() -> InstallState {
    install_slot()
        .lock()
        .map(|s| s.clone())
        .unwrap_or(InstallState::Idle)
}

fn set_install_state(next: InstallState) {
    if let Ok(mut slot) = install_slot().lock() {
        *slot = next;
    }
}

/// 换源后丢弃在途下载的状态写入，避免旧源结果污染新源界面。
fn set_install_state_if_current(gen: u64, next: InstallState) {
    if gen == generation() {
        set_install_state(next);
    }
}

/// 流式下载到临时文件，同时累计 SHA-256；校验 size 与清单 sha256。
/// 返回落地文件路径（供启动安装器）。
fn download_verified(asset: &Asset) -> Result<PathBuf, String> {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(300)))
        .build();
    let agent: ureq::Agent = config.into();
    let mut response = agent
        .get(&asset.url)
        .header("User-Agent", concat!("silkbom/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| format!("download failed: {e}"))?;

    let temp = std::env::temp_dir().join(format!(
        "silkbom-update-{}-{}",
        std::process::id(),
        asset.name
    ));
    let mut file = File::create(&temp).map_err(|e| format!("create temp failed: {e}"))?;
    let mut hasher = Sha256::new();
    let mut written: u64 = 0;
    let mut buf = [0u8; 64 * 1024];
    {
        let mut reader = response.body_mut().as_reader();
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("read failed: {e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("write failed: {e}"))?;
            hasher.update(&buf[..n]);
            written += n as u64;
            if written > asset.size {
                drop(file);
                let _ = std::fs::remove_file(&temp);
                return Err("downloaded size exceeds manifest".to_owned());
            }
        }
    }
    file.flush().map_err(|e| format!("flush failed: {e}"))?;
    drop(file);

    if written != asset.size {
        let _ = std::fs::remove_file(&temp);
        return Err(format!(
            "size mismatch: expected {}, got {}",
            asset.size, written
        ));
    }
    let digest: [u8; 32] = hasher.finalize().into();
    let actual = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if !actual.eq_ignore_ascii_case(&asset.sha256) {
        let _ = std::fs::remove_file(&temp);
        return Err(format!(
            "sha256 mismatch: expected {}, got {}",
            asset.sha256, actual
        ));
    }
    Ok(temp)
}

/// 启动 Inno Setup 静默安装。参数与 dev/installer/Silkbom.iss 一致。
/// 不等待子进程：Setup 会自行拉起真正的安装进程并请求关闭本 GUI。
fn launch_installer(path: &PathBuf) -> Result<(), String> {
    Command::new(path)
        .args([
            "/VERYSILENT",
            "/SUPPRESSMSGBOXES",
            "/NORESTART",
            "/SP-",
            "/updated",
        ])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("launch installer failed: {e}"))
}

/// 启动后台安装流程。仅接受 setup 资产（绿色 zip 无法静默更新）。
/// 与检查一样锁定源代号；换源后在途下载不再写回状态。
pub fn spawn_install(asset: &Asset) {
    let gen = generation();
    {
        let mut slot = install_slot().lock().unwrap_or_else(|e| e.into_inner());
        if !matches!(*slot, InstallState::Idle) && !matches!(*slot, InstallState::Failed(_)) {
            return;
        }
        *slot = InstallState::Downloading;
    }
    let asset = asset.clone();
    thread::spawn(move || {
        set_install_state_if_current(gen, InstallState::Downloading);
        let path = match download_verified(&asset) {
            Ok(p) => p,
            Err(e) => {
                set_install_state_if_current(gen, InstallState::Failed(e));
                return;
            }
        };
        set_install_state_if_current(gen, InstallState::Verifying);
        // 校验已在 download_verified 内流式完成，这里仅语义分段，便于 UI 显示。
        set_install_state_if_current(gen, InstallState::Launching);
        if let Err(e) = launch_installer(&path) {
            set_install_state_if_current(gen, InstallState::Failed(e));
            return;
        }
        let _ = std::fs::remove_file(&path);
        set_install_state_if_current(gen, InstallState::Launched);
    });
}

/// 把 sha256 字节转成小写 hex，供离线测试复用。
pub fn hex_digest(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest: [u8; 32] = hasher.finalize().into();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// 下载校验的纯逻辑：size 与 sha256 都匹配才通过。
pub fn verify_download(
    data: &[u8],
    expected_size: u64,
    expected_sha256: &str,
) -> Result<(), String> {
    if data.len() as u64 != expected_size {
        return Err(format!(
            "size mismatch: expected {}, got {}",
            expected_size,
            data.len()
        ));
    }
    let actual = hex_digest(data);
    if !actual.eq_ignore_ascii_case(expected_sha256) {
        return Err(format!(
            "sha256 mismatch: expected {}, got {}",
            expected_sha256, actual
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_triplet_handles_v_prefix_and_prerelease() {
        assert_eq!(version_triplet("0.6.0"), (0, 6, 0));
        assert_eq!(version_triplet("v1.2.3"), (1, 2, 3));
        assert_eq!(version_triplet("V2.0.1-beta.1"), (2, 0, 1));
        assert_eq!(version_triplet("garbage"), (0, 0, 0));
    }

    #[test]
    fn version_greater_is_strict() {
        assert!(version_greater("0.7.0", "0.6.0"));
        assert!(version_greater("0.6.1", "0.6.0"));
        assert!(version_greater("1.0.0", "0.99.99"));
        assert!(!version_greater("0.6.0", "0.6.0"));
        assert!(!version_greater("0.5.9", "0.6.0"));
    }

    const SAMPLE: &str = r#"{
  "schema": 1,
  "version": "0.7.0",
  "pub_date": "2026-12-01T00:00:00Z",
  "channel": "stable",
  "assets": [
    {"kind":"setup","name":"s.exe","url":"https://example.test/s.exe","size":1,"sha256":"abc"}
  ]
}"#;

    #[test]
    fn parse_manifest_reads_assets() {
        let m = parse_manifest(SAMPLE).expect("parse");
        assert_eq!(m.version, "0.7.0");
        assert_eq!(m.asset("setup").unwrap().sha256, "abc");
        assert!(m.asset("cli").is_none());
    }

    #[test]
    fn parse_manifest_rejects_bad_schema_and_empty_assets() {
        assert!(parse_manifest(
            r#"{"schema":2,"version":"1","pub_date":"","channel":"","assets":[]}"#
        )
        .is_err());
        assert!(parse_manifest(
            r#"{"schema":1,"version":"1","pub_date":"","channel":"","assets":[]}"#
        )
        .is_err());
    }

    #[test]
    fn compare_reports_available_with_setup_url() {
        let m = parse_manifest(SAMPLE).expect("parse");
        match compare("0.6.0", &m) {
            CheckResult::Available {
                current,
                latest,
                url,
                setup,
            } => {
                assert_eq!(current, "0.6.0");
                assert_eq!(latest, "0.7.0");
                assert_eq!(url, "https://example.test/s.exe");
                assert_eq!(setup.expect("setup asset").sha256, "abc");
            }
            other => panic!("expected Available, got {other}"),
        }
    }

    #[test]
    fn update_source_maps_to_its_own_manifest_url() {
        assert!(UpdateSource::Gitee
            .manifest_url()
            .starts_with("https://gitee.com/"));
        assert!(UpdateSource::GitHub
            .manifest_url()
            .starts_with("https://github.com/"));
        assert!(UpdateSource::Gitee.manifest_url().ends_with("/latest.json"));
        assert!(UpdateSource::default() == UpdateSource::Gitee);
    }

    #[test]
    fn fetch_for_source_uses_only_the_selected_url() {
        let m = parse_manifest(SAMPLE).expect("parse");
        for source in UpdateSource::ALL {
            let mut calls = Vec::new();
            let got = fetch_for_source(source, |url| {
                calls.push(url.to_owned());
                Ok(m.clone())
            })
            .expect("selected source");
            assert_eq!(got, m);
            assert_eq!(calls, vec![source.manifest_url()]);
        }
    }

    #[test]
    fn fetch_for_source_propagates_selected_source_error() {
        let got = fetch_for_source(UpdateSource::GitHub, |_| Err("offline".to_owned()));
        assert!(got.is_err());
        assert!(got.unwrap_err().contains("offline"));
    }

    #[test]
    fn compare_reports_up_to_date() {
        let m = parse_manifest(SAMPLE).expect("parse");
        assert_eq!(compare("0.7.0", &m), CheckResult::UpToDate);
        assert_eq!(compare("0.8.0", &m), CheckResult::UpToDate);
    }

    #[test]
    fn verify_download_checks_size_then_sha256() {
        let data = b"silkbom update payload";
        let sha = hex_digest(data);
        assert!(verify_download(data, data.len() as u64, &sha).is_ok());
        assert!(verify_download(data, 1, &sha).is_err());
        assert!(verify_download(data, data.len() as u64, "deadbeef").is_err());
    }

    #[test]
    fn sha256_is_case_insensitive_in_manifest() {
        let data = b"abc";
        let sha = hex_digest(data);
        assert!(verify_download(data, 3, &sha.to_uppercase()).is_ok());
    }
}
