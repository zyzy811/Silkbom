# Silkbom 项目长期约定

- 用户要求：每次 GUI 相关改动后都要重建 `silkbom.exe` 并同步到 `dist/`，方便直接打开查看效果。
  - 命令：`bash build.sh --build-gui`（cargo 不跟踪 YAML 文案内嵌变化，必要时先 `touch crates/silkbom-gui/src/{app.rs,settings.rs}` 强制重编）。
  - `dist/` 被 gitignore，exe 不入仓。
