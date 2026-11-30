# HTML 模板与前端

## 结构与注入

模板在 `assets/ibom/`，清单 `template.json`（schema 1）。`Template::render_with()` 单次扫描占位符：`///CONFIG///`、`///PCBDATA///`、`///PADNUMBERS///` 运行时注入，其余走 `files`/`optional_files`。内置模板是编译期快照，`--template-dir` 走磁盘热替换；**改模板必须重建 release**。内置模板由 `build.rs` 在所有 profile 统一剥离 CSS/JS 注释（保留 `/*!`），源码/`--template-dir` 外置模板保留原注释；`builtin_snapshot_matches_disk_assets` 按剥离口径比对，`verify/1-js-strip` 用 acorn 校验等价性。

模块：`ibom.html`、`ibom.css`、`pure.js`、`namespace.js`、`render.js`、`util.js`、`table-util.js`，以及同一 IIFE 的四个物理分片 `ibom-state/core/ui/entry.js`（在 HTML 中紧邻注入，共享闭包）。`pure.js` 只放无 DOM/副作用的纯状态变换，运行时与 `tests/js/unit/*.js` 共用；`tests/python/check_ibom_split.py` 锁定分片拼接逐字节一致，合法行为变化需确认后 `--refresh` 更新基线。分栏由 fork 自实现，不加载 `split.js`。

**交付 HTML 必须用 `silkbom_cli preview <brd>`**：只有内存直通带 `padnumbersGz`；`render <ibom.json>` 注入 `padnumbers=null`，焊盘无引脚号（official exportJson 本身也无该字段）。

## 配置字段契约

`///CONFIG///` 注入的 `var config = {...}` 共 39 字段，取自内置 fork 模板的默认设置面（`util.js` `initDefaults` / `namespace.js` state）。浏览器 `storage` 优先，config 仅提供缺省值：焊接勾选、列顺序、隐藏列、网络配色与自定义颜色属于运行时状态，由 `storage` 持有，不进 config。主题与语言为三态：`theme`=`system|light|dark`、`language`=`system|zh-CN|en`，`system` 分别跟随系统与浏览器语言；设置抽屉用 Segmented（主题 `#themeSeg`、语言 `#languageSeg`、高亮第一引脚），顶栏快捷按钮保留；所有 Segmented 共用 `ibom.css` 的全局基样式（32px 组高、1px 容器边框 + 28px 按钮 + 滑动 thumb），上下文类只保留布局差异；深浅色选中态都保持可辨，已选中项悬停时底色加深一档。主题与语言行用 `div.ant-form-item` 而非 `label`，避免 `<label>` 把悬停联动到组内首个按钮、造成同时点亮两项。Switch / Radio / Checkbox 的原生 input 隐藏层与 16px 选择盒也抽为全局基样式，预设配色折叠头共用一份透明头基样式，避免同类控件各写一套。带滑块的四行（位号 / 规格 / 引脚比例、板图旋转）统一两行：标题一行、滑块与数值及色块 / 开关一行。顶栏「画布显示层」文案改为「PCB布局」。设置抽屉「关于」里的 `Silkbom v1.0` 徽章链接到 `https://github.com/zyzy811/Silkbom`。`storage` 只保留 `theme`/`language` 两个三态键，旧 `followSystemTheme`/`followSystemLanguage` 键已废弃。上游的 `dark_mode`/`custom_metadata` 已移除，未知字段按 `deny_unknown_fields` 拒绝。`ibom_version` 走 `pcbdata.ibom_version` 注入，不是 `var config` 的用户设置面（字段仍保留在配置 JSON 中供 CLI 覆盖）。

## 渲染与交互契约

- 渲染调度唯一入口 `IBOM.render.requestRender(scope, level)`（合帧）/`renderNow`（同步落地）；scope=`front|back|all`，level=`highlight<full<size`。主题色初始化时快照为 JS 表，画布/色块不读 CSS 变量。Path2D/measureText 缓存；`Drawing::Text.width` 用 `char_width`。
- 配色：一套 CSS、浅 `:root` 与深 `.dark.topmostdiv` 两套 `--pcb-*` 变量，一个 `.dark` 开关；板图色随页面主题走。选中＝珊瑚淡填充 + 5px 轮廓 + 四角柄，勾选＝10% 中性填充 + 虚线 + 左上三角；网络高亮压暗其余，无动效。钻孔/过孔轮廓分别用 `--pcb-hole-edge`/`--pcb-via-hole`；`textStroke` 默认关闭，只作用于 BOM 文字。
- BOM 定位：`centerOnFootprints(refs)` / `centerOnNet(net)` 把并集 bbox 转屏幕轴 AABB，按短边 60% 算 zoom（1～4），只改 transform；net 取焊盘+走线+铜皮。点击立即定位，hover 180ms 才定位；开关 `autoLocateOnRowClick` 默认开，与准星按钮/设置共用。精确位号模式只过滤，不自动定位或高亮。
- BOM 虚拟窗口：全量行留在 `#bombody`，视口外 `display:none`；spacer 是两个独立 `tbody`。行高实测前缀和 + `computeVirtualWindow` 二分，scroll 用 rAF 合帧且只写差集；所有模式启用，过滤时按命中序列另建窗口。空状态唯一入口 `updateBomEmptyState(visibleCount)`，`#bomempty` 在表格上方。
- 过滤：默认模糊匹配位号+可见字段（支持 `位号:`/`规格:`/`封装:`），组内命中即保留；位号列始终 3 行截断（`+N` 浮层），数量列 `m/n`。`#exact-ref-btn` 切精确位号（忽略大小写），切时清旧查询、偏好只写 `storage`。装配筛选与文本查找 AND；网络高亮走 `renderNetCell`，关键词用原始 `reflookup`。
- 热点：`scanPointer` 按层建均匀网格粗筛（板框跨度/64），悬停/左右键共用，精确判定仍走原谓词；`setHitScanMode(false)` 可切回全量扫描，98 点 × 2 层结果须一致。`initUtils` 用 Map 建字段/位号反查；`footprintIndexToRefs` 建表时生成。
- 其他：工具栏 `.ant-input-wrapper` 140–320px、`.settings-select-wrapper` 96–180px 弹性收缩；设置抽屉点遮罩/ESC 关闭，焦点返回触发按钮；复制反馈 `flashCopyFeedback` 成功 1.8s 后还原；i18n `col_name` 永远传英文 canonical。

## 回归边界

`tests/python/test_html_frontend_regression.py` 是唯一行为级前端回归，只覆盖会静默回归的数据流/互斥语义/热区分工/跨路径一致/关键交互；纯视觉 token 与一次性 DOM 调整留证据/归档。`tests/js/unit/*.js` 补 DOM 回归覆盖不到的值解析、颜色、几何、列宽与二分边界。不做 Worker/WebGL/离屏 canvas。
