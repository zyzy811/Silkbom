# 模板来源与上游边界

> `assets/ibom/` 是 Silkbom 自带模板，随 Rust 分发。本文记录其来源与许可证边界；无需本地上游副本。

## 来源

| 用途 | 公开仓库 |
|---|---|
| 前端模板 / IBOM JSON 契约 | <https://github.com/openscopeproject/InteractiveHtmlBom> |
| UI 组件参考 | <https://github.com/ant-design/ant-design> |
| Allegro SKILL 导出（几何真值契约） | <https://github.com/juulsA/exportJson> |
| 字型数据原始出处 | <https://github.com/KiCad/kicad-source-mirror> |

本模板在 IBOM JSON 契约与基础交互上对齐 InteractiveHtmlBom；中文表头、命名空间化 `window.IBOM.*`、`Set` 高亮/过滤、gzip + `DecompressionStream` 解压为 Silkbom 自有实现。上游只作契约参考，不复制源码、不反向修改。

## 边界

- 只改 `assets/ibom/` 与 Rust 产品代码；外部 GitHub 仓库只读。
- 上游升级时对照公开仓库的变更，按 bug 修复 / 新功能 / 冲突三类人工裁决，不做自动 merge。
- 改动模板后重建 release 并跑 `bash build.sh --verify ui`；上游版本与许可证见 `NOTICE`。
