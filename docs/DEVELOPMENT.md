# 开发与 Review 纪律

适用 `src/`、`crates/silkbom-gui/src/`、`assets/ibom/`、构建脚本与测试。事实链以 [PRODUCT_POSITIONING.md](PRODUCT_POSITIONING.md) 为准；门禁细节见 [VERIFY.md](VERIFY.md)。

## 代码与文档

- 注释解释“为什么”，字段/算法依据写清来源（BRD 块类型、schema、实测证据）；历史结论不进入本仓库，过程稿不进 `docs/`。
- `docs/` 只留与代码交叉印证的事实；不写 PASS 数、文件数、体积快照。新增/改名同步 `INDEX.md` 与 `README.md`，仓库内用相对链接。
- 用户样本路径、公司内部位号/项目名不进代码或当前文档；manifest 用中性名 + SHA-256，样本本体不入库。
- 生产模块显式导入；`use super::*;` 仅限 `#[cfg(test)] mod tests`；模块改名跟编译器报错手改，禁止全局替换。
- 字符串切片 `&s[..idx]` 的 `idx` 只能来自 `char_indices()`+`len_utf8()`、ASCII 子扫描或已证明 ASCII 的长度；BRD 文本走 `byte_reader::decode_brd_text()`。

## 错误、安全与日志

| 场景 | 机制 |
|---|---|
| 文件不存在、版本不支持、字段链断裂、JSON schema 不符、模板占位符缺失 | `Result<T,E>` + `?` |
| 合法缺失（空网名、可选属性、无 padstack 的 pad） | `Option<T>` / 显式默认值 |
| 用户取消 | `Error::Cancelled(stage)`，不是默认值 |
| 内部不变量破坏且无法安全继续 | `panic!` / 带说明的 `expect` |

- 库公共边界只有 `crate::error::{Result,Error}`（`Usage/Io/Parse/Template/Cancelled`）；CLI 为 `Usage→2`、其余 `→1`。低层 `String` 错误在管线边界升为 `Error::Parse` 并保留原文案；已有 `[E-...]` 不重写。
- 生产路径禁裸 `unwrap()`/`expect()`；`is_some()` 后 `unwrap()` 不类型安全，用 `typed_offset()`/`typed_off()` 或 `let … else`。`catch_unwind()` 不做常规控制流。
- panic 白名单：测试/最小合成样本、编译期内存序列化（含 `'?'` glyph fallback）、上游 validation 保证的 face/index 与枚举穷尽、并行结果槽。新增/修改 panic 点须登记；诊断回退保持可见。
- 证据层 `constraints.rs` 的 `unwrap_or(0)` 不升级：界内真 0 合法，越界才 `None`；由 `safe_field_reads_keep_real_zero_and_only_default_on_out_of_range` 锁定。
- 外部输入（BRD、JSON、CLI 参数、配置）校验长度/范围/枚举；输出路径由调用方显式给出；模板渲染转义用户文本，不把 IR 字段直接拼进 HTML/JSON 字符串。
- `--log-file` 首次 `writeln`/`flush` 失败按 ProgressMode 输出 warning/Event JSONL，`AtomicBool` 抑制重复，不写回失败 sink；退出码与协议不变。不引入 `thiserror`/`anyhow`/`tracing`/`env_logger`。

## 几何、性能与依赖

- 几何硬口径见 [PRODUCT_POSITIONING.md](PRODUCT_POSITIONING.md) 与 [PLACE_BOUND_ROTATION_IBOM.md](PLACE_BOUND_ROTATION_IBOM.md)；诊断只输出，不参与业务分支。
- 性能改动先跑 `dev/examples/profile.rs` / `probe_memory.rs` 基线，一次只变 source / renderer / template / 工具链中的一项；热点避免重复解析、重复序列化与无谓分配。
- 新依赖须说明不可替代理由；不引入低价值依赖。核心依赖见 [ARCHITECTURE.md](ARCHITECTURE.md)。

## 测试与提交

- 新行为必须有可证伪门禁；断言必须能失败，关键不变量至少一个反例测试；同步测试口径，旧口径不得在测试里复活。
- 表驱动 + 合成样本优先；私有纯函数同模块直测，不为测试暴露公共 API；I/O、日志、时间在端口层。
- 改 `assets/ibom/*` 后必须 `bash build.sh --compile` 重建同步 release，再跑 `dev/scripts/gen_verify_html.sh`。
- 一次提交只做一件事；前缀 `feat:`/`fix:`/`refactor:`/`docs:`/`test:`。提交前 `bash build.sh --quick`，发布前先 `--compile` 再 `--verify`（源码/模板变动后必须重编译）；先在 `.workbuddy/memory/YYYY-MM-DD.md` 追加工作日志并随改动一并提交。

## 发布与自动更新

- 版本唯一真值是 workspace `Cargo.toml` 的 `[workspace.package] version`，发布脚本从 cargo metadata 读取，`.iss` 经 `/DAppVersion` 注入，不手工改版本号。
- `bash dev/scripts/release.sh --dry-run` 构建发布产物（落在 gitignore 的 `dist/release/`）：Setup.exe、绿色 zip、`latest.json`。GUI/CLI 裸 exe 只是安装器与 zip 的中间输入，不上传；`--verify-only` 按 `latest.json` 的 size/sha256 复核成品。
- `--upload` 需要本机安装并登录 `gh` CLI；它创建/复用 `v<version>` Release，只上传 Setup.exe、绿色 zip 与 `latest.json` 三个资产。清单地址是 `releases/latest/download/latest.json`，GUI「关于」页的「检查更新」读它做版本比较。
- sha256 只做下载完整性校验（传输损坏/断点续传），不是来源认证：开发阶段无外部用户，清单与资产同宿 GitHub Release，不做签名验签。GitHub Release 自身已提供资产 digest，因此不再单独产出 `SHA256SUMS.txt`。
- 安装器 `dev/installer/Silkbom.iss`：固定 AppId、`CloseApplications` 关闭占用进程、配置留在 `%APPDATA%\Silkbom`（安装器不触碰）、`/PORTABLE=1` 绿色模式；静默升级参数为 `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /updated`。
- GUI 更新链路（只读 → 下载 → 校验 → 启动安装器 → 自动退出）在 `crates/silkbom-gui/src/updater.rs`；新增依赖理由：ureq（同步 HTTP，后台线程调用，rustls 无 C 依赖）、sha2（与 root 同版本，校验下载完整性）。
- 新增/改动更新文案必须同步 `locales/{en,zh-CN}.yml`，两文件键集合保持一致。

## Review

- 分级：🔴 blocker（正确性/数据损坏/安全/契约/协议破坏）必修并复核；🟡 suggestion（边界、测试缺口、热点、职责、重复）逐条回复；💭 nit 可选。
- 按变更范围必查：解析/mapper（真值、几何、数值）、模板（分片哈希、JS 剥离、前端回归、release 重建）、构建/测试（门禁可证伪、内置/外置口径不漂移）、CLI/JSON/新依赖（契约、错误、依赖理由）。
- 作者给目的、影响面、验证命令与结果、证据路径；复核人先读目的与证据再看 diff，一次给完整反馈，无把握标「待验证」。
- 人工裁决真值归属、几何口径、诊断是否参与业务、断言是否有效、注释是否解释 why；自动化负责 `--quick`/`--compile`/`--verify`。门禁通过不等于审查通过。
- 输出格式：级别 + 短标题、`文件:行号`、问题、影响/复现、建议方向；结尾给总体评价、优先级与写得好的地方。
