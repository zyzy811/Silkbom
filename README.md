# Silkbom

把 Cadence Allegro `.brd` 转成单文件交互式 BOM。运行时只需 Rust 二进制，不需要 Cadence。GPL-3.0，本地开发中。

产物：`silkbom.exe` = GUI（默认桌面入口），`silkbom_cli.exe` = CLI（脚本/批处理端口）。

## 快速开始

```bash
bash build.sh --compile                          # 编译 CLI 并同步 dist/
silkbom_cli preview path/to/board.brd out.html   # 纯 BRD → HTML（交付路径）
silkbom_cli parse   path/to/board.brd board_ir.json
silkbom_cli project board_ir.json out.ibom.json
silkbom_cli render  out.ibom.json out.html
```

`parse`/`preview` 按扩展名识别输入，`project`/`render` 格式中立。官方 exportJson 的 raw mil JSON 可直接 `render`，不跑 mil→mm 适配。拖放 `.brd` 到 CLI 会在同目录生成 `<stem>_<8 位稳定 hex>.html` 并等待回车；GUI 覆盖预检与写入走同一命名模块。

## 边界

- 支持 17.2 / 17.4 / 17.5；未知版本显性拒绝，仅 17.2 为官方 oracle 基线。
- 核心链 `BRD → Scanner/ObjectTable → FieldReader → BoardIR 1.0.0（整数 nm）→ mapper → IbomDoc → HTML`；IR 忠实，IBOM 只投影。
- official `exportJson`/`extracta` 是几何真值；C++/Python/upstream 只作历史证据。
- 原生角 `+θ/+φ`；zone 整圆拆两段 180° 弧；无 PLACE_BOUND 时用 pad 包络。

## 构建与验证

```bash
bash build.sh --quick     # fmt + clippy + cargo test
bash build.sh --build     # 编译 + parse/project/preview 导出
bash build.sh --verify    # 全门禁（含 GUI 测试）；缺环境跳过+警告，--strict 强制失败
bash build.sh --env       # 查看环境能力表
bash build.sh --build-gui # release GUI 同步
bash build.sh --test-gui  # GUI 测试 + CLI parity（独立入口，默认 --verify 也包含）
bash build.sh --fingerprint cli  # 排查看 CLI 产物是否过期（内容指纹）
```

交付必须走 `build.sh`：裸 `cargo build --release` 不更新 `dist/`。换机先 `bash dev/scripts/setup_test_env.sh`，再 `bash build.sh --env` 看环境；构建只需 Rust，验证另需 Python + Node。细节见 [VERIFY.md](docs/VERIFY.md)。

## 目录与文档

| 路径 | 用途 |
|---|---|
| `src/` | 核心解析 + CLI（权威实现） |
| `crates/silkbom-gui/` | GUI workspace member |
| `assets/ibom/` | 外置 HTML/CSS/JS 模板 |
| `schemas/` | BoardIR 1.0.0 schema |
| `tests/` | 测试、golden、样本 manifest |
| `docs/` | 当前文档，入口 [INDEX.md](docs/INDEX.md) |
| `dev/scripts/` | 测试环境初始化与验证 HTML 生成脚本 |
| `dist/`、`data/`、`deps/`、`toolchain/` | gitignore 的产物、样本与外部依赖 |

[LICENSE](LICENSE) · [CHANGELOG.md](CHANGELOG.md) · [CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md)
