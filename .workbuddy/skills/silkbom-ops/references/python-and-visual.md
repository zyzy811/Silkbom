# 前端验证

## 两个 Python 不可互换

- 数据门禁：`PY_DATA` 指向仓内 venv（或显式解释器），需 `jsonschema`，跑 schema/exportJson/oracle/多样本。
- UI 门禁：`PY_UI` 指向带 Playwright 的解释器，跑前端行为回归。
- 两者不可互换；`bash dev/scripts/setup_test_env.sh` 只负责数据 venv 与 npm 依赖，UI 依赖需单独安装 `requirements-ui.txt`。

## 当前标准产物

`bash dev/scripts/gen_verify_html.sh` 输出到 `dist/verify/`，当前只有两条 silkbom HTML：

| 文件 | source | renderer | 角色 |
|---|---|---|---|
| `beaglebone_ai__default__preview__brd__silkbom.html` | brd | preview | 纯 BRD 基线，带 `padnumbersGz` |
| `beaglebone_ai__default__render__official__silkbom.html` | official | render | 官方 JSON 走 Rust，`padnumbers=null` |

不再生成上游/python 对照产物；Rust 链用 gzip+base64 的 pcbdata。模板改动必须先 `bash build.sh --compile` 重建 release，再生成 HTML。

## 前端行为回归

```bash
bash build.sh --verify ui
# 或单独跑：
PY_UI=<带 playwright 的 python> BOARD=beaglebone_ai \
  python tests/python/test_html_frontend_regression.py
```

回归锁定数据流、图层显隐、颜色分桶、作用域存储、三态分组与跨路径一致性；静态视觉 token 不进主回归。若需要人工截图，`device_scale_factor=1`、等待 ≥1200ms、截取合成 canvas，不用元素截图；裸 canvas 黑色是挖空透明区，浅青底是 CSS 层叠。
