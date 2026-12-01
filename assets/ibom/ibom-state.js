/* DOM manipulation and misc code — B1-6: 迁入 window.IBOM.ibomState.dom.bom (IIFE)。
 * 对外 API 在尾部 return；其余函数与状态闭包私有，消除 50+ 全局函数与
 * ibomState.ui.initDone 等隐式全局。window.onload 入口保留在文件内。
 */
window.IBOM.bom = (function () {
// 阶段 2：顶层状态按职责分组收敛；当前先迁虚拟滚动组。
const ibomState = { virtual: {}, ui: {}, sort: {}, highlight: {}, filter: {}, dom: {} };

ibomState.ui.initDone = false;
ibomState.sort.bomSortFunction = null;
ibomState.sort.currentSortColumn = null;
ibomState.sort.currentSortOrder = null;
ibomState.highlight.currentHighlightedRowId = undefined;
ibomState.highlight.handlers = [];
ibomState.highlight.footprintIndexToHandler = {};
// index → 所在 BOM 组（与 handler 同批构建），避免右键菜单逐组嵌套查找。
ibomState.highlight.footprintIndexToRefs = new Map();
ibomState.highlight.netsToHandler = {};
ibomState.highlight.rowHighlightDelegationBound = false;

// 隐式全局显式声明（B1-7）：原靠非严格模式隐式挂 window，现收编为闭包私有。
ibomState.dom.bom = undefined;
ibomState.dom.bomhead = undefined;
ibomState.dom.bomtable = undefined;   // 当前排序后的 BOM 条目列表
ibomState.filter.reflookup = undefined;  // 查找串；exactRefMode 下按完整位号精确匹配
ibomState.filter.assemblyFilter = new Set();  // 装配类型筛选集（"DIP"/"SMT"）；空 = 不过滤
// netlist 行数可达数百：颜色面板只建一个实例，打开时切换当前网络与初始色。
ibomState.dom.netlistPicker = null;
ibomState.dom.netlistPickerNet = null;
ibomState.ui.lastClicked = undefined;

function redrawIfInitDone() {
  if (ibomState.ui.initDone) {
    IBOM.render.renderNow("all", "full");
  }
}

// 可见性 setter 完全同构（写 storage → settings.X → redraw），工厂化消除重复。
function makeVisibilitySetter(storageKey, settingsKey) {
  return function (value) {
    IBOM.storage.write(storageKey, value);
    IBOM.state.settings[settingsKey] = value;
    redrawIfInitDone();
    syncRowSwatchStates();
  };
}

var padsVisible = makeVisibilitySetter("padsVisible", "renderPads");
var referencesVisible = makeVisibilitySetter("referencesVisible", "renderReferences");
var valuesVisible = makeVisibilitySetter("valuesVisible", "renderValues");
// BRD-only 旁路数据（official .ibom.json 链路 padnumbers 为 null，开关无效）。
var padNumbersVisible = makeVisibilitySetter("padNumbersVisible", "renderPadNumbers");
var tracksVisible = makeVisibilitySetter("tracksVisible", "renderTracks");
var zonesVisible = makeVisibilitySetter("zonesVisible", "renderZones");
var dnpOutline = makeVisibilitySetter("dnpOutline", "renderDnpOutline");
var fabricationVisible = function (value) {
  makeVisibilitySetter("fabricationVisible", "renderFabrication")(value);
  syncLayerChildrenDisabled("fabricationSubLayers", !!value);
};
var fabricationTextVisible = makeVisibilitySetter("fabricationTextVisible", "renderFabricationText");
// 装配子项：直接控制图元显隐（不只是颜色覆盖），与装配位号同一口径。
var fabricationEdgeVisible = makeVisibilitySetter("fabricationEdgeVisible", "renderFabricationEdge");
var fabricationGraphicsVisible = makeVisibilitySetter("fabricationGraphicsVisible", "renderFabricationGraphics");
var silkTextVisible = makeVisibilitySetter("silkTextVisible", "renderSilkText");
var silkGraphicsVisible = makeVisibilitySetter("silkGraphicsVisible", "renderSilkGraphics");

// 高亮第一引脚：Segmented 单选组合（不高亮/始终/选中时）。写 storage + state +
// redraw 后刷新 Segmented 选中态（点击按钮与初始化/语言切换共用）。
function setHighlightPin1(value) {
  IBOM.storage.write("highlightpin1", value);
  IBOM.state.settings.highlightpin1 = value;
  redrawIfInitDone();
  refreshHighlightPin1Seg();
}

// BOM 文字标签（位号/规格）统一描边开关。装配位号与引脚号不走这条路径。
function setTextStroke(value) {
  IBOM.storage.write("textStroke", value);
  IBOM.state.settings.textStroke = value;
  redrawIfInitDone();
}

// 丝印父开关：父关时子复选框禁用并灰显，重开恢复原值（不清空子项 storage）。
// 渲染侧的从属关系是天然的——renderSilkscreen=false 时 silk canvas 整块不画。
// 父层关闭时整棵子树禁用：checkbox、色块与颜色开关都不可操作，
// 重新打开后恢复原值（只是禁用，不改写设置）。
function syncLayerChildrenDisabled(parentId, enabled) {
  var children = document.getElementById(parentId);
  if (!children) return;
  var rows = children.querySelectorAll(".ant-form-item");
  for (var row of rows) {
    row.classList.toggle("menu-label-disabled", !enabled);
    var controls = row.querySelectorAll("input, .ant-color-picker-swatch");
    for (var el of controls) {
      if ("disabled" in el) el.disabled = !enabled;
      if (el.classList && el.classList.contains("ant-color-picker-swatch")) {
        el.dataset.layerDisabled = String(!enabled);
      }
    }
  }
  // 色块的最终禁用态 = 父层开关 + 颜色覆盖开关，统一由 util 计算。
  if (IBOM.ui && IBOM.ui.syncColorSwatches) IBOM.ui.syncColorSwatches();
}

function syncSilkSubLayers() {
  syncLayerChildrenDisabled("silkSubLayers", !!IBOM.state.settings.renderSilkscreen);
}

// 行级开关（可见性）关闭时禁用该行色块；色值仍保留，重新打开即恢复。
// 与 layerDisabled（父层）、colorEnabled（颜色覆盖开关）并列，统一由 util.syncSwatch 汇总。
function syncRowSwatchStates() {
  var rows = document.querySelectorAll(".ant-form-item");
  for (var row of rows) {
    var swatches = row.querySelectorAll(".ant-color-picker-swatch");
    if (!swatches.length) continue;
    var visibility = row.querySelector("input[type=checkbox]:not(.color-enable)");
    var off = !!(visibility && !visibility.checked);
    for (var swatch of swatches) swatch.dataset.rowDisabled = String(off);
  }
  if (IBOM.ui && IBOM.ui.syncColorSwatches) IBOM.ui.syncColorSwatches();
}

// 丝印子项折叠：Ant Tree 风格，父节点 caret 展开/收起子节点。
function toggleSubLayers(id, switcher) {
  var children = document.getElementById(id);
  if (!children) return;
  var collapsed = children.classList.toggle("settings-tree-collapsed");
  if (switcher) {
    switcher.setAttribute("aria-expanded", String(!collapsed));
    switcher.classList.toggle("ant-tree-switcher_close", collapsed);
  }
}

function toggleSilkSubLayers() {
  var switcher = document.querySelector('[aria-controls="silkSubLayers"]');
  toggleSubLayers("silkSubLayers", switcher);
}

function silkscreenVisible(value) {
  IBOM.storage.write("silkscreenVisible", value);
  IBOM.state.settings.renderSilkscreen = value;
  syncSilkSubLayers();
  redrawIfInitDone();
}

ibomState.ui.themeMediaQuery = null;  // system 态的系统主题监听（prefers-color-scheme）

// 实际应用深浅色（内部）：切 .dark class + 同步 state/按钮 + 重绘。
function applyDarkMode(dark) {
  topmostdiv.classList.toggle("dark", dark);
  IBOM.state.settings.darkMode = dark;
  // 自定义色按主题分桶：切主题后立即换成对应桶的颜色/回落当前主题令牌。
  IBOM.render.applyCustomColors();
  IBOM.render.syncColorSwatches();
  syncThemeToggle();
  syncThemeSeg();
  redrawIfInitDone();
  if (ibomState.ui.initDone) {
    populateBomTable();
  }
}

// 设置主题模式：system（跟随系统，默认）/ light / dark。
// system 态用 matchMedia 监听系统深浅实时跟随；手动指定则退出跟随。
function setTheme(mode) {
  if (!["system", "light", "dark"].includes(mode)) mode = "system";
  IBOM.state.settings.themeMode = mode;
  IBOM.storage.write("theme", mode);
  if (ibomState.ui.themeMediaQuery) {
    ibomState.ui.themeMediaQuery.onchange = null;
    ibomState.ui.themeMediaQuery = null;
  }
  if (mode === "system") {
    var mq = window.matchMedia("(prefers-color-scheme: dark)");
    ibomState.ui.themeMediaQuery = mq;
    mq.onchange = function (e) { applyDarkMode(e.matches); };
    applyDarkMode(mq.matches);
  } else {
    applyDarkMode(mode === "dark");
  }
}

// 顶栏主题按钮：浅/深二选一（手动指定，自动态点击即退出跟随）。
function toggleTheme() {
  setTheme(IBOM.state.settings.darkMode ? "light" : "dark");
}

// 兼容入口：旧调用 setFollowSystemTheme(true/false) 映射到三态。
function setFollowSystemTheme(follow) {
  setTheme(follow ? "system" : (IBOM.state.settings.darkMode ? "dark" : "light"));
}

// 三态分段控件选中态同步。
function syncThemeSeg() {
  var group = document.getElementById("themeSeg");
  if (!group) return;
  var mode = IBOM.state.settings.themeMode || "system";
  for (var btn of group.querySelectorAll(".seg-btn")) {
    var on = btn.dataset.value === mode;
    btn.classList.toggle("seg-active", on);
    btn.setAttribute("aria-checked", String(on));
  }
  if (group.dataset.segThumbReady === "1") updateSegThumb(group, true);
}

// 设置侧栏主题按钮的 aria-pressed 与日/月图标随 darkMode 状态同步。
function syncThemeToggle() {
  var btn = document.getElementById("themeToggleBtn");
  if (!btn) return;
  var dark = !!IBOM.state.settings.darkMode;
  btn.setAttribute("aria-pressed", String(dark));
  var sun = btn.querySelector(".icon-sun");
  var moon = btn.querySelector(".icon-moon");
  if (sun && moon) {
    sun.style.display = dark ? "none" : "inline";
    moon.style.display = dark ? "inline" : "none";
  }
}

function setShowBOMColumn(field, value) {
  // 列名是 "References"（大写 R），小写比较永远不成立，
  // 导致隐藏位号列后查询框仍可用并继续按不可见列过滤。
  if (field === "References") {
    var rl = document.getElementById("reflookup");
    rl.disabled = !value;
    if (!value) {
      rl.value = "";
      updateRefLookup("");
    }
  }

  var n = IBOM.state.settings.hiddenColumns.indexOf(field);
  if (value) {
    if (n != -1) {
      IBOM.state.settings.hiddenColumns.splice(n, 1);
    }
  } else {
    if (n == -1) {
      IBOM.state.settings.hiddenColumns.push(field);
    }
  }

  IBOM.storage.write("hiddenColumns", JSON.stringify(IBOM.state.settings.hiddenColumns));

  // 原地刷新弹层 checkbox + 重绘表格；弹层 DOM 不重建，保留焦点与滚动位置。
  applyColumnVisibility();
}


function toggleFullscreen() {
  if (document.fullscreenElement) {
    document.exitFullscreen();
  } else {
    document.documentElement.requestFullscreen();
  }
}

// 工具栏高亮模式按钮：按下=点击高亮，弹起=悬停高亮。title/aria-label
// 与 data-i18n-title 一起切换，语言切换后仍指向当前模式的文案 key。
// 状态靠两套 Lucide 图标表达（icon-on=点击，icon-off=悬停），aria-pressed 仅给读屏器。
function refreshHighlightModeButton() {
  var btn = document.getElementById("highlight-mode-btn");
  if (!btn) return;
  var clicked = !!IBOM.state.settings.highlightRowOnClick;
  btn.setAttribute("aria-pressed", clicked ? "true" : "false");
  var key = clicked ? "menu.highlightRowClickHint" : "menu.highlightRowHoverHint";
  btn.setAttribute("data-i18n-title", key);
  var label = IBOM.i18n.text(key);
  // 只更新自定义 tooltip 缓存；写 title 会让浏览器在 hover 中点击后弹出原生气泡。
  btn.setAttribute("data-ant-tip", label);
  btn.setAttribute("aria-label", label);
  // hover 中点击切换时气泡仍显示旧文案，同步刷新正在显示的气泡。
  if (ibomState.refreshTooltipFor) ibomState.refreshTooltipFor(btn, label);
  var onIcon = btn.querySelector(".icon-on");
  var offIcon = btn.querySelector(".icon-off");
  if (onIcon) onIcon.style.display = clicked ? "" : "none";
  if (offIcon) offIcon.style.display = clicked ? "none" : "";
}

function setHighlightRowOnClick(value) {
  IBOM.state.settings.highlightRowOnClick = value;
  IBOM.storage.write("highlightRowOnClick", value);
  document.getElementById("highlightRowOnClickCheckbox").checked = value;
  IBOM.i18n.updateHighlightRowLabel();
  refreshHighlightModeButton();
  // 只有「点击高亮」模式下整行才是可点的，光标随之切换；hover 高亮模式
  // 点击行不做高亮，保留 default 避免误导操作人员。
  document.body.classList.toggle("bom-row-click-highlight", !!value);
  // 行事件走 tbody 委托，触发时才读该状态；切换模式不需要重建表格。
}

function toggleHighlightRowOnClick() {
  setHighlightRowOnClick(!IBOM.state.settings.highlightRowOnClick);
}

// 行高亮后是否自动把元件移到画布中心并缩放；纯偏好，切换不触发重绘。
// 状态靠两套 Lucide 图标表达（icon-on=定位开，icon-off=定位关），tooltip 同步当前模式。
function refreshAutoLocateButton() {
  var btn = document.getElementById("auto-locate-btn");
  if (!btn) return;
  var on = !!IBOM.state.settings.autoLocateOnRowClick;
  btn.setAttribute("aria-pressed", on ? "true" : "false");
  var key = on ? "menu.autoLocateOnHint" : "menu.autoLocateOffHint";
  btn.setAttribute("data-i18n-title", key);
  var label = IBOM.i18n.text(key);
  // 同上：避免点击后写回 title 触发原生 tooltip。
  btn.setAttribute("data-ant-tip", label);
  btn.setAttribute("aria-label", label);
  if (ibomState.refreshTooltipFor) ibomState.refreshTooltipFor(btn, label);
  var onIcon = btn.querySelector(".icon-on");
  var offIcon = btn.querySelector(".icon-off");
  if (onIcon) onIcon.style.display = on ? "" : "none";
  if (offIcon) offIcon.style.display = on ? "none" : "";
}

function setAutoLocateOnRowClick(value) {
  IBOM.state.settings.autoLocateOnRowClick = value;
  IBOM.storage.write("autoLocateOnRowClick", value);
  document.getElementById("autoLocateOnRowClickCheckbox").checked = value;
  refreshAutoLocateButton();
}

function toggleAutoLocateOnRowClick() {
  setAutoLocateOnRowClick(!IBOM.state.settings.autoLocateOnRowClick);
}

