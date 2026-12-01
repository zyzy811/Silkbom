/* window.IBOM 唯一入口：聚合 i18n/storage/state/events/render/bom/table/util；
 * 模块间经事件总线解耦，不保留全局别名。 */

window.IBOM = window.IBOM || {};

/* ---- log：统一前缀的控制台日志 ----
 * 只在生命周期节点与失败路径输出，渲染/拖拽/滚轮等热路径保持静默。
 * debug 默认关闭，可用 ?debug 或 localStorage `silkbomDebug=1` 打开。 */
window.IBOM.log = (function () {
  var PREFIX = "[Silkbom]";
  var enabled = false;
  try {
    enabled = /[?&]debug\b/.test(location.search) ||
      window.localStorage.getItem("silkbomDebug") === "1";
  } catch (e) { /* 隐私模式下 localStorage 不可读，保持默认关闭 */ }

  function emit(level, args) {
    var fn = console[level] || console.log;
    fn.apply(console, [PREFIX].concat(Array.prototype.slice.call(args)));
  }
  return {
    debug: function () { if (enabled) emit("debug", arguments); },
    info: function () { emit("info", arguments); },
    warn: function () { emit("warn", arguments); },
    error: function () { emit("error", arguments); },
    get debugEnabled() { return enabled; }
  };
})();

/* i18n：BOM 字段与设置面板文案；切语言即时刷新标记节点并重绘 BOM 表。 */
window.IBOM.i18n = (function () {
  var LANGUAGES = {
    "zh-CN": {
      ui: {
        "menu.group.layers": "图层与颜色",
        "menu.group.labels": "元件文字",
        "menu.group.rotation": "板图旋转",
        "menu.group.interact": "交互行为",
        "menu.group.data": "BOM 数据",
        "menu.group.about": "关于",
        "menu.group.appearance": "外观和语言",
        "menu.scope.user": "通",
        "menu.scope.board": "板",
        "menu.colorTheme": "主题",
        "menu.theme.system": "跟随系统",
        "menu.theme.light": "浅色",
        "menu.theme.dark": "深色",
        "menu.language": "语言",
        "menu.language.system": "跟随系统",
        "menu.language.zh_cn": "简体中文",
        "menu.language.en": "English",
        "menu.settings": "设置",
        "menu.groupedOnly": "合并BOM",
        "menu.toggleTheme": "切换深色/浅色主题",
        "menu.openSource": "查看源码",
        "menu.toggleLanguage": "切换语言",
        "menu.fitWindow": "适应窗口",
        "menu.marqueeFit": "缩放到框选区域",
        "menu.ctxNet": "网络",
        "menu.ctxNoNet": "<无网络>",
        "menu.ctxNoNetTitle": "无网络",
        "menu.ctxNpthTitle": "机械孔",
        "menu.ctxNpthDrill": "孔径",
        "menu.ctxNoElectricalNet": "无电气网络",
        "menu.ctxPads": "焊盘",
        "menu.ctxTracks": "走线",
        "menu.ctxPadHit": "命中焊盘",
        "menu.ctxChangeColor": "更改颜色",
        "menu.ctxResetColor": "恢复默认颜色",
        "menu.colorHint": "点击选色，可调不透明度",
        "menu.colorResetHint": "右键恢复默认色",
        "menu.colorThemeScope": "浅色/深色分别保存",
        "menu.pcbEdge": "板框",
        "menu.padHole": "钻孔",
        "menu.holeEdge": "钻孔轮廓",
        "menu.holeEdgeHint": "机械孔落在画布背景上时的细轮廓；填充色不变",
        "menu.viaHole": "过孔",
        "menu.fabricationOutline": "装配线条",
        "menu.fabricationOutlineHint": "描边线条：线段、弧、圆、矩形等",
        "menu.fabricationText": "装配位号",
        "menu.fabricationTextHint": "装配层印出的位号文字",
        "menu.fabricationGraphics": "装配实心图形",
        "menu.fabricationGraphicsHint": "填充多边形；未填充时显示轮廓",
        "menu.silkOutline": "丝印线条",
        "menu.silkOutlineHint": "描边线条：线段、弧、圆、矩形等",
        "menu.group.highlightColors": "高亮颜色",
        "menu.group.basicShapes": "基础层",
        "menu.tree.highlight": "高亮",
        "menu.pin1Outline": "引脚高亮",
        "menu.colorEnabled": "启用该颜色覆盖",
        "menu.padHighlight": "焊盘高亮",
        "menu.trackHighlight": "走线高亮",
        "menu.zoneHighlight": "铜皮高亮",
        "menu.markColor": "标记颜色",
        "menu.componentHighlight": "元件高亮",
        "menu.ctxCopyNet": "复制网络名",
        "menu.colorTitle": "颜色选择器",
        "menu.colorSV": "饱和度与明度",
        "menu.colorHue": "色相",
        "menu.colorAlpha": "不透明度",
        "menu.colorValue": "数值",
        "menu.colorFormat": "颜色格式",
        "menu.colorHex": "十六进制颜色",
        "menu.colorPresets": "预设配色",
        "menu.colorPresetCool": "冷调 · 蓝紫",
        "menu.colorPresetWarm": "暖调 · 橙红",
        "menu.colorPresetNature": "自然 · 绿青",
        "menu.colorPresetAnt": "Ant 主色阶",
        "menu.colorCancel": "取消",
        "menu.colorConfirm": "确定",
        "menu.colorRed": "红色",
        "menu.colorGreen": "绿色",
        "menu.colorBlue": "蓝色",
        "menu.colorSaturation": "饱和度",
        "menu.colorBrightness": "明度",
        "menu.ctxCopyInfo": "复制信息",
        "menu.ctxGroup": "元件组",
        "menu.ctxRef": "位号",
        "menu.ctxRefs": "位号",
        "menu.ctxValue": "规格",
        "menu.ctxFootprint": "封装",
        "menu.ctxQuantity": "数量",
        "menu.ctxCheckTo": "更多…",
        "menu.ctxPrimary": "标记列",
        "menu.ctxSelectAll": "全选",
        "menu.ctxUnselectAll": "取消全选",
        "menu.fullscreen": "全屏",
        "menu.fabrication": "装配层",
        "menu.silkscreen": "丝印层",
        "menu.silkText": "丝印位号",
        "menu.silkGraphics": "丝印实心图形",
        "menu.silkTextHint": "丝印层印出的位号文字",
        "menu.silkGraphicsHint": "填充多边形；未填充时显示轮廓",
        "menu.references": "位号",
        "menu.values": "规格",
        "menu.padNumbers": "焊盘号",
        "menu.textStroke": "文字描边",
        "menu.textStrokeHint": "位号、规格的画布色描边；不含装配位号与引脚号",
        "menu.tracks": "走线",
        "menu.zones": "铜皮",
        "menu.pads": "焊盘",
        "menu.dnpOutline": "DNP 外框",
        "menu.highlightRowClick": "点击高亮元件",
        "menu.highlightRowHover": "悬停高亮元件",
        "menu.highlightRowClickHint": "当前：点击高亮。点一下 BOM 行才高亮元件。点击切换为悬停高亮。",
        "menu.highlightRowHoverHint": "当前：悬停高亮。鼠标停在 BOM 行上就高亮。点击切换为点击高亮。",
        "menu.autoLocateOnRowClick": "定位到元件 / 网络",
        "menu.autoLocateOnRowClickHint": "行高亮时把元件或网络移到画布中心并缩放；悬停需停留片刻",
        "menu.autoLocateOnHint": "当前：自动定位开。高亮后把元件或网络移到画布中心并缩放。点击关闭。",
        "menu.autoLocateOffHint": "当前：自动定位关。高亮后不移动画布。点击开启。",
        "menu.redrawOnDrag": "拖动时连续重绘",
        "menu.highlightPin1": "高亮第一引脚",
        "menu.pin1.none": "不高亮",
        "menu.pin1.all": "始终高亮",
        "menu.pin1.selected": "选中时高亮",
        "menu.rotation": "板图旋转",
        "menu.labelRatio": "大小",
        "menu.labelAlpha": "文字不透明度",
        "menu.offsetBackRotation": "背面补偿旋转",
        "menu.bomCheckboxes": "BOM 勾选列",
        "menu.markWhenChecked": "勾选后标记为",
        "menu.checkboxColumnsEdit": "编辑",
        "menu.checkboxColumnsEditHint": "编辑勾选列与标记列",
        "menu.checkboxColumnsTitle": "编辑 BOM 勾选列",
        "menu.checkboxColumnsHint": "每行一列；↑↓ 调序，点单选框设为标记列，再点取消",
        "menu.checkboxColumnsAdd": "新增列",
        "menu.checkboxColumnsMarkShort": "标记",
        "menu.checkboxColumnsPreview": "列串预览",
        "menu.checkboxColumnsNone": "未设置",
        "menu.checkboxColumnsErrEmpty": "列名不能为空",
        "menu.checkboxColumnsErrComma": "列名不能包含逗号",
        "menu.checkboxColumnsErrDup": "列名不能重复（忽略大小写）",
        "menu.none": "无",
        "menu.generatedBy": "由",
        "menu.generatedSuffix": "生成",
        "menu.aboutUpstream": "基于上游 InteractiveHtmlBom 的修改版",
        "menu.aboutSelf": "Silkbom 改造版本",
        "menu.aboutSelfRepo": "打开 Silkbom GitHub 仓库",
        "menu.aboutReference": "界面样式参考 Ant Design",
        "menu.close": "关闭",
        "menu.helpTitle": "鼠标和键盘帮助",
        "menu.titleOnlyFront": "仅顶层",
        "menu.titleBoth": "顶层+底层",
        "menu.titleOnlyBack": "仅底层",
        "menu.front": "顶层",
        "menu.both": "全部",
        "menu.back": "底层",
        "menu.titleBomOnly": "仅 BOM",
        "menu.titleBomCanvas": "BOM + PCB",
        "menu.titleCanvasOnly": "仅 PCB",
        "menu.titleDirLR": "左右排布",
        "menu.titleDirTB": "上下排布",
        "menu.pageTitle": "交互式 BOM",
        "menu.titleGrouped": "合并BOM",
        "menu.titleUngrouped": "展开BOM",
        "menu.titleNetlist": "网表",
        "menu.stats.title": "板图统计",
        "menu.stats.front": "正面",
        "menu.stats.back": "背面",
        "menu.stats.total": "总计",
        "menu.stats.components": "元件数",
        "menu.stats.groups": "分组数",
        "menu.stats.smd": "SMD 焊盘",
        "menu.stats.th": "插件焊盘",
        "menu.stats.checked": "勾选统计",
        "menu.save.image": "保存板图",
        "menu.save.width": "宽度",
        "menu.save.height": "高度",
        "menu.save.transparent": "透明背景",
        "menu.save.settings": "设置与勾选",
        "menu.save.export": "导出",
        "menu.save.import": "导入",
        "menu.save.reset": "重置本板",
        "menu.settings.resetTitle": "恢复默认设置",
        "menu.settings.resetBoard": "本板",
        "menu.settings.resetBoardHint": "仅清除当前板卡数据",
        "menu.settings.resetBoardConfirm": "将清除当前板卡的勾选状态、BOM 列定义、网络配色与板图旋转；通用偏好和其他板卡不受影响。\n\n确定要继续吗？",
        "menu.settings.resetUser": "通用",
        "menu.settings.resetUserHint": "仅清除跨板通用偏好",
        "menu.settings.resetUserConfirm": "将清除全部通用偏好（主题、语言、图层与颜色、元件文字、布局与交互）；板卡勾选和网络配色不受影响。\n\n确定要继续吗？",
        "menu.settings.resetAll": "全部",
        "menu.settings.resetAllHint": "清除当前板卡数据与跨板偏好",
        "menu.settings.resetAllConfirm": "将清除当前板卡的所有设置以及全部通用偏好；其他板卡不受影响。\n\n确定要继续吗？",
        "menu.save.exportBom": "导出 BOM 表为",
        "menu.save.resetConfirm": "此操作只重置本板的勾选状态和其它板级设置；通用偏好会保留。\n\n确定要继续吗？",
        "menu.save.importMetadataMismatch": "配置文件元数据与当前元数据不匹配。\n\n页面元数据：\n{page}\n\n配置文件元数据：\n{file}\n\n确定仍要导入设置吗？",
        "menu.refLookup": "搜索位号、规格、封装",
        "menu.exactRefTitle": "精确位号匹配（输入完整位号）",
        "menu.exactRefHint": "当前：精确匹配。输入完整位号才命中，如 U16。点击切换为模糊搜索。",
        "menu.fuzzyRefHint": "当前：模糊搜索。可搜位号、规格、封装片段，如 opa。点击切换为精确匹配。",
        "menu.refLookupExactPlaceholder": "输入完整位号，如 C181",
        "menu.assemblyFilter": "装配类型",
        "menu.assemblyAll": "全选",
        "menu.empty": "暂无数据",
        "menu.loading": "加载中",
        "menu.revisionLabel": "版本",
        "menu.variantLabel": "变体",
        "menu.groupSelectsFiltered": "仅勾选搜索结果",
        "menu.groupSelectsFilteredHint": "勾选仅作用于搜索结果；无搜索时作用于整组",
        "menu.copyTitle": "复制 BOM 表到剪贴板",
        "menu.copied": "已复制",
        "menu.copyFailed": "复制失败，请手动复制",
        "menu.refsPopupTitle": "全部位号",
        "menu.refsPopupSelectAll": "全选",
        "menu.refsPopupSelectNone": "清空",
        "menu.refsPopupCopy": "复制",
        "menu.refsPopupClose": "关闭",
        "menu.colVisibility": "列显隐",
        "menu.colShowAll": "全部显示",
        "menu.colHideAll": "全部隐藏",
        "menu.moreRefsBadge": "另有 {n} 个位号，双击查看",
        "menu.shaHint": "源文件 sha256 前 16 位（缓存目录 {sha}）",
        "menu.decompressError": "无法解压 PCB 数据：请使用最新版 Edge / Chrome / Firefox 打开，或重新导出。"
      },
      "checkboxes": "勾选",
      "References": "位号",
      "Value": "规格",
      "Footprint": "封装",
      "Quantity": "数量",
      "Assembly": "装配类型",
      "Manufacturer": "制造商",
      "MPN": "制造商编号",
      "PartNo": "料号",
      "Description": "描述",
      "Library": "库",
      "Sheet": "原理图页",
      "Pin Count": "引脚数",
      "Tolerance": "公差",
      "Voltage": "电压",
      "Power": "功率",
      "Tempco": "温度系数",
      "Ratio": "比值",
      "Color": "颜色",
      "Net": "网络名"
    },
    // English uses the original exportJson field names as the translation.
    "en": {
      ui: {
        "menu.group.layers": "Layers & colors",
        "menu.group.labels": "Component text",
        "menu.group.rotation": "Board rotation",
        "menu.group.interact": "Interaction",
        "menu.group.data": "BOM data",
        "menu.group.about": "About",
        "menu.group.appearance": "Appearance & language",
        "menu.scope.user": "U",
        "menu.scope.board": "B",
        "menu.colorTheme": "Theme",
        "menu.theme.system": "System",
        "menu.theme.light": "Light",
        "menu.theme.dark": "Dark",
        "menu.language": "Language",
        "menu.language.system": "System",
        "menu.language.zh_cn": "简体中文",
        "menu.language.en": "English",
        "menu.settings": "Settings",
        "menu.groupedOnly": "Merge BOM",
        "menu.toggleTheme": "Toggle dark/light theme",
        "menu.openSource": "View source",
        "menu.toggleLanguage": "Toggle language",
        "menu.fitWindow": "Fit to window",
        "menu.marqueeFit": "Zoom to selection",
        "menu.ctxNet": "Net",
        "menu.ctxNoNet": "<no net>",
        "menu.ctxNoNetTitle": "No net",
        "menu.ctxNpthTitle": "Mechanical hole",
        "menu.ctxNpthDrill": "Drill",
        "menu.ctxNoElectricalNet": "No electrical net",
        "menu.ctxPads": "Pads",
        "menu.ctxTracks": "Tracks",
        "menu.ctxPadHit": "pad hit",
        "menu.ctxChangeColor": "Change color",
        "menu.ctxResetColor": "Reset to default color",
        "menu.colorHint": "Click to choose a color; set opacity",
        "menu.colorResetHint": "Right-click to restore the default",
        "menu.colorThemeScope": "Light and dark colors are stored separately",
        "menu.pcbEdge": "Board outline",
        "menu.padHole": "Drill holes",
        "menu.holeEdge": "Drill hole outline",
        "menu.holeEdgeHint": "Thin outline for mechanical holes on the canvas; fill unchanged",
        "menu.viaHole": "Via holes",
        "menu.fabricationOutline": "Fabrication lines",
        "menu.fabricationOutlineHint": "Stroked lines: segments, arcs, circles, rectangles",
        "menu.fabricationText": "Fabrication refs",
        "menu.fabricationTextHint": "Reference text printed on the fabrication layer",
        "menu.fabricationGraphics": "Fabrication filled shapes",
        "menu.fabricationGraphicsHint": "Filled polygons; outlines when unfilled",
        "menu.silkOutline": "Silkscreen lines",
        "menu.silkOutlineHint": "Stroked lines: segments, arcs, circles, rectangles",
        "menu.group.highlightColors": "Highlight colors",
        "menu.group.basicShapes": "Basic layers",
        "menu.tree.highlight": "Highlights",
        "menu.pin1Outline": "Pin highlight",
        "menu.colorEnabled": "Enable this color override",
        "menu.padHighlight": "Pad highlight",
        "menu.trackHighlight": "Track highlight",
        "menu.zoneHighlight": "Zone highlight",
        "menu.markColor": "Mark color",
        "menu.componentHighlight": "Component highlight",
        "menu.ctxCopyNet": "Copy net name",
        "menu.colorTitle": "Color picker",
        "menu.colorSV": "Saturation and brightness",
        "menu.colorHue": "Hue",
        "menu.colorAlpha": "Opacity",
        "menu.colorValue": "Value",
        "menu.colorFormat": "Color format",
        "menu.colorHex": "Hex color",
        "menu.colorPresets": "Presets",
        "menu.colorPresetCool": "Cool · Blue / Violet",
        "menu.colorPresetWarm": "Warm · Orange / Red",
        "menu.colorPresetNature": "Nature · Green / Teal",
        "menu.colorPresetAnt": "Ant primary shades",
        "menu.colorCancel": "Cancel",
        "menu.colorConfirm": "OK",
        "menu.colorRed": "Red",
        "menu.colorGreen": "Green",
        "menu.colorBlue": "Blue",
        "menu.colorSaturation": "Saturation",
        "menu.colorBrightness": "Brightness",
        "menu.ctxCopyInfo": "Copy info",
        "menu.ctxGroup": "Component group",
        "menu.ctxRef": "Ref",
        "menu.ctxRefs": "Refs",
        "menu.ctxValue": "Value",
        "menu.ctxFootprint": "Footprint",
        "menu.ctxQuantity": "Qty",
        "menu.ctxCheckTo": "More…",
        "menu.ctxPrimary": "Mark column",
        "menu.ctxSelectAll": "Select all",
        "menu.ctxUnselectAll": "Deselect all",
        "menu.fullscreen": "Fullscreen",
        "menu.fabrication": "Fabrication",
        "menu.silkscreen": "Silkscreen",
        "menu.silkText": "Silk refs",
        "menu.silkGraphics": "Silk filled shapes",
        "menu.silkTextHint": "Reference text printed on the silkscreen",
        "menu.silkGraphicsHint": "Filled polygons; outlines when unfilled",
        "menu.references": "References",
        "menu.values": "Values",
        "menu.padNumbers": "Pad numbers",
        "menu.textStroke": "Text outline",
        "menu.textStrokeHint": "Canvas-color outline for BOM references and values; excludes fabrication refs and pad numbers",
        "menu.tracks": "Tracks",
        "menu.zones": "Zones",
        "menu.pads": "Pads",
        "menu.dnpOutline": "DNP outline",
        "menu.highlightRowClick": "Highlight component on click",
        "menu.highlightRowHover": "Highlight component on hover",
        "menu.highlightRowClickHint": "Current: click highlight. Click a BOM row to highlight it. Click to switch to hover highlight.",
        "menu.highlightRowHoverHint": "Current: hover highlight. Rest the pointer on a BOM row to highlight it. Click to switch to click highlight.",
        "menu.autoLocateOnRowClick": "Locate component / net",
        "menu.autoLocateOnRowClickHint": "Center and zoom the highlighted component or net; hover needs a short dwell",
        "menu.autoLocateOnHint": "Current: auto-locate on. Highlighting centers and zooms the component or net. Click to turn off.",
        "menu.autoLocateOffHint": "Current: auto-locate off. Highlighting does not move the canvas. Click to turn on.",
        "menu.redrawOnDrag": "Redraw while dragging",
        "menu.highlightPin1": "Highlight pin 1",
        "menu.pin1.none": "None",
        "menu.pin1.all": "Always",
        "menu.pin1.selected": "When selected",
        "menu.rotation": "Board rotation",
        "menu.labelRatio": "Size",
        "menu.labelAlpha": "Text opacity",
        "menu.offsetBackRotation": "Back rotation offset",
        "menu.bomCheckboxes": "BOM checkbox columns",
        "menu.markWhenChecked": "Mark when checked",
        "menu.checkboxColumnsEdit": "Edit",
        "menu.checkboxColumnsEditHint": "Edit checkbox columns and the mark column",
        "menu.checkboxColumnsTitle": "Edit BOM checkbox columns",
        "menu.checkboxColumnsHint": "One row per column; use ↑↓ to reorder, click the radio to mark (again to clear)",
        "menu.checkboxColumnsAdd": "Add column",
        "menu.checkboxColumnsMarkShort": "Mark",
        "menu.checkboxColumnsPreview": "Column list",
        "menu.checkboxColumnsNone": "Not set",
        "menu.checkboxColumnsErrEmpty": "Column name cannot be empty",
        "menu.checkboxColumnsErrComma": "Column name cannot contain a comma",
        "menu.checkboxColumnsErrDup": "Duplicate column name (case-insensitive)",
        "menu.none": "None",
        "menu.generatedBy": "Generated by",
        "menu.generatedSuffix": "",
        "menu.aboutUpstream": "Modified fork of upstream InteractiveHtmlBom",
        "menu.aboutSelf": "Silkbom modified version",
        "menu.aboutSelfRepo": "Open Silkbom GitHub repository",
        "menu.aboutReference": "UI styles referenced from Ant Design",
        "menu.close": "Close",
        "menu.helpTitle": "Mouse and keyboard help",
        "menu.titleOnlyFront": "Front only",
        "menu.titleBoth": "Both layers",
        "menu.titleOnlyBack": "Back only",
        "menu.front": "Front",
        "menu.both": "Both",
        "menu.back": "Back",
        "menu.titleBomOnly": "BOM only",
        "menu.titleBomCanvas": "BOM + PCB",
        "menu.titleCanvasOnly": "PCB only",
        "menu.titleDirLR": "Left-right",
        "menu.titleDirTB": "Top-bottom",
        "menu.pageTitle": "Interactive BOM",
        "menu.titleGrouped": "Merge BOM",
        "menu.titleUngrouped": "Expand BOM",
        "menu.titleNetlist": "Netlist",
        "menu.stats.title": "Board statistics",
        "menu.stats.front": "Front",
        "menu.stats.back": "Back",
        "menu.stats.total": "Total",
        "menu.stats.components": "Components",
        "menu.stats.groups": "Groups",
        "menu.stats.smd": "SMD pads",
        "menu.stats.th": "TH pads",
        "menu.stats.checked": "Checkbox stats",
        "menu.save.image": "Save board image",
        "menu.save.width": "Width",
        "menu.save.height": "Height",
        "menu.save.transparent": "Transparent background",
        "menu.save.settings": "Settings & checkboxes",
        "menu.save.export": "Export",
        "menu.save.import": "Import",
        "menu.save.reset": "Reset this board",
        "menu.settings.resetTitle": "Reset defaults",
        "menu.settings.resetBoard": "Board",
        "menu.settings.resetBoardHint": "Clear data for this board only",
        "menu.settings.resetBoardConfirm": "This clears this board's checkbox state, BOM columns, net colors and rotation; shared preferences and other boards are unaffected.\n\nContinue?",
        "menu.settings.resetUser": "Shared",
        "menu.settings.resetUserHint": "Clear shared preferences only",
        "menu.settings.resetUserConfirm": "This clears all shared preferences (theme, language, layers/colors, labels, layout, interaction); board checkboxes and net colors are unaffected.\n\nContinue?",
        "menu.settings.resetAll": "All",
        "menu.settings.resetAllHint": "Clear this board's data and shared preferences",
        "menu.settings.resetAllConfirm": "This clears all settings for this board and all shared preferences; other boards are unaffected.\n\nContinue?",
        "menu.save.exportBom": "Export BOM as",
        "menu.save.resetConfirm": "This resets only this board's checkbox state and board-level settings; shared preferences are kept.\n\nContinue?",
        "menu.save.importMetadataMismatch": "Settings file metadata does not match current metadata.\n\nPage metadata:\n{page}\n\nSettings file metadata:\n{file}\n\nPress OK if you would like to import settings anyway.",
        "menu.refLookup": "Search reference, value, footprint",
        "menu.exactRefTitle": "Exact reference match (full reference)",
        "menu.exactRefHint": "Current: exact match. Enter a full reference such as U16. Click to switch to fuzzy search.",
        "menu.fuzzyRefHint": "Current: fuzzy search. Matches reference, value or footprint fragments such as opa. Click to switch to exact match.",
        "menu.refLookupExactPlaceholder": "Full reference, e.g. C181",
        "menu.assemblyFilter": "Assembly type",
        "menu.assemblyAll": "Select all",
        "menu.empty": "No data",
        "menu.loading": "Loading",
        "menu.revisionLabel": "Revision",
        "menu.variantLabel": "Variant",
        "menu.groupSelectsFiltered": "Only check matches",
        "menu.groupSelectsFilteredHint": "Check only matched refs; whole group when search is empty",
        "menu.copyTitle": "Copy BOM table to clipboard",
        "menu.copied": "Copied",
        "menu.copyFailed": "Copy failed, please copy manually",
        "menu.refsPopupTitle": "All references",
        "menu.refsPopupSelectAll": "Select all",
        "menu.refsPopupSelectNone": "Clear",
        "menu.refsPopupCopy": "Copy",
        "menu.refsPopupClose": "Close",
        "menu.colVisibility": "Column visibility",
        "menu.colShowAll": "Show all",
        "menu.colHideAll": "Hide all",
        "menu.moreRefsBadge": "{n} more refs, double-click to view",
        "menu.shaHint": "First 16 chars of source sha256 (cache dir {sha})",
        "menu.decompressError": "Failed to decompress PCB data. Please open with a recent Edge / Chrome / Firefox, or re-export."
      }
    }
  };
  function isSupported(lang) {
    return Object.prototype.hasOwnProperty.call(LANGUAGES, lang);
  }

  function current() {
    var lang = IBOM.state && IBOM.state.settings && IBOM.state.settings.resolvedLanguage;
    return isSupported(lang) ? lang : "zh-CN";
  }

  function field(name) {
    return LANGUAGES[current()][name] || name;
  }

  function text(key) {
    var dict = LANGUAGES[current()].ui || {};
    return Object.prototype.hasOwnProperty.call(dict, key) ? dict[key] : key;
  }

  // 该选项的文案随开关状态变化：勾选=点击触发，取消=扫过触发。
  // 由 applyToDom（语言切换）和 setHighlightRowOnClick（状态切换）共同刷新。
  function updateHighlightRowLabel() {
    var checkbox = document.getElementById("highlightRowOnClickCheckbox");
    if (!checkbox) return;
    // checkbox 现包在 .ant-switch 内，label 在 .ant-form-item 行级容器里。
    var item = checkbox.closest(".ant-form-item") || checkbox.parentElement;
    var label = item.querySelector("[data-i18n-dynamic='highlightRow']");
    if (!label) return;
    var clicked = checkbox.checked;
    label.textContent = text(clicked ? "menu.highlightRowClick" : "menu.highlightRowHover");
    label.setAttribute("data-ant-tip", text(clicked ? "menu.highlightRowClickHint" : "menu.highlightRowHoverHint"));
  }

  // 把静态文案（含 tooltip）刷进 DOM；新插入的节点在下一次切语言时生效。
  // 一次复合选择器扫描替代原先四次全文档 querySelectorAll，节点同时带多个
  // data-i18n-* 属性时也只遍历一次。
  function applyToDom() {
    var dict = LANGUAGES[current()].ui || {};
    if (dict["menu.pageTitle"]) document.title = dict["menu.pageTitle"];
    var nodes = document.querySelectorAll(
      "[data-i18n],[data-i18n-title],[data-i18n-scope],[data-i18n-placeholder]");
    function tr(key) {
      return Object.prototype.hasOwnProperty.call(dict, key) ? dict[key] : undefined;
    }
    for (var i = 0; i < nodes.length; i++) {
      var node = nodes[i], value;
      if (node.hasAttribute("data-i18n")) {
        value = tr(node.getAttribute("data-i18n"));
        if (value !== undefined) node.textContent = value;
      }
      if (node.hasAttribute("data-i18n-title")) {
        value = tr(node.getAttribute("data-i18n-title"));
        if (value !== undefined) {
          // 统一写自定义 tooltip 缓存；写 title 会弹出原生气泡。
          node.setAttribute("data-ant-tip", value);
          // aria-label 优先于 title 作为无障碍名称，切语言必须同步。
          if (node.hasAttribute("aria-label")) node.setAttribute("aria-label", value);
        }
      }
      if (node.hasAttribute("data-i18n-scope")) {
        value = tr(node.getAttribute("data-i18n-scope"));
        if (value !== undefined) node.setAttribute("data-scope", value);
      }
      if (node.hasAttribute("data-i18n-placeholder")) {
        value = tr(node.getAttribute("data-i18n-placeholder"));
        if (value !== undefined) node.setAttribute("placeholder", value);
      }
    }
    updateHighlightRowLabel();
  }

  // 三态：system（跟随浏览器）/ zh-CN / en。storage 存模式；current()
  // 解析为实际语言，供 BOM 字段与 DOM 文案使用。
  function setLanguage(mode) {
    if (mode !== "system" && !isSupported(mode)) mode = "system";
    var resolved = mode === "system" ? systemLanguage() : mode;
    // 同模式短路：initDefaults 首次会以默认 system 再走一遍，跳过无意义的
    // applyToDom；但仍需落盘，fresh 用户 storage 中也要明确记录 system。
    if (IBOM.state.settings.language === mode
        && IBOM.state.settings.resolvedLanguage === resolved) {
      document.documentElement.lang = resolved;
      if (IBOM.storage) IBOM.storage.write("language", mode);
      return;
    }
    IBOM.state.settings.language = mode;
    IBOM.state.settings.resolvedLanguage = resolved;
    document.documentElement.lang = resolved;
    if (IBOM.storage) IBOM.storage.write("language", mode);
    applyToDom();
    syncLanguageToggle();
    // initDefaults 阶段 initDone=false，此时 BOM 表尚未创建；正常切换时重绘表头。
    if (IBOM.bom && IBOM.bom.initDone && IBOM.bom.populateBomTable) {
      IBOM.bom.populateBomTable();
    }
    // 装配类型下拉的触发器文案随选中态动态显示，语言切换后恢复实际值。
    if (IBOM.bom && IBOM.bom.refreshAssemblyFilterLabel) {
      IBOM.bom.refreshAssemblyFilterLabel();
    }
    // 「勾选后标记为」单选组合的「无」按钮文案随语言变，同步其选中态 class。
    if (IBOM.bom && IBOM.bom.refreshMarkWhenCheckedSeg) {
      IBOM.bom.refreshMarkWhenCheckedSeg();
    }
    // 元数据标签前缀（版本:/变体:）随语言变，重新渲染。
    if (IBOM.bom && IBOM.bom.refreshMetadataLabels) {
      IBOM.bom.refreshMetadataLabels();
    }
    syncLanguageSeg();
  }

  // 浏览器语言 → 本项目支持的两种语言；zh-* 都归到简体中文。
  function systemLanguage() {
    var nav = (typeof navigator !== "undefined" &&
      (navigator.language || navigator.userLanguage)) || "zh-CN";
    return /^zh/i.test(nav) ? "zh-CN" : "en";
  }

  // 兼容入口：旧调用 setFollowSystemLanguage(true/false) 映射到三态。
  function setFollowSystemLanguage(follow) {
    setLanguage(follow === true || follow === "true" || follow === "on" ? "system" : current());
  }

  // 三态分段控件选中态同步。
  function syncLanguageSeg() {
    var group = document.getElementById("languageSeg");
    if (!group) return;
    var mode = IBOM.state.settings.language || "system";
    for (var btn of group.querySelectorAll(".seg-btn")) {
      var on = btn.dataset.value === mode;
      btn.classList.toggle("seg-active", on);
      btn.setAttribute("aria-checked", String(on));
    }
    if (group.dataset.segThumbReady === "1") updateSegThumb(group, true);
  }

  // 浏览器没有标准的语言变更事件，languagechange 仅在部分内核触发；
  // 订阅它即可覆盖支持的环境，不支持时手动切换仍始终可用。
  function watchSystemLanguage() {
    if (!window.addEventListener) return;
    window.addEventListener("languagechange", function () {
      if (IBOM.state.settings.language === "system") setLanguage("system");
    });
  }

  // 顶栏语言胶囊按钮：zh-CN/en 间切换。system 态点击落到明确语言。
  function toggleLanguage() {
    setLanguage(current() === "zh-CN" ? "en" : "zh-CN");
  }

  // 同步顶栏语言胶囊按钮的显示文本（当前语言的短标）。
  function syncLanguageToggle() {
    var el = document.getElementById("langToggleLabel");
    if (el) el.textContent = current() === "zh-CN" ? "中" : "EN";
  }

  return {
    LANGUAGES: LANGUAGES,
    isSupported: isSupported,
    current: current,
    field: field,
    text: text,
    updateHighlightRowLabel: updateHighlightRowLabel,
    applyToDom: applyToDom,
    setLanguage: setLanguage,
    systemLanguage: systemLanguage,
    setFollowSystemLanguage: setFollowSystemLanguage,
    syncLanguageSeg: syncLanguageSeg,
    watchSystemLanguage: watchSystemLanguage,
    toggleLanguage: toggleLanguage,
    syncLanguageToggle: syncLanguageToggle
  };
})();

/* ---- storage：localStorage/sessionStorage 封装 ----
 * 两层命名空间：
 *   silkbom:user:v1:      通用偏好，换板保留：主题/语言、图层与颜色、
 *                        元件文字、布局与交互习惯
 *   silkbom:board:v1:<id> 跟随 PCB 板：焊接勾选、BOM 列定义、板图旋转、
 *                        网络配色等与单板数据绑定的状态
 * <id> 是最终 pcbdata 的语义指纹，不是 BRD/ibom.json 的字节哈希：
 * 元件集合不变时重保存 BRD 不会清掉焊接进度，内容真变了才隔离。
 */
window.IBOM.storage = (function () {
  var USER_PREFIX = "silkbom:user:v1:";
  var BOARD_PREFIX = "silkbom:board:v1:";
  // 通用偏好：外观/语言、图层/颜色、元件文字、布局与交互；其余 key 为板级。
  var GLOBAL_KEYS = {
    theme: true, language: true,
    bomlayout: true, canvaslayout: true, canvasDir: true,
    bomSplitRatio: true, canvasSplitRatio: true,
    redrawOnDrag: true, highlightRowOnClick: true, autoLocateOnRowClick: true, groupSelectsFiltered: true,
    exactRefMode: true,
    labelRatioRef: true, labelRatioValue: true, labelRatioPad: true,
    padsVisible: true, referencesVisible: true, valuesVisible: true,
    padNumbersVisible: true, textStroke: true, tracksVisible: true, zonesVisible: true,
    dnpOutline: true, fabricationVisible: true, fabricationTextVisible: true,
    fabricationEdgeVisible: true, fabricationGraphicsVisible: true,
    silkscreenVisible: true, silkTextVisible: true, silkGraphicsVisible: true,
    customColors: true, colorEnabled: true
  };
  var storage = null;
  var boardKey = "";
  var boardPrefix = "";

  async function init() {
    try {
      window.localStorage.getItem("blank");
      storage = window.localStorage;
    } catch (e) {
      IBOM.log.warn("localStorage unavailable, falling back to sessionStorage");
    }
    if (!storage) {
      try {
        window.sessionStorage.getItem("blank");
        storage = window.sessionStorage;
        IBOM.log.info("using sessionStorage; settings will not persist after tab close");
      } catch (e) {
        IBOM.log.warn("sessionStorage unavailable; settings will not persist");
      }
    }
    boardKey = computeBoardId();
    boardPrefix = BOARD_PREFIX + boardKey + ":";
    IBOM.log.debug("storage scope", { boardKey: boardKey, userPrefix: USER_PREFIX });
  }

  // Canonical identity: source-file SHA-256[:16], injected by the Rust side
  // from the exact same digest that produces the artifact-name suffix.
  // No semantic-hash fallback by design: old HTML without source_sha16 is not
  // supported (breaking change accepted); an empty value stays empty rather
  // than silently merging unrelated boards into one localStorage scope.
  function computeBoardId() {
    return (typeof config !== "undefined" && config.source_sha16) || "";
  }

  function prefixFor(key) {
    return (GLOBAL_KEYS[key] ? USER_PREFIX : boardPrefix) + key;
  }

  function read(key) {
    if (storage && boardPrefix) return storage.getItem(prefixFor(key));
    return null;
  }

  function write(key, value) {
    if (storage && boardPrefix) storage.setItem(prefixFor(key), value);
  }

  // 收集待删除键：先收集再删，避免遍历 storage.length 时漏项。
  function collectStorageKeys(match) {
    var keys = [];
    if (!storage) return keys;
    for (var i = 0; i < storage.length; i++) {
      var key = storage.key(i);
      if (match(key)) keys.push(key);
    }
    return keys;
  }

  function removeKeys(keys) {
    for (var key of keys) storage.removeItem(key);
  }

  // reset 只清板级状态：通用偏好（主题/语言、图层与颜色、元件文字等）
  // 跟随用户而非单板，换板时保留。
  function reset() {
    if (!storage || !boardPrefix) return;
    removeKeys(collectStorageKeys(function (key) {
      return key.startsWith(boardPrefix);
    }));
  }

  // 「通用」档：只清跨板偏好，不动任何板卡数据和其他板卡。
  function resetUser() {
    if (!storage) return;
    removeKeys(collectStorageKeys(function (key) {
      return key.startsWith(USER_PREFIX);
    }));
  }

  // 「全部」档：当前板卡数据 + 通用偏好；一次扫描替代两次全量遍历。
  function resetAll() {
    if (!storage) return;
    var keys = [];
    for (var i = 0; i < storage.length; i++) {
      var key = storage.key(i);
      if ((boardPrefix && key.startsWith(boardPrefix)) || key.startsWith(USER_PREFIX)) {
        keys.push(key);
      }
    }
    removeKeys(keys);
  }

  return {
    init: init,
    read: read,
    write: write,
    // JSON 偏好读取：null / 坏串都回退 fallback，避免初始化中断。
    readJson: function (key, fallback) {
      var raw = read(key);
      if (raw === null || raw === "") return fallback;
      try {
        var parsed = JSON.parse(raw);
        return parsed === null ? fallback : parsed;
      } catch (e) {
        return fallback;
      }
    },
    reset: reset,
    resetUser: resetUser,
    resetAll: resetAll,
    prefixFor: prefixFor,
    boardId: function () { return boardKey; },
    computeBoardId: computeBoardId
  };
})();

/* ---- state：跨模块共享的可变状态（单一事实源）----
 * settings / allcanvas / highlighted* 等被 util.js/render.js/ibom.js
 * 多处读写，集中于此消除隐式全局与循环依赖。
 */
window.IBOM.state = {
  /* 原 util.js 的 settings 对象（默认值）。 */
  settings: {
    canvaslayout: "FB",
    bomlayout: "left-right",
    bommode: "ungrouped",
    checkboxes: [],
    checkboxStoredRefs: {},
    darkMode: false,
    themeMode: "system",
    language: "system",
    resolvedLanguage: "zh-CN",
    highlightpin1: "none",
    highlightRowOnClick: true,
    autoLocateOnRowClick: true,
    redrawOnDrag: true,
    boardRotation: 0,
    offsetBackRotation: false,
    renderPads: true,
    renderReferences: true,
    renderValues: false,
    renderPadNumbers: true,
    textStroke: false,
    labelRatioRef: 0.4,
    labelRatioValue: 0.4,
    labelRatioPad: 0.4,
    customColors: { light: {}, dark: {} }, // 主题分桶：CSS 变量名 → 用户色（含 alpha）
    colorEnabled: {},        // CSS 变量名 → 该颜色覆盖是否启用（false=回落主题/父令牌）
    renderSilkscreen: true,
    renderSilkText: true,
    renderSilkGraphics: true,
    renderFabrication: true,
    renderFabricationText: false,
    renderFabricationEdge: true,
    renderFabricationGraphics: true,
    renderDnpOutline: false,
    renderTracks: true,
    renderZones: true,
    columnOrder: [],
    hiddenColumns: [],
    netColors: {},
    groupSelectsFiltered: false,
    exactRefMode: false,
  },
  /* 原 render.js 的 allcanvas（在 initRender 时填充）。 */
  allcanvas: null,
  /* 高亮/标记状态（原 ibom.js 定义，render.js 读写）。 */
  highlightedFootprints: new Set(),
  markedFootprints: new Set(),
  highlightedNet: null,
};

/* ---- events：事件总线，解耦跨模块回调 + user.js 扩展点（B1-4）----
 * 合并原 util.js 的 EventHandler（eventType + ALL 通配 + {eventType,args} 包装）
 * 与轻量 emit/on 两种能力于一处，消除双事件系统。
 */
window.IBOM.events = (function () {
  var handlers = {};
  var ALL = "all";

  function ensure(type) {
    return (handlers[type] = handlers[type] || []);
  }

  /* 轻量：render↔ibom 内部解耦用。 */
  function on(type, fn) {
    ensure(type).push(fn);
  }
  function emit(type, payload) {
    for (var fn of ensure(type)) fn(payload);
  }

  /* user.js 扩展回调（原 EventHandler 语义）：回调收 {eventType, args}，
   * 且 ALL 通配回调也会触发。 */
  function registerCallback(eventType, callback) {
    ensure(eventType).push(callback);
  }
  function emitEvent(eventType, eventArgs) {
    var event = { eventType: eventType, args: eventArgs };
    for (var fn of ensure(eventType)) fn(event);
    for (var fn of ensure(ALL)) fn(event);
  }

  return {
    on: on, emit: emit,
    registerCallback: registerCallback, emitEvent: emitEvent,
  };
})();

/* user.js 扩展事件类型常量（原 util.js IBOM_EVENT_TYPES）。 */
window.IBOM.EVENT_TYPES = {
  ALL: "all",
  HIGHLIGHT_EVENT: "highlightEvent",
  CHECKBOX_CHANGE_EVENT: "checkboxChangeEvent",
  BOM_BODY_CHANGE_EVENT: "bomBodyChangeEvent",
};

