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

改 `assets/ibom/*` 后必须 `bash build.sh --compile` 重建同步 release，再运行 `dev/scripts/gen_verify_html.sh`，否则前端回归仍读旧内嵌模板。

## 提交要求

- 一次提交只做一件事；信息用 `feat:`/`fix:`/`refactor:`/`docs:`/`test:` 前缀。
- 新行为必须有可证伪门禁；门禁只证伪事实错误，不定义产品功能。分类见 [VERIFY.md](docs/VERIFY.md)，规范见 [DEVELOPMENT.md](docs/DEVELOPMENT.md)。
- 不在代码/当前文档写用户样本路径、公司内部位号或硬编码 PASS 数。
- 新样本同步 manifest、golden 与 official 证据；历史材料不进入本仓库，不留根目录。
- 文档新增/改名同步 `docs/INDEX.md` 和 `README.md`；当日工作日志随改动一并提交，工作区不留未提交日志。

当前裁决只看 [PRODUCT_POSITIONING.md](docs/PRODUCT_POSITIONING.md)；本仓库只保留当前口径，不收录历史过程稿。
