# 依赖配置与环境检查

`check_environment.py` 只读：不安装、不登录、不改配置、不输出凭据值。`diagnose` 不依赖外部工具，不需要检查器；其余能力缺哪项只降级哪项，不宣布整个技能不可用。

| 能力 | 依赖 | 检查 |
|---|---|---|
| `visual_verify` | UI Python + Playwright | 能导入 `playwright` |
| `cadence_export` | Cadence 17.2 + license | `%CDSROOT%` 下有 `allegro.exe`/`extracta.exe`，license 变量非空 |
| `rust_generate` | Rust + release CLI | 能定位 `silkbom_cli.exe` |

```bash
python .workbuddy/skills/silkbom-ops/scripts/check_environment.py --capability <name>
bash dev/scripts/setup_test_env.sh   # 仓内验证环境：数据 venv + npm 依赖
bash build.sh --env                  # 六组门禁能力表
```

`ready` 直接执行；`partial` 标注降级；`needs_setup` 只列缺失项；`unavailable` 按下表处理。

| 能力 | 失败 | 降级 | 停止条件 |
|---|---|---|---|
| `cadence_export` | 无工具/license | 用已有冻结证据，不导出 | 结论依赖缺失证据 |
| `rust_generate` | 二进制缺失/构建失败 | 只给命令，不宣称已生成 | 用户要求正式产物且无替代 |
| `visual_verify` | 无 Playwright | 跳过页面回归，只做静态 JSON 检查 | 结论依赖真实渲染行为 |

配置要点：数据门禁用 `requirements-test.txt` 建仓内 venv；UI 门禁用 `requirements-ui.txt` 在 `PY_UI` 指向的解释器安装，两者不互换。`CDSROOT` 指向 17.2 根，`CDS_LIC_FILE` 只显示「已配置/未配置」，不打印值；target 按 `CARGO_TARGET_DIR → cargo metadata → target` 解析，常见重定向 `%TEMP%/silkbom-work/target`。构建失败先看全文，`os error 5` 是火绒锁文件，不是缓存损坏。

最小权限：不保存 license、Token、账号或 Cookie；导出超时清理残留进程；不提权、不关闭安全软件；用户拒绝配置时按矩阵降级。
