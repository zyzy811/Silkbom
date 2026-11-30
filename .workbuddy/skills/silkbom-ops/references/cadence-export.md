# Cadence 无界面导出

仅 17.2 是官方 oracle 基线；17.4+ 在当前 17.2 环境报 `SPMHOD-29` 且 exportJson 0 字节，16.4 按 ADR-003 拒绝。扩展版本需校准 magic/偏移、目标版本实测、oracle 分目录。路径用环境变量或仓库相对路径；Git Bash 调 exe 用绝对路径，仅改 PATH 会 RC=127。

## exportJson（几何真值）

必须用带 `nograph` 补丁的 Skill；外部重建的 `exportJson.il`（源 <https://github.com/juulsA/exportJson>）是未补丁副本。`export.scr`：

```skill
set noconfirm
skill errset( load( "<patched-skill-root>/jsonDecode.il" ) t )
skill errset( load( "<patched-skill-root>/exportJson.il" ) t )
skill exportJson()
exit
```

```powershell
& "$env:CDSROOT/tools/bin/allegro.exe" -s $scr -nograph $brd
```

- 无参 `exportJson()`，不传 `?config`；通常不需 `-product`，仅 `No licenses available` 且 exit 2 时补 `-product Allegro_performance`（`Allegro_PCB` 非法）。
- 用绝对路径 + `-p <工作目录>`，不在 bat 里拼复杂引号；`Popen + communicate(timeout=120)` 管进程，超时 kill 并清理残留。
- 配置键用复数 `textsAsSvgPaths`/`exportInnerLayers`；`lineWidth="design"` 用设计原值，数字是缺值兜底。`variants.lst` 存在时按变体导出，DNP 在 `extra_fields.DNP`，无位号元件不进 IBOM。
- 中文路径返回 GBK 八进制转义：先八进制还原字节再 GBK 解码，回传反向编码。
- 成功判据：产物存在、bbox/silk 合理、无残留进程、无 JS 错误。输出 raw mil **直接 `silkbom_cli render`**，不跑 mil→mm 适配。

## extracta（明文 ASCII）

无 GUI/Skill；适合 PLACE_BOUND bbox、COMP_VALUE、图层化丝印/装配。

```text
extracta <board.brd> <cmdfile.txt> <out1> ... <outN>
```

输出文件数必须等于视图数，否则 `ERROR(SPMHDX-21)`；`view4.txt` 的 `REFDES`/`COMP_VALUE`/`CLASS`/`SUBCLASS`/`PLACE_BOUND_TOP|BOTTOM` 是 bbox oracle 依据；表头 `0.001!mils!` 表示 mil，`S!...` 与首行字段同序；用 `extracta -version` 实测，不采信博客示例。

## 停止条件

证据缺失且结论依赖它 → 停止，不用模型记忆补造；license 过期/无权限 → 报告 unavailable，不改环境变量绕过；需改样本或证据 JSON → 询问用户。
