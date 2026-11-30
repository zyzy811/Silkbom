# Silkbom 项目长期约定

- 用户要求：每次 GUI 相关改动后都要重建 `silkbom.exe` 并同步到 `dist/`，方便直接打开查看效果。
  - 命令：`bash build.sh --build-gui`（cargo 不跟踪 YAML 文案内嵌变化，必要时先 `touch crates/silkbom-gui/src/{app.rs,settings.rs}` 强制重编）。
  - `dist/` 被 gitignore，exe 不入仓。
- 内置模板 CSS/JS 注释在所有 profile 统一剥离（保留 `/*!`）；源码与 `--template-dir` 外置模板保留原注释，`ibom.html` 的 `<!-- -->` 不剥离。
- 产品版本单一真值：workspace `[workspace.package] version`；root/GUI crate 都 `version.workspace = true`。运行时统一用 `silkbom::version::VERSION`，不读取 exe VERSIONINFO；CLI `--version` 与两个 exe 资源同源。
