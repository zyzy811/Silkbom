# 构建与验证

编译与验证分离：`--verify` 永不重编译，只消费 `--compile`/`--build` 的二进制（CLI 缺失即报错）。可选环境组缺失时跳过并警告，`--strict` 改为硬失败（CI）。唯一入口是 `build.sh`。

## 入口

| 命令 | 作用 |
|---|---|
| `bash build.sh --compile` | Rust release 编译并同步 `dist/silkbom_cli.exe` |
| `bash build.sh --build` | 默认：编译 + parse/project/preview 导出交付 HTML |
| `bash build.sh --quick` | fmt + clippy + `cargo test` |
| `bash build.sh --verify` | 全部可用门禁（含 GUI 测试），不重编译 release；缺环境跳过+警告 |
| `bash build.sh --verify <group>` | 只跑一组：`rust`/`cli`/`samples`/`data`/`js`/`ui`/`gui` |
| `bash build.sh --verify --strict` | 缺环境改为硬失败（CI） |
| `bash build.sh --env [group]` | 打印环境能力表，不跑门禁 |
| `bash dev/scripts/setup_test_env.sh` | 一次性准备数据 venv 与 npm 依赖，并检查 UI 解释器 |
| `bash build.sh --build-gui` / `--test-gui` | release GUI 同步 / GUI 测试 + CLI parity（独立入口；GUI 测试已在默认 `--verify` 内） |
| `bash build.sh --sync-bin` / `--audit-git` | 补同步已编译 CLI / 仓库体积与泄漏审计 |
| `bash build.sh --fingerprint cli\|gui` | 打印交付产物的内容指纹（排查看是否过期） |
| `BUILD_FRESH=1 bash build.sh --compile` | 清空 cargo target 后全新构建 |

裸 `cargo build --release` 不更新 `dist/`（Cargo 无链接后钩子）。`--perf` 已移除；性能剖析改为手动 example。

## 路径与环境

| 变量 | 规则 / 用途 |
|---|---|
| `CARGO_TARGET_DIR` | 环境变量 > `cargo metadata` > `target`；build.sh / gen_verify_html.sh / oracle / make_golden.py 共用 |
| `SILKBOM_BIN` | release CLI 绝对路径，供 gen_verify_html.sh / oracle |
| `PRIMARY_BRD` / `PRIMARY_NAME` | manifest `role: primary`（当前 `beaglebone_ai`） |
| `SILKBOM_WORK` | 统一临时根，默认 `%TEMP%/silkbom-work/`（probe/logs/scratch/build-cache）；用户样本保留 |
| `PY_DATA` | 显式 env > 仓内 `toolchain/ibomenv`/`.venv` > `python3`；需 `jsonschema`，跑契约/oracle/多样本 |
| `PY_UI` | 显式 env > `python3`；需 `playwright`，跑前端行为 |

两套 Python 不可互换。一次性准备：

```bash
bash dev/scripts/setup_test_env.sh
# 若 UI 解释器缺 playwright：
python3 -m pip install -r requirements-ui.txt
PY_UI=<带 playwright 的 python> bash build.sh --env
```

`requirements-test.txt` 固定数据门禁依赖，`requirements-ui.txt` 只给 UI 解释器。`build.rs` 用 `rc.exe` 编入图标/版本资源（非 Windows 跳过）。

## 验证链

`--verify` 主链只消费 Rust 产物，前端回归只加载 silkbom HTML。产物是否过期由**内容指纹**判定，不按 mtime：CLI 只依赖 `src/`、`assets/ibom/`、根 Cargo/build 文件；GUI 额外依赖 `crates/silkbom-gui/`（含 locales 与 assets）。因此只改 GUI 不会误报 CLI stale，单纯 `touch` 或重新 checkout 不会造成假过期；依赖内容真实变化才报 `STALE` 并要求先重建。指纹记录写在 `dist/.freshness/`，由 build.sh 在编译成功后生成，可用 `--fingerprint cli|gui` 查看。门禁按环境分组：`rust`(cargo)、`cli`(release exe)、`samples`(manifest+.brd)、`data`(Python/jsonschema)、`js`(node/acorn)、`ui`(Python/playwright)、`gui`(cargo + GUI 测试夹具，自建 debug CLI 做 parity)；探测结果打印为 `[env] capability table`，不可用组输出 `[SKIP]`，`--strict` 下输出 `[FAIL]`。verify0 导出是交付组（除 rust/gui）的公共前置，不参与过滤；`--verify rust` / `--verify gui` 独立运行，不要求 release CLI。阶段：verify0（parse/project + supported 样本）→ verify/1（exportJson 契约、Node JS 纯函数）→ verify/2（preview/brd 与 render/official 两份 Silkbom 模板 HTML + 前端行为）→ verify/3（Rust gate + clippy + fmt + GUI 测试；零用例的 doc-test 已移除）→ verify/4（多样本结构）→ verify/5–7（3 个 raw mil oracle）。gate 名称与结果以当次输出为准。

GUI 的 `build.rs` 显式声明 `locales/*.yml` 与 `assets/*` 为编译输入（`rust_i18n!` / `include_bytes!` 自己不声明文案文件），所以只改翻译文案也会触发 cargo 重编，不再需要 touch 源码。模板/CSS/JS 变化由根 `build.rs` 的 `rerun-if-changed` 触发 release 重编；`--verify` 每次都重新生成验证 HTML，无需手动跑 `gen_verify_html.sh`。

三个 oracle 共用单一 BoardIR 1.0.0：zone 结构只读整数 nm path；zone 等价门禁在 Python 侧乘 `1/25400` 后与 raw mil exportJson 比对；VALUE 不涉几何。

## 门禁分层与真值

| 层 | 入口 | 能决定 | 不能决定 |
|---|---|---|---|
| Rust 单元/集成/doc、`cargo clippy`/`fmt` | `cargo test`、静态质量 | 解析、投影、序列化、不变量 | 产品功能范围 |
| JS 纯函数 | `npm run test:js`（`node:test`） | `pure.js` 结构签名、查找、勾选、转义、几何/二分 | DOM 行为 |
| 前端行为 | `tests/python/test_html_frontend_regression.py` | 交互、热区、配色、跨路径一致 | HTML 数据模型 |
| exportJson 契约 / 多样本结构 | `tests/python/compare_exportjson.py`、`test_multi_sample.py` | 官方字段子集、schema/引用/坐标/层数 | 模板私有字段、板级图形必然性 |
| 官方 oracle | zone/VALUE 三项 | 几何、弧向、网名、VALUE 的事实 | IR/IBOM 字段设计 |
| 异形 pad | `tests/custom_pad_brd.rs` | x1C `@+36→x28` 链与官方顶点等价 | — |

1. **官方 Cadence exportJson/extracta** 是几何真值；Rust 链是产品实现；C++/Python mapper 与 upstream 已归档，不是几何真值。
2. FAIL 先判「事实读错」还是「夹具写死」：前者改代码，后者单独提案更新夹具；不为过门禁改产品语义。
3. golden 只证明现有行为未破坏；合法行为变化须重生成 golden 并跑全门禁。`gzip_is_deterministic` 等零区分断言已删，x27/负零/missing padstack 等修复锁保留。
4. `tests/samples_manifest.json` 是唯一注册表，primary 为 `beaglebone_ai`；am3352 证据已移除，archive 测试不参与 `--verify`。

## 性能与火绒 SOP

```bash
export CARGO_TARGET_DIR=<与 build.sh 一致的 target 目录>
cargo run --manifest-path Cargo.toml --example profile -- <board.brd> 5
cargo run --manifest-path Cargo.toml --example probe_memory -- <board.brd>
cargo build --manifest-path Cargo.toml --timings
```

`profile.rs`（时间）/`probe_memory.rs`（峰值堆）是唯二基线；`--features timing` 提供内部分阶段计时。不引入 `sccache`、自定义 linker 或改 `[profile.release]`（须先验证火绒信任区并做运行时回归）。

`Failed to clean up ... / os error 5` 是火绒锁文件，**不是 target 缓存损坏**。先看 `cargo check 2>&1` 全文，区分 `os error 5` 与真实 `error[E...]`；确认项目目录、`%TEMP%/silkbom-work`、`~/.cargo`、`~/.rustup`、`%TEMP%` 在信任区；需清缓存时直接删 `$CARGO_TARGET_DIR`，后台重编并检查 `cargo/rustc` 进程是否仍在变化。

## 提交前

- 日常 `bash build.sh --quick`；换机先 `bash dev/scripts/setup_test_env.sh` + `bash build.sh --env`；改模板/构建脚本/GUI 后按提示 `--compile` / `--build-gui`，再跑 `--verify`（验证 HTML 自动生成，GUI 测试随默认链运行）。只跑 GUI 测试用 `bash build.sh --verify gui`。
- 新行为补门禁；断言能失败；不写用户样本路径、内部位号或硬编码 PASS 数。规范细则见 [DEVELOPMENT.md](DEVELOPMENT.md)。
