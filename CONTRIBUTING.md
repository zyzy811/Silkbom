# 贡献指南

## 环境

- Rust 稳定版；验证另需 Python 3（数据门禁 `jsonschema`、UI 门禁 `playwright`）与 Node（JS 单测）。不需要 Cadence、C++ 或 Boost；Cadence 只用于生成 official 证据。
- 换机先跑 `bash dev/scripts/setup_test_env.sh`，再用 `bash build.sh --env` 确认六组环境。
- 样本在 gitignore 的 `data/samples/`，注册与 SHA-256 见 `tests/samples_manifest.json`。

## 本地流程

```bash
bash build.sh --quick     # 日常：fmt + clippy + cargo test
bash build.sh --compile   # 编译 release 二进制
bash build.sh --build     # 产出交付 HTML
bash build.sh --verify    # 提交前全量验证；缺环境跳过+警告，CI 加 --strict
```

`--verify` 用内容指纹（`dist/.freshness/`）判断产物是否过期：只改 GUI 不会误报 CLI stale，`touch` 也不会造成假过期；真实内容变化必须重新 `--compile` / `--build-gui`。改 `assets/ibom/*` 后跑 `--compile` + `--verify` 即可，`--verify` 会自动重新生成验证 HTML，不必手动调用 `gen_verify_html.sh`。GUI 文案/图标是构建期输入，cargo 会自动重编，无需 touch 源码。GUI 测试已并入默认 `--verify`（`gui` 组，自建 debug CLI 做 parity），也可单独跑 `bash build.sh --verify gui`。需要排查指纹时用 `bash build.sh --fingerprint cli|gui`；彻底重编用 `BUILD_FRESH=1 bash build.sh --compile`。

## 提交要求

- 一次提交只做一件事；信息用 `feat:`/`fix:`/`refactor:`/`docs:`/`test:` 前缀。
- 新行为必须有可证伪门禁；门禁只证伪事实错误，不定义产品功能。分类见 [VERIFY.md](docs/VERIFY.md)，规范见 [DEVELOPMENT.md](docs/DEVELOPMENT.md)。
- 不在代码/当前文档写用户样本路径、公司内部位号或硬编码 PASS 数。
- 新样本同步 manifest、golden 与 official 证据；历史材料不进入本仓库，不留根目录。
- 文档新增/改名同步 `docs/INDEX.md` 和 `README.md`；当日工作日志随改动一并提交，工作区不留未提交日志。

当前裁决只看 [PRODUCT_POSITIONING.md](docs/PRODUCT_POSITIONING.md)；本仓库只保留当前口径，不收录历史过程稿。
