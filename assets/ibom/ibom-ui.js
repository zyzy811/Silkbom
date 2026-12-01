// 表结构签名：只有这些字段变化才需要重建 716 行 DOM。勾选/高亮/标记属于
// 行内状态，走各自同步路径或显式 force，不在此签名内。
ibomState.dom.structureKey = null;
function bomStructureKey() {
  return IBOM.pure.bomStructureKey(IBOM.state.settings, {
    sortColumn: ibomState.sort.currentSortColumn,
    sortOrder: ibomState.sort.currentSortOrder,
    reflookup: ibomState.filter.reflookup,
    assemblyFilter: ibomState.filter.assemblyFilter
  });
}

function populateBomTable(force) {
  var key = bomStructureKey();
  if (force !== true && key === ibomState.dom.structureKey) {
    // 结构未变：保留现有行 DOM，只同步最终列宽与位号徽标。
    IBOM.table.resizableGrid(ibomState.dom.bomhead);
    updateRefsBadges();
    return;
  }
  ibomState.dom.structureKey = key;
  populateBomHeader();
  populateBomBody();
  // setBomHandlers 内部已包含 resizableGrid（幂等），不再重复建手柄。
  IBOM.table.setBomHandlers();
  // resizableGrid 会重建 colgroup；徽标测量必须在最终列宽落定后再跑一次，
  // 否则窄列下位号已截断但徽标还停在重建前的宽度上。
  updateRefsBadges();
}

function footprintsClicked(footprintIndexes) {
  var lastClickedIndex = footprintIndexes.indexOf(ibomState.ui.lastClicked);
  for (var i = 1; i <= footprintIndexes.length; i++) {
    var refIndex = footprintIndexes[(lastClickedIndex + i) % footprintIndexes.length];
    if (refIndex in ibomState.highlight.footprintIndexToHandler) {
      ibomState.ui.lastClicked = refIndex;
      ibomState.highlight.footprintIndexToHandler[refIndex]();
      IBOM.util.smoothScrollToRow(ibomState.highlight.currentHighlightedRowId);
      break;
    }
  }
}

function netClicked(net) {
  var group = normalizeHighlightNet(net);
  if (net in ibomState.highlight.netsToHandler) {
    ibomState.highlight.netsToHandler[net]();
    IBOM.util.smoothScrollToRow(ibomState.highlight.currentHighlightedRowId);
  } else {
    clearHighlightedFootprints();
    IBOM.state.highlightedNet = group;
    IBOM.render.renderNow("all", "highlight");
  }
  updateNetBadge(IBOM.state.highlightedNet);
}

// 精确位号模式切换：清空当前查询，避免旧串按新语义解释（例如模糊串
// "C18" 切到精确模式后仍命中一堆位号），焊接人员只看到一个确定结果。
function setExactRefMode(enabled) {
  enabled = !!enabled;
  if (IBOM.state.settings.exactRefMode === enabled) return;
  IBOM.state.settings.exactRefMode = enabled;
  var input = document.getElementById("reflookup");
  if (input) input.value = "";
  updateRefLookup("");
  // 这是 UI 偏好切换，不是「导出设置文件」：只写 storage，避免误下载 .settings.json。
  IBOM.storage.write("exactRefMode", enabled ? "true" : "false");
  refreshExactRefButton();
}

// 按钮/搜索框语义同步：aria-pressed 与 placeholder 都跟随 exactRefMode；
// data-i18n-placeholder 一并改写，语言切换后仍指向正确的文案 key。
// 状态靠两套 Lucide 图标表达（icon-on=精确 equal，icon-off=模糊 ≈），tooltip 同步当前模式。
function refreshExactRefButton() {
  var btn = document.getElementById("exact-ref-btn");
  var input = document.getElementById("reflookup");
  var on = !!IBOM.state.settings.exactRefMode;
  if (btn) {
    btn.setAttribute("aria-pressed", on ? "true" : "false");
    var tipKey = on ? "menu.exactRefHint" : "menu.fuzzyRefHint";
    btn.setAttribute("data-i18n-title", tipKey);
    var label = IBOM.i18n.text(tipKey);
    // 只更新自定义 tooltip 缓存；写 title 会让浏览器在 hover 中点击后弹出原生气泡。
    btn.setAttribute("data-ant-tip", label);
    btn.setAttribute("aria-label", label);
    if (ibomState.refreshTooltipFor) ibomState.refreshTooltipFor(btn, label);
    var onIcon = btn.querySelector(".icon-on");
    var offIcon = btn.querySelector(".icon-off");
    if (onIcon) onIcon.style.display = on ? "" : "none";
    if (offIcon) offIcon.style.display = on ? "none" : "";
  }
  if (input) {
    var key = on ? "menu.refLookupExactPlaceholder" : "menu.refLookup";
    input.setAttribute("data-i18n-placeholder", key);
    input.setAttribute("placeholder", IBOM.i18n.text(key));
  }
}

function toggleExactRefMode() {
  setExactRefMode(!IBOM.state.settings.exactRefMode);
}

// 筛选切换后的定位：只滚动到「当前已选择、且筛选后仍命中」的那一行。
// 绝不自动选择第一行，也不在无匹配时改动选中态——操作人员手动选中的器件
// 是他们的上下文，筛选只是视图过滤，不能替他们做选择。
// 命中判断用 ibomState.virtual.filterVisible（全量命中集合），不能用 row.style.display：
// 虚拟窗口会把命中但不在视口的行设为 display:none。
function revealSelectedRow(sortedBomTable) {
  if (!isFilterActive()) return;
  var row = ibomState.highlight.currentHighlightedRowId && document.getElementById(ibomState.highlight.currentHighlightedRowId);
  if (!row || !row.parentNode) return;
  var idx = Number(row.dataset.idx);
  if (!Number.isInteger(idx) || idx < 0) return;
  var bt = sortedBomTable || getSelectedBomList();
  if (!sortedBomTable && ibomState.sort.bomSortFunction) bt = bt.sort(ibomState.sort.bomSortFunction);
  var hit = ibomState.virtual.rows.length ? ibomState.virtual.filterVisible[idx] === true
    : (bt[idx] !== undefined && entryMatches(bt[idx]));
  if (!hit) return;
  if (vbEnsureVisible) vbEnsureVisible(row.id);
  row.scrollIntoView({ behavior: "smooth", block: "center", inline: "nearest" });
}

// 位号查找（ibomState.filter.reflookup）与装配类型筛选共用"赋值 → 排序 → 应用"逻辑。
function applyFilterState() {
  ibomState.filter.hitSetDirty = true;  // 命中集随 ibomState.filter.reflookup 变化重算
  var bt = getSelectedBomList();
  if (ibomState.sort.bomSortFunction) bt = bt.sort(ibomState.sort.bomSortFunction);
  _applyFilter(bt);
  // 合帧重测：_applyFilter 刚写了可见行的 innerHTML，同步读 scrollHeight
  // 会强制 reflow。延到下一帧统一测量，位号徽标在筛选后照常更新。
  scheduleRefsBadges();
  revealSelectedRow(bt);
}

// 搜索框输入防抖：立即同步 ibomState.filter.reflookup 状态（其他操作读到最新查询），
// 只把昂贵的过滤/重建延后，连续打字合并为最后一次。
ibomState.ui.refLookupTimer = null;
const REF_LOOKUP_DEBOUNCE_MS = 120;

function updateRefLookup(input) {
  // 同步入口：测试与编程式调用（隐藏列清空等）依赖即时生效。
  if (ibomState.ui.refLookupTimer !== null) {
    clearTimeout(ibomState.ui.refLookupTimer);
    ibomState.ui.refLookupTimer = null;
  }
  ibomState.filter.reflookup = input.toLowerCase();
  applyFilterState();
}

function scheduleRefLookup(input) {
  ibomState.filter.reflookup = input.toLowerCase();
  if (ibomState.ui.refLookupTimer !== null) clearTimeout(ibomState.ui.refLookupTimer);
  ibomState.ui.refLookupTimer = setTimeout(function () {
    ibomState.ui.refLookupTimer = null;
    applyFilterState();
  }, REF_LOOKUP_DEBOUNCE_MS);
}

// ---- 装配类型筛选下拉（Ant Select 多选复刻，公共 checkbox 列表宿主）----
// 复用 IBOM.ui.createItem：checkbox 三态 + aria-selected（Select option 浅主色底）。
// 交互语义保持宿主特有：点「全选」= 全选/清空；点文字 = 单选/反选
// （已有多个则收敛为仅自己；仅自己选中则取消，空集 = 不过滤）；
// 点方块 = 独立切换（多选）。
// 模块级 label 刷新：语言切换后（setLanguage）重调以恢复实际选中态文案。
ibomState.dom.asmInsts = [];

function refreshAssemblyFilterLabel() {
  var label = document.getElementById("assemblyFilterLabel");
  if (!label) return;
  var hasSelection = ibomState.filter.assemblyFilter.size > 0;
  label.classList.toggle("has-selection", hasSelection);
  if (ibomState.filter.assemblyFilter.size === 2) {
    label.textContent = IBOM.i18n.text("menu.assemblyAll");
  } else if (ibomState.filter.assemblyFilter.size === 1) {
    label.textContent = [...ibomState.filter.assemblyFilter][0];
  } else {
    label.textContent = IBOM.i18n.text("menu.assemblyFilter");
  }
  // 公共 inst.apply() 负责三态与 aria-selected；这里兜底同步「全选」input，
  // 保证语言切换等只调本函数时 DOM 状态也不会漂移。
  var all = document.getElementById("assemblyFilterAll");
  if (all) {
    all.checked = ibomState.filter.assemblyFilter.size === 2;
    all.indeterminate = ibomState.filter.assemblyFilter.size === 1;
  }
}

function refreshAssemblyView() {
  for (var inst of ibomState.dom.asmInsts) inst.apply();
  refreshAssemblyFilterLabel();
}

function initAssemblyFilter() {
  var box = document.getElementById("assemblyFilterBox");
  if (!box) return;
  var trigger = box.querySelector(".settings-select-trigger");
  var dropdown = box.querySelector(".assembly-filter-dropdown");
  if (!trigger || !dropdown) return;

  // 用公共组件重建选项；静态 HTML 结构仅作无 JS 时的兜底。
  ibomState.dom.asmInsts = [];
  dropdown.innerHTML = "";

  function commit() {
    applyFilterState();
    refreshAssemblyView();
  }
  function toggleItem(value) {
    if (ibomState.filter.assemblyFilter.has(value)) ibomState.filter.assemblyFilter.delete(value);
    else ibomState.filter.assemblyFilter.add(value);
    commit();
  }
  // 点文字：已有多个选中 → 收敛为仅自己；仅自己选中 → 取消（空集不过滤）。
  function selectOrClear(value) {
    if (ibomState.filter.assemblyFilter.size === 1 && ibomState.filter.assemblyFilter.has(value)) ibomState.filter.assemblyFilter.clear();
    else { ibomState.filter.assemblyFilter.clear(); ibomState.filter.assemblyFilter.add(value); }
    commit();
  }
  function toggleAll() {
    if (ibomState.filter.assemblyFilter.size === 2) ibomState.filter.assemblyFilter.clear();
    else { ibomState.filter.assemblyFilter.add("DIP"); ibomState.filter.assemblyFilter.add("SMT"); }
    commit();
  }

  // 全选行：三态（全选/部分/未选），点击取反。
  var allItem = IBOM.ui.createItem(function () {
    var s = ibomState.filter.assemblyFilter.size === 2 ? "checked"
      : (ibomState.filter.assemblyFilter.size === 1 ? "indeterminate" : "unchecked");
    return { state: s, label: IBOM.i18n.text("menu.assemblyAll") };
  }, function (e) {
    e.stopPropagation();
    toggleAll();
  }, {
    className: "assembly-filter-all", role: "option",
    inputId: "assemblyFilterAll"
  });
  dropdown.appendChild(allItem.el);
  ibomState.dom.asmInsts.push(allItem);
  // 独立分隔线：避免用 border-bottom + 半圆角裁切全选行的 hover 背景。
  dropdown.appendChild(IBOM.ui.divider("ctx-divider"));

  for (var value of ["DIP", "SMT"]) {
    var inst = IBOM.ui.createItem(
      function (v) {
        return function () {
          var checked = ibomState.filter.assemblyFilter.has(v);
          // selected 保留 Ant Select 的 option 浅主色底（与菜单项刻意不同）。
          return { state: checked ? "checked" : "unchecked", label: v, selected: checked };
        };
      }(value),
      function (v) {
        return function (e) {
          e.stopPropagation();
          // wrapper 是 pointer-events:none：点方块时事件落到整行，点文字落到
          // .ui-check-label —— 据此区分「文字=单选/反选 / 方块=多选」。
          if (e.target.closest && e.target.closest(".ui-check-label")) selectOrClear(v);
          else toggleItem(v);
        };
      }(value),
      { className: "assembly-filter-item", role: "option", value: value }
    );
    dropdown.appendChild(inst.el);
    ibomState.dom.asmInsts.push(inst);
  }

  // 触发器开合下拉；打开后焦点落在首项（键盘可直接 ↑↓）。
  trigger.addEventListener("click", function (e) {
    e.stopPropagation();
    closeFloatLayers(dropdown);
    var open = !dropdown.classList.contains("open");
    dropdown.classList.toggle("open", open);
    trigger.setAttribute("aria-expanded", String(open));
    if (open && ibomState.dom.asmInsts.length) ibomState.dom.asmInsts[0].el.focus();
  });

  // Ant Select 多选列表的键盘约定：↑↓/Home/End 移动，Enter/Space 切换，Esc 关闭。
  dropdown.addEventListener("keydown", function (e) {
    var els = ibomState.dom.asmInsts.map(function (i) { return i.el; });
    var cur = els.indexOf(document.activeElement);
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      var step = e.key === "ArrowDown" ? 1 : -1;
      els[cur < 0 ? 0 : (cur + step + els.length) % els.length].focus();
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      els[e.key === "Home" ? 0 : els.length - 1].focus();
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (cur >= 0) els[cur].click();
    } else if (e.key === "Escape") {
      e.stopPropagation();
      dropdown.classList.remove("open");
      trigger.setAttribute("aria-expanded", "false");
      trigger.focus();
    }
  });

  // 点击外部关闭下拉。
  document.addEventListener("click", function (e) {
    if (!box.contains(e.target)) {
      dropdown.classList.remove("open");
      trigger.setAttribute("aria-expanded", "false");
    }
  });
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape") {
      dropdown.classList.remove("open");
      trigger.setAttribute("aria-expanded", "false");
    }
  });

  refreshAssemblyView();
}

// 「仅对命中项勾选」开关：只影响勾选写入作用域（整组 vs 命中子集），
// 不改行显示、不改三态显示。持久化到 storage。
function setGroupSelectsFiltered(value) {
  IBOM.state.settings.groupSelectsFiltered = value;
  IBOM.storage.write("groupSelectsFiltered", value);
  // 无需重建 tbody：写入作用域在 clickHandler 里即时读取该标志。
}

// Segmented thumb：只改绝对定位 span 的 transform/尺寸，缓动交给 CSS；
// 按钮自身透明，避免与旧背景重影。
const SEG_GROUP_SEL = ".button-group, .mark-when-segmented, .bom-mode-segmented";

function updateSegThumb(group, animate) {
  if (!group || !group.querySelector) return;
  var thumb = group.querySelector(":scope > .seg-thumb");
  if (!thumb) {
    thumb = document.createElement("span");
    thumb.className = "seg-thumb";
    thumb.setAttribute("aria-hidden", "true");
    group.insertBefore(thumb, group.firstChild);
  }
  var buttons = group.querySelectorAll(":scope > .seg-btn");
  var active = null;
  for (var i = 0; i < buttons.length; i++) {
    if (buttons[i].classList.contains("seg-active")) { active = buttons[i]; break; }
  }
  if (!active) { thumb.style.opacity = "0"; return; }
  // Ant Segmented 用原生 radio group：仅活动项进 Tab 序列，方向键在组内切换。
  for (var j = 0; j < buttons.length; j++) {
    buttons[j].tabIndex = buttons[j] === active ? 0 : -1;
  }

  var x = active.offsetLeft;
  var y = active.offsetTop;
  var w = active.offsetWidth;
  var h = active.offsetHeight;
  var first = group.dataset.segThumbReady !== "1";
  thumb.style.opacity = "1";
  if (animate && !first) {
    thumb.style.transform = "translateX(" + x + "px)";
    thumb.style.top = y + "px";
    thumb.style.width = w + "px";
    thumb.style.height = h + "px";
    return;
  }
  // 首屏/重建/resize：先禁动画落到正确位置，下一帧再恢复过渡。
  group.classList.add("seg-thumb-no-motion");
  thumb.style.transform = "translateX(" + x + "px)";
  thumb.style.top = y + "px";
  thumb.style.width = w + "px";
  thumb.style.height = h + "px";
  void thumb.offsetWidth;
  group.dataset.segThumbReady = "1";
  requestAnimationFrame(function () { group.classList.remove("seg-thumb-no-motion"); });
}

function updateAllSegThumbs(animate) {
  document.querySelectorAll(SEG_GROUP_SEL).forEach(function (group) {
    updateSegThumb(group, animate);
  });
}

// 统一监听 .seg-active 的增删：setSegActive / syncBomLayoutSegActive /
// 各 refresh* 都通过 class 切换选中态， observer 覆盖所有入口，避免逐处埋点。
function initSegThumbObserver() {
  if (typeof MutationObserver === "undefined") return;
  var observer = new MutationObserver(function (records) {
    // 一次 changeBomLayout 会同时改「视图组成」和「排列方向」两组按钮，
    // 只取最后一个父组会让视图组 thumb 漏更新（切到仅 BOM 时最明显）。
    var touched = new Set();
    for (var i = 0; i < records.length; i++) {
      var r = records[i];
      if (r.type !== "attributes" || r.attributeName !== "class") continue;
      var el = r.target;
      if (el.classList && el.classList.contains("seg-btn") && el.parentElement) {
        touched.add(el.parentElement);
      }
    }
    touched.forEach(function (group) { updateSegThumb(group, true); });
  });
  observer.observe(document, { subtree: true, attributes: true, attributeFilter: ["class"] });
}

// Ant Segmented radiogroup 方向键：焦点在组内时上下左右切换选项，
// 不被全局 BOM 行高亮 / 板图旋转快捷键劫持。
function initSegmentedKeyboard() {
  document.addEventListener("keydown", function (e) {
    if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"].indexOf(e.key) < 0) return;
    var group = e.target.closest && e.target.closest(SEG_GROUP_SEL);
    if (!group) return;
    var btn = e.target.closest(".seg-btn");
    var buttons = Array.prototype.slice.call(
      group.querySelectorAll(":scope > .seg-btn:not(:disabled)"));
    if (!btn || buttons.length < 2) return;
    var i = buttons.indexOf(btn);
    if (i < 0) return;
    var step = (e.key === "ArrowRight" || e.key === "ArrowDown") ? 1 : -1;
    var next = buttons[(i + step + buttons.length) % buttons.length];
    e.preventDefault();
    e.stopPropagation();
    next.focus();
    next.click();
  });
}

const BOM_MODE_SEG_IDS = {
  grouped: "bom-grouped-btn", ungrouped: "bom-ungrouped-btn", netlist: "bom-netlist-btn"
};
// storage 恢复与设置导入不走 changeBomMode，须单独同步 BOM 模式选中态。
function syncBomModeSeg(mode) {
  setSegActive("bommode", BOM_MODE_SEG_IDS, mode || IBOM.state.settings.bommode);
}

// Segmented 分段控件选中态：给 group 内所有 seg-btn 清 .seg-active 与
// aria-checked，仅给 activeId 对应按钮置位。替代旧 .depressed 硬编码。
function setSegActive(group, idMap, activeKey) {
  var activeId = idMap[activeKey];
  for (var key in idMap) {
    var btn = document.getElementById(idMap[key]);
    if (!btn) continue;
    var on = (idMap[key] === activeId);
    btn.classList.toggle("seg-active", on);
    btn.setAttribute("aria-checked", String(on));
  }
}

// 设置抽屉：打开/关闭（遮罩点击或 ESC 关闭；头部不再放关闭按钮）。
ibomState.ui.settingsReturnFocus = null;
function openSettings() {
  var drawer = document.getElementById("settingsDrawer");
  if (!drawer || drawer.classList.contains("open")) return;
  ibomState.ui.settingsReturnFocus = document.activeElement;
  drawer.classList.add("open");
  // 头部关闭按钮已移除：焦点落到面板本身（tabindex=-1），ESC 仍可关闭。
  var focusTarget = drawer.querySelector(".settings-drawer-panel");
  if (focusTarget) focusTarget.focus();
}
function closeSettings() {
  var drawer = document.getElementById("settingsDrawer");
  if (!drawer || !drawer.classList.contains("open")) return;
  drawer.classList.remove("open");
  if (ibomState.ui.settingsReturnFocus && ibomState.ui.settingsReturnFocus.focus) ibomState.ui.settingsReturnFocus.focus();
  ibomState.ui.settingsReturnFocus = null;
}
function toggleSettings() {
  var drawer = document.getElementById("settingsDrawer");
  if (drawer && drawer.classList.contains("open")) {
    closeSettings();
  } else {
    openSettings();
  }
}

function changeCanvasLayout(layout) {
  // 用 aria-checked + .seg-active 表达选中态（Segmented 风格），替代旧 .depressed。
  setSegActive("canvas", { F: "fl-btn", FB: "fb-btn", B: "bl-btn" }, layout);
  switch (layout) {
    case 'F':
      if (IBOM.state.settings.bomlayout != "bom-only") {
        applyCanvasLayer("1 1 0%", "0 0 0%");
      }
      break;
    case 'B':
      if (IBOM.state.settings.bomlayout != "bom-only") {
        applyCanvasLayer("0 0 0%", "1 1 0%");
      }
      break;
    default:
      if (IBOM.state.settings.bomlayout != "bom-only") {
        var r = numOr(IBOM.state.settings.canvasSplitRatio, 0.5);
        r = Math.min(0.9, Math.max(0.1, r));
        applyCanvasLayer("0 0 " + (r * 100) + "%", "1 1 0%");
      }
  }
  IBOM.state.settings.canvaslayout = layout;
  IBOM.storage.write("canvaslayout", layout);
  IBOM.render.renderNow("all", "size");
  // F/FB/B 决定 BOM 取前层/双层/后层，须重建表格。
  if (ibomState.ui.initDone) populateBomTable();
  // F/FB/B 切换会改变顶层/底层显隐，重建分栏 gutter。
  var bl = IBOM.state.settings.bomlayout;
  setupSplitters(bl === "left-right" || bl === "top-bottom");
}

// 顶层/底层画布的显隐：直接调 flex 比例（不依赖 split.js 的 collapse）。
function applyCanvasLayer(frontFlex, backFlex) {
  var front = document.getElementById("frontcanvas");
  var back = document.getElementById("backcanvas");
  if (front) front.style.flex = frontFlex;
  if (back) back.style.flex = backFlex;
}

// 刷新含 i18n 前缀的元数据标签（版本/变体）。setLanguage 切换语言时调用，
// 使「版本: AUTO」这类前缀随语言变化（其余元数据字段无前缀，无需刷新）。
function refreshMetadataLabels() {
  var revEl = document.getElementById("revision");
  var rev = IBOM.data.revision();
  if (typeof rev === "string" && rev.trim() !== "") {
    revEl.textContent = IBOM.i18n.text("menu.revisionLabel") + ": " + rev;
  }
  var variantEl = document.getElementById("variant");
  var variant = IBOM.data.variant();
  var hasVariant = typeof variant === "string" && variant.trim() !== "";
  if (hasVariant) {
    variantEl.textContent = IBOM.i18n.text("menu.variantLabel") + ": " + variant;
  }
}

function populateMetadata() {
  // 元数据为 PCB 文件内容（用户可控），用 textContent 而非 innerHTML，
  // 避免标题等含 HTML 特殊字符时被当作标签解析（XSS）。
  // 公司名（如 lab）不在顶栏展示，仅保留数据层供导出/清单使用。
  var meta = IBOM.data.metadata();
  var hasValue = function(v) { return typeof v === "string" && v.trim() !== ""; };
  var titleEl = document.getElementById("title");
  var revEl = document.getElementById("revision");
  var dateEl = document.getElementById("filedate");
  titleEl.textContent = IBOM.data.title();
  // 空串时连「版本: 」前缀一并清空，避免 hidden 失效时露出残字。
  revEl.textContent = hasValue(meta.revision) ? IBOM.i18n.text("menu.revisionLabel") + ": " + meta.revision : "";
  dateEl.textContent = hasValue(meta.date) ? meta.date : "";
  // 内容指纹：与缓存目录名对应，同名不同内容的板子可区分
  var shaEl = document.getElementById("sourcesha");
  var sourceSha16 = (typeof config !== "undefined" && config.source_sha16) || "";
  if (shaEl) {
    shaEl.textContent = sourceSha16 ? ("sha " + sourceSha16) : "";
    shaEl.setAttribute("data-ant-tip", sourceSha16)
      ? IBOM.i18n.text("menu.shaHint").replace("{sha}", sourceSha16)
      : "";
    shaEl.hidden = !sourceSha16;
  }
  if (IBOM.data.title() != "") {
    document.title = IBOM.data.title() + " BOM";
  }
  [["title", titleEl], ["revision", revEl], ["date", dateEl]].forEach(function(pair) {
    pair[1].hidden = !hasValue(meta[pair[0]]);
    pair[1].setAttribute("data-ant-tip", pair[1].textContent);
  });
  document.getElementById("board-info").hidden = titleEl.hidden;
  document.getElementById("revision-info").hidden = revEl.hidden && dateEl.hidden;
  var variant = IBOM.data.variant();
  var variantElement = document.getElementById("variant");
  var hasVariant = typeof variant === "string" && variant.trim() !== "";
  variantElement.textContent = hasVariant ? IBOM.i18n.text("menu.variantLabel") + ": " + variant : "";
  variantElement.setAttribute("data-ant-tip", variantElement.textContent);
  variantElement.hidden = !hasVariant;
  var fp_f = 0,
    fp_b = 0,
    pads_f = 0,
    pads_b = 0,
    pads_th = 0;
  for (var i = 0; i < pcbdata.footprints.length; i++) {
    if (pcbdata.bom._skippedSet.has(i)) continue;
    var mod = pcbdata.footprints[i];
    if (mod.layer == "F") {
      fp_f++;
    } else {
      fp_b++;
    }
    for (var pad of mod.pads) {
      if (pad.type == "th") {
        pads_th++;
      } else {
        if (pad.layers.includes("F")) {
          pads_f++;
        }
        if (pad.layers.includes("B")) {
          pads_b++;
        }
      }
    }
  }
  document.getElementById("stats-components-front").innerHTML = fp_f;
  document.getElementById("stats-components-back").innerHTML = fp_b;
  document.getElementById("stats-components-total").innerHTML = fp_f + fp_b;
  document.getElementById("stats-groups-front").innerHTML = pcbdata.bom.F.length;
  document.getElementById("stats-groups-back").innerHTML = pcbdata.bom.B.length;
  document.getElementById("stats-groups-total").innerHTML = pcbdata.bom.both.length;
  document.getElementById("stats-smd-pads-front").innerHTML = pads_f;
  document.getElementById("stats-smd-pads-back").innerHTML = pads_b;
  document.getElementById("stats-smd-pads-total").innerHTML = pads_f + pads_b;
  document.getElementById("stats-th-pads").innerHTML = pads_th;
  // 关于区：上游版本徽标（生成器注入 "(fork v2.12)"），去掉括号展示。
  // 自有版本号写死在 HTML，不从生成器注入。
  var version = IBOM.data.ibomVersion() || "";
  var forkLabel = version.replace(/^\((.*)\)$/, "$1").trim();
  var upstreamBadge = document.getElementById("about-upstream-badge");
  if (upstreamBadge && forkLabel) upstreamBadge.textContent = forkLabel;
}

// bomlayout 五态：ibomState.dom.bom-only / left-right|top-bottom / canvas-only-lr|canvas-only-tb；
// canvasDir 只缓存最近方向用于视图切换恢复，不参与布局计算。
function syncBomLayoutSegActive() {
  var layout = IBOM.state.settings.bomlayout;
  function setBtn(id, on) {
    var btn = document.getElementById(id);
    if (!btn) return;
    btn.classList.toggle("seg-active", on);
    btn.setAttribute("aria-checked", String(on));
    btn.disabled = false;
  }
  setBtn("bom-btn", layout === "bom-only");
  setBtn("bc-btn", layout === "left-right" || layout === "top-bottom");
  setBtn("co-btn", layout === "canvas-only-lr" || layout === "canvas-only-tb");
  // 方向组：仅 BOM 时禁用（无画布可排）。
  var lrBtn = document.getElementById("lr-btn");
  var tbBtn = document.getElementById("tb-btn");
  var dirDisabled = layout === "bom-only";
  if (lrBtn) {
    lrBtn.classList.toggle("seg-active", layout === "left-right" || layout === "canvas-only-lr");
    lrBtn.setAttribute("aria-checked", String(layout === "left-right" || layout === "canvas-only-lr"));
    lrBtn.disabled = dirDisabled;
  }
  if (tbBtn) {
    tbBtn.classList.toggle("seg-active", layout === "top-bottom" || layout === "canvas-only-tb");
    tbBtn.setAttribute("aria-checked", String(layout === "top-bottom" || layout === "canvas-only-tb"));
    tbBtn.disabled = dirDisabled;
  }
}

// 视图组成入口：仅 BOM / BOM+PCB / 仅 PCB。
function setViewMode(viewMode) {
  var lastDir = IBOM.state.settings.canvasDir || "left-right";
  var dirSuffix = lastDir === "top-bottom" ? "tb" : "lr";
  switch (viewMode) {
    case "bom-only":
      changeBomLayout("bom-only");
      break;
    case "bom-canvas":
      changeBomLayout(lastDir);
      break;
    case "canvas-only":
      changeBomLayout("canvas-only-" + dirSuffix);
      break;
  }
}

// 排列方向入口：左右 / 上下。BOM+PCB 时直接设置方向；仅 PCB 时也设置方向。
function setCanvasDir(dir) {
  IBOM.state.settings.canvasDir = dir;
  var layout = IBOM.state.settings.bomlayout;
  if (layout === "bom-only") {
    // 仅 BOM 时方向无意义，但记录方向供后续恢复。
    return;
  }
  if (layout === "canvas-only-lr" || layout === "canvas-only-tb") {
    changeBomLayout("canvas-only-" + (dir === "top-bottom" ? "tb" : "lr"));
  } else {
    changeBomLayout(dir);
  }
}

function changeBomLayout(layout) {
  // 记录最近一次方向（BOM+PCB 与 仅PCB 共用），供视图切换恢复。
  if (layout === "left-right" || layout === "top-bottom") {
    IBOM.state.settings.canvasDir = layout;
  } else if (layout === "canvas-only-lr") {
    IBOM.state.settings.canvasDir = "left-right";
  } else if (layout === "canvas-only-tb") {
    IBOM.state.settings.canvasDir = "top-bottom";
  }

  var bot = document.getElementById("bot");
  var bomdiv = document.getElementById("bomdiv");
  var canvasdiv = document.getElementById("canvasdiv");
  var front = document.getElementById("frontcanvas");
  var back = document.getElementById("backcanvas");

  // BOM+PCB 时方向控制 BOM↔PCB，front/back 反向铺满；仅 PCB 时控制 front↔back。
  var showBom = true;
  var showCanvas = true;
  var botDir = "row";
  var canvasDir = "column";
  var canvasOnly = false;

  switch (layout) {
    case "bom-only":
      showCanvas = false;
      break;
    case "left-right":
      botDir = "row"; canvasDir = "column";
      break;
    case "top-bottom":
      botDir = "column"; canvasDir = "row";
      break;
    case "canvas-only-lr":
      canvasOnly = true;
      showBom = false;
      canvasDir = "row";
      break;
    case "canvas-only-tb":
      canvasOnly = true;
      showBom = false;
      canvasDir = "column";
      break;
  }

  // 顶层容器始终为 flex column（顶栏 + 内容区）。
  document.getElementById("topmostdiv").style.display = "flex";
  document.getElementById("topmostdiv").style.height = "100%";

  // BOM 与画布的显隐。
  bomdiv.style.display = showBom ? "" : "none";
  canvasdiv.style.display = showCanvas ? "" : "none";
  front.style.display = showCanvas ? "" : "none";
  back.style.display = showCanvas ? "" : "none";

  // #bot 方向：BOM 与画布的相对排布。仅画布时无 BOM，方向交给 canvasdiv。
  bot.style.flexDirection = canvasOnly ? "column" : botDir;
  var bomRatio = numOr(IBOM.state.settings.bomSplitRatio, 0.5);
  bomRatio = Math.min(0.9, Math.max(0.1, bomRatio));
  if (showBom && showCanvas) {
    bomdiv.style.flex = "0 0 " + (bomRatio * 100) + "%";
    canvasdiv.style.flex = "1 1 0%";
  } else if (showBom) {
    bomdiv.style.flex = "1 1 0%";
    canvasdiv.style.flex = "0 0 0%";
  } else {
    bomdiv.style.flex = "0 0 0%";
    canvasdiv.style.flex = "1 1 0%";
  }

  // #canvasdiv 方向：顶层/底层画布的相对排布。
  canvasdiv.style.flexDirection = canvasDir;
  var canvasRatio = numOr(IBOM.state.settings.canvasSplitRatio, 0.5);
  canvasRatio = Math.min(0.9, Math.max(0.1, canvasRatio));
  front.style.flex = "0 0 " + (canvasRatio * 100) + "%";
  back.style.flex = "1 1 0%";

  IBOM.state.settings.bomlayout = layout;
  IBOM.storage.write("bomlayout", layout);
  syncBomLayoutSegActive();
  changeCanvasLayout(IBOM.state.settings.canvaslayout);
  setupSplitters(showBom && showCanvas);
}

function numOr(v, d) {
  return typeof v === "number" && isFinite(v) ? v : d;
}

// ---- 自实现分栏拖拽（不引入第三方依赖）----
// 两处可拖：BOM↔PCB（#bot 内）与 顶层↔底层（#canvasdiv 内）。
// 拖拽调整第一个面板的 flex-basis 百分比（bomSplitRatio / canvasSplitRatio）。
function setupSplitters(showBomCanvas) {
  // 清理旧 gutter，重建（幂等）。
  removeGutter(document.getElementById("bot"));
  removeGutter(document.getElementById("canvasdiv"));

  // 1) BOM↔PCB gutter：仅当 BOM 与 PCB 同时显示。
  if (showBomCanvas) {
    createGutter(document.getElementById("bot"), "bot",
      function (ratio) {
        IBOM.state.settings.bomSplitRatio = ratio;
        IBOM.storage.write("bomSplitRatio", ratio);
      });
  }

  // 2) 顶层↔底层 gutter：仅当 FB 模式（两层同时显示）。
  if (IBOM.state.settings.canvaslayout === "FB") {
    createGutter(document.getElementById("canvasdiv"), "canvas",
      function (ratio) {
        IBOM.state.settings.canvasSplitRatio = ratio;
        IBOM.storage.write("canvasSplitRatio", ratio);
      });
  }
}

function removeGutter(container) {
  if (!container) return;
  for (var i = 0; i < container.childNodes.length; i++) {
    var n = container.childNodes[i];
    if (n.classList && n.classList.contains("split-gutter")) {
      container.removeChild(n);
      return;
    }
  }
}

// 在 container 的 flex 第一、二子项之间插入可拖拽 gutter。
// setRatio 回调接收拖拽后的第一子项占比 [0.1, 0.9]。
function createGutter(container, key, setRatio) {
  var first = container.children[0];
  var second = container.children[1];
  if (!first || !second) return;

  var gutter = document.createElement("div");
  gutter.className = "split-gutter ant-splitter-bar ant-splitter-bar-dragger";
  gutter.setAttribute("data-split", key);

  // 方向：容器 flexDirection 是 row → 水平拖（ew-resize），column → 垂直拖（ns-resize）。
  function isRow() {
    return getComputedStyle(container).flexDirection === "row";
  }
  gutter.setAttribute("data-direction", isRow() ? "row" : "column");

  function onDown(e) {
    e.preventDefault();
    gutter.classList.add("dragging");
    gutter.setAttribute("data-direction", isRow() ? "row" : "column");
    var rect = container.getBoundingClientRect();
    var row = isRow();
    var total = row ? rect.width : rect.height;
    if (total <= 0) return;

    function onMove(ev) {
      ev.preventDefault();
      var pos = row ? ev.clientX - rect.left : ev.clientY - rect.top;
      var ratio = pos / total;
      ratio = Math.min(0.9, Math.max(0.1, ratio));
      first.style.flex = "0 0 " + (ratio * 100) + "%";
      second.style.flex = "1 1 0%";
      scheduleRefsBadges();  // 列宽变了，+N 徽标要跟着重测
    }

    function cleanup() {
      document.removeEventListener("pointermove", onMove);
      document.removeEventListener("pointerup", onUp);
      document.removeEventListener("pointercancel", onCancel);
      gutter.classList.remove("dragging");
    }

    function onUp(ev) {
      cleanup();
      // 提交最终比例。
      var r = container.getBoundingClientRect();
      var row2 = isRow();
      var total2 = row2 ? r.width : r.height;
      if (total2 > 0) {
        var pos2 = row2 ? ev.clientX - r.left : ev.clientY - r.top;
        var ratio2 = Math.min(0.9, Math.max(0.1, pos2 / total2));
        setRatio(ratio2);
      }
      IBOM.render.renderNow("all", "size");
      updateRefsBadges();
    }

    // pointercancel 没有提交语义：只清理，不写比例。
    function onCancel() { cleanup(); }

    document.addEventListener("pointermove", onMove);
    document.addEventListener("pointerup", onUp);
    document.addEventListener("pointercancel", onCancel);
  }

  // 双击复位到默认对半分栏（与 Ant Splitter onDraggerDoubleClick 的
  // reset 示例一致）：先写入默认比例，再让画布按新尺寸重排。
  gutter.addEventListener("dblclick", function(e) {
    e.preventDefault();
    first.style.flex = "0 0 50%";
    second.style.flex = "1 1 0%";
    setRatio(0.5);
    IBOM.render.renderNow("all", "size");
    updateRefsBadges();
  });

  // touch-action:none 已声明由脚本接管手势；必须监听 Pointer Events，
  // 否则触屏下 PEP 会屏蔽合成的 mousedown，分栏拖不动。
  gutter.addEventListener("pointerdown", onDown);
  container.insertBefore(gutter, second);
}

function changeBomMode(mode) {
  var modeChanged = mode !== IBOM.state.settings.bommode;
  syncBomModeSeg(mode);
  var chkbxs = document.getElementsByClassName("visibility_checkbox");

  switch (mode) {
    case 'grouped':
      for (var i = 0; i < chkbxs.length; i++) {
        chkbxs[i].disabled = false;
      }
      break;
    case 'ungrouped':
      for (var i = 0; i < chkbxs.length; i++) {
        chkbxs[i].disabled = false;
      }
      break;
    case 'netlist':
      for (var i = 0; i < chkbxs.length; i++) {
        chkbxs[i].disabled = true;
      }
  }

  // 「只勾选搜到的」开关任意 BOM 模式都可在设置侧栏切换；实际写入收窄只在
  // grouped 模式生效（见 createCheckboxHandlers），此处不再禁用控件。

  IBOM.storage.write("bommode", mode);
  if (modeChanged) {
    IBOM.state.settings.bommode = mode;
    ibomState.sort.bomSortFunction = null;
    ibomState.sort.currentSortColumn = null;
    ibomState.sort.currentSortOrder = null;
    clearHighlightedFootprints();
    populateBomTable();
  }
  // 同模式重入只同步按钮/勾选态与存储，不重建表格；真正需要刷新请显式调
  // populateBomTable()，不要再借同模式 changeBomMode 当 refresh 用。
}

function focusRefLookupField() {
  IBOM.util.focusInputField(document.getElementById("reflookup"));
}

// 统一"置位并触发 onchange"尾段（toggle 与 check 共用，保留各自定位差异）。
function setCheckboxAndNotify(checkbox, checked) {
  checkbox.checked = checked;
  checkbox.indeterminate = false;
  checkbox.onchange();
}

function toggleBomCheckbox(bomrowid, checkboxnum) {
  // Alt+1..9 是 1-based 快捷键。
  if (!bomrowid || checkboxnum < 1 || checkboxnum > IBOM.state.settings.checkboxes.length) {
    return;
  }
  var bomrow = document.getElementById(bomrowid);
  if (!bomrow) return;
  // 隐藏列不进 DOM，固定 childNodes 索引会落到别的列；按类型选择器取第 N 个勾选框。
  var checkbox = bomrow.querySelectorAll("td.bom-checkbox input")[checkboxnum - 1];
  if (!checkbox) return;
  setCheckboxAndNotify(checkbox, !checkbox.checked);
}

function checkBomCheckbox(bomrowid, checkboxname) {
  var checkboxnum = 0;
  while (checkboxnum < IBOM.state.settings.checkboxes.length &&
    IBOM.state.settings.checkboxes[checkboxnum].toLowerCase() != checkboxname.toLowerCase()) {
    checkboxnum++;
  }
  if (!bomrowid || checkboxnum >= IBOM.state.settings.checkboxes.length) {
    return;
  }
  var bomrow = document.getElementById(bomrowid);
  if (!bomrow) return;
  var checkbox = bomrow.querySelectorAll("td.bom-checkbox input")[checkboxnum];
  if (!checkbox) return;
  setCheckboxAndNotify(checkbox, true);
}

function setBomCheckboxes(value, skipRebuild) {
  IBOM.storage.write("bomCheckboxes", value);
  IBOM.state.settings.checkboxes = IBOM.pure.parseCheckboxList(value);
  prepCheckboxes();
  updateCheckboxColumnsSummary();
  setMarkWhenChecked(IBOM.state.settings.markWhenChecked, skipRebuild);
}

// ---- 画布右键菜单的 BOM 侧 API（render.js 通过 IBOM.ibomState.dom.bom 调用）----
// refs = [[label, index], ...]，与 BOM 行 _references / checkboxStoredRefs 同形。

// 汇总一组位号的规格/封装/数量。合并态行即整组；展开态命中单个位号时
// 用其所在 BOM 行还原整组信息，保证两种模式显示一致。
function describeRefs(refs) {
  if (!refs || !refs.length) return null;
  var valueIndex = config.fields.indexOf("Value");
  var footprintIndex = config.fields.indexOf("Footprint");
  var values = new Set(), footprints = new Set();
  for (var r of refs) {
    var fields = pcbdata.bom.fields[r[1]] || [];
    if (valueIndex >= 0 && fields[valueIndex]) values.add(String(fields[valueIndex]));
    if (footprintIndex >= 0 && fields[footprintIndex]) footprints.add(String(fields[footprintIndex]));
  }
  return {
    refs: refs,
    labels: refs.map(function (r) { return r[0]; }),
    value: Array.from(values).join(", "),
    footprint: Array.from(footprints).join(", "),
    quantity: refs.length,
  };
}

// 按位号在画布上找到其 BOM 行：建表时已建 index → group 索引，O(1) 反查。
function refsForFootprintIndex(index) {
  var group = ibomState.highlight.footprintIndexToRefs.get(index);
  if (group) return group;
  return [[pcbdata.footprints[index] ? pcbdata.footprints[index].ref : String(index), index]];
}

// 网络信息：焊盘数 + 走线段数（按当前层，与 netHitScan 口径一致）。
// 伪网络组只有无网络铜焊盘，没有走线/铜皮可统计。
function netStats(net, layer) {
  var pseudo = (net === IBOM.render.NO_NET_COPPER);
  var pads = 0;
  for (var fp of pcbdata.footprints) {
    for (var p of fp.pads) {
      var match = pseudo ? (IBOM.render.netKeyForPad(p) === net) : (p.net === net);
      if (match && (!layer || (p.layers || []).includes(layer))) pads++;
    }
  }
  var tracks = 0;
  if (!pseudo) {
    for (var t of IBOM.data.tracksOn(layer)) if (t.net === net) tracks++;
  }
  return { pads: pads, tracks: tracks, layer: layer || "" };
}

// 命中 pad 时反查所属元件与引脚号（padnumbers 旁路按坐标索引）。
function padIdentityAt(net, layer, x, y) {
  var pseudo = (net === IBOM.render.NO_NET_COPPER);
  var hit = null;
  for (var i = 0; i < pcbdata.footprints.length; i++) {
    var fp = pcbdata.footprints[i];
    for (var p of fp.pads) {
      var match = pseudo ? (IBOM.render.netKeyForPad(p) === net) : (p.net === net);
      if (!match || (layer && (!p.layers || p.layers.indexOf(layer) === -1))) continue;
      if (!IBOM.render.pointWithinPad(x, y, p)) continue;
      var entries = (typeof padnumbers !== "undefined" && padnumbers) ? padnumbers[fp.ref] : null;
      var num = IBOM.pure.nearestPadNumber(entries, p.pos);
      hit = { ref: fp.ref, number: num };
      break;
    }
    if (hit) break;
  }
  return hit;
}

// 批量设置一组位号在某个勾选列的状态，复用单一真相：checkboxStoredRefs。
// checked=false 时从该列的存储集合中删除，不做整组 onchange 的 DOM 副作用。
function setRefsCheckboxState(checkbox, refs, checked) {
  if (!checkbox || !refs || !refs.length) return;
  var refsSet = getStoredCheckboxRefs(checkbox);
  var value = IBOM.pure.applyCheckboxRefs(refsSet, refs.map(function (r) { return r[1]; }), checked);
  IBOM.state.settings.checkboxStoredRefs[checkbox] = value;
  IBOM.storage.write("checkbox_" + checkbox, value);
  if (checkbox === IBOM.state.settings.markWhenChecked) {
    for (var r2 of refs) {
      if (checked) IBOM.state.markedFootprints.add(r2[1]);
      else IBOM.state.markedFootprints.delete(r2[1]);
    }
    IBOM.render.renderNow("all", "highlight");
  }
  // 同步 BOM 行 checkbox 三态与 .checked 样式，不整表重建。
  for (var row of bombody.childNodes) {
    if (!row._references) continue;
    var idx = IBOM.state.settings.checkboxes.indexOf(checkbox);
    var inputs = row.querySelectorAll("td.bom-checkbox input");
    if (!inputs.length) continue;
    if (inputs[idx]) setBomCheckboxState(checkbox, inputs[idx], row._references);
    if (checkbox === IBOM.state.settings.markWhenChecked) {
      row.classList.toggle("checked", getCheckboxState(checkbox, row._references) === "checked");
      renderRefsCell(row.querySelector("td.references"), row._references);
    }
  }
  updateCheckboxStats(checkbox);
  IBOM.events.emitEvent(IBOM.EVENT_TYPES.CHECKBOX_CHANGE_EVENT, {
    checkbox: checkbox, refs: refs, state: checked ? "checked" : "unchecked",
  });
}

// 批量设置一组位号在全部勾选列中的勾选（次级菜单「全选/取消全选」入口）。
function setRefsAllCheckboxes(refs, checked) {
  for (var checkbox of IBOM.state.settings.checkboxes) {
    setRefsCheckboxState(checkbox, refs, checked);
  }
}

// 清除一组位号在全部勾选列中的勾选，复用批量入口。
function clearRefsAllCheckboxes(refs) {
  setRefsAllCheckboxes(refs, false);
}

function setMarkWhenChecked(value, skipRebuild) {
  IBOM.storage.write("markWhenChecked", value);
  IBOM.state.settings.markWhenChecked = value;
  IBOM.state.markedFootprints.clear();
  for (var ref of (value ? getStoredCheckboxRefs(value) : [])) {
    IBOM.state.markedFootprints.add(ref);
  }
  // 初始化路径由紧随其后的 changeBomLayout→changeCanvasLayout 统一建表，
  // 跳过这里的重复构建（716 行 BOM 表原本会被完整构建两次）。
  if (!skipRebuild) {
    populateBomTable(true);  // 行内标记态变化，必须同步重建
  }
  IBOM.render.renderNow("all", "highlight");
}

function prepCheckboxes() {
  var table = document.getElementById("checkbox-stats");
  while (table.childElementCount > 1) {
    table.removeChild(table.lastChild);
  }
  if (IBOM.state.settings.checkboxes.length) {
    table.style.display = "";
  } else {
    table.style.display = "none";
  }
  for (var checkbox of IBOM.state.settings.checkboxes) {
    var tr = document.createElement("TR");
    var td = document.createElement("TD");
    // 自定义列名来自设置文件/localStorage，必须走 textContent 防 XSS。
    td.textContent = checkbox;
    tr.appendChild(td);
    td = document.createElement("TD");
    td.id = "checkbox-stats-" + checkbox;
    var progressbar = document.createElement("div");
    progressbar.classList.add("bar", "ant-progress", "ant-progress-line", "ant-progress-bg");
    td.appendChild(progressbar);
    var text = document.createElement("div");
    text.classList.add("text");
    td.appendChild(text);
    tr.appendChild(td);
    table.appendChild(tr);
    updateCheckboxStats(checkbox);
  }
}

// 列串统一口径：标记列始终排在最前并加「标记·」前缀，其余保持原顺序；
// 省略交给 .text-ellipsis（单行 + title 全文），不在 JS 里截断字符串。
function formatCheckboxColumnList(names, mark) {
  var ordered = [];
  if (mark && names.indexOf(mark) >= 0) {
    ordered.push(IBOM.i18n.text("menu.checkboxColumnsMarkShort") + "·" + mark);
  }
  for (var n of names) if (n !== mark) ordered.push(n);
  return ordered.length ? ordered.join(", ") : IBOM.i18n.text("menu.checkboxColumnsNone");
}

// BOM 勾选列摘要：设置行只读显示当前列串与标记列，点击「编辑」打开弹窗。
// 单一写入口仍是 setBomCheckboxes / setMarkWhenChecked，本函数只做呈现。
function updateCheckboxColumnsSummary() {
  var el = document.getElementById("checkboxColumnsSummary");
  if (!el) return;
  var text = formatCheckboxColumnList(IBOM.state.settings.checkboxes || [],
    IBOM.state.settings.markWhenChecked);
  el.textContent = text;
  el.setAttribute("data-ant-tip", text);
}

function refreshMarkWhenCheckedSeg() {
  updateCheckboxColumnsSummary();
  if (ibomState.ui.cbEditor) {
    renderCheckboxEditorRows();
    localizeCheckboxEditorChrome();
  }
}

// ---- BOM 勾选列编辑弹窗（复用 openRefsPopup 的 Ant Modal 骨架）-------------
// draft 只在点「确定」时提交，取消/ESC/点遮罩一律丢弃；不做中间态写存储。
ibomState.ui.cbEditor = null;         // { overlay, panel, rows, markId, originalNames, returnFocus }
ibomState.ui.cbEditorSeq = 0;

function checkboxEditorDraftRow(name, origName) {
  return { id: "cbcol-" + (++ibomState.ui.cbEditorSeq), name: name, origName: origName };
}

function openCheckboxColumnsEditor() {
  closeCheckboxColumnsEditor();
  closeFloatLayers();
  var previousFocus = document.activeElement;
  var rows = (IBOM.state.settings.checkboxes || []).map(function (n) {
    return checkboxEditorDraftRow(n, n);
  });
  var markName = IBOM.state.settings.markWhenChecked;
  var markId = null;
  for (var r of rows) if (r.name === markName) markId = r.id;
  ibomState.ui.cbEditor = {
    rows: rows, markId: markId,
    originalNames: (IBOM.state.settings.checkboxes || []).slice(),
    returnFocus: previousFocus
  };

  var overlay = document.createElement("div");
  overlay.id = "cb-editor-popup";
  overlay.addEventListener("click", function (e) {
    if (e.target === overlay) closeCheckboxColumnsEditor();
  });
  var panel = document.createElement("div");
  panel.className = "cb-editor-panel";
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-modal", "true");
  panel.setAttribute("tabindex", "-1");

  var header = document.createElement("div");
  header.className = "cb-editor-header";
  var title = document.createElement("span");
  title.className = "cb-editor-title";
  title.textContent = IBOM.i18n.text("menu.checkboxColumnsTitle");
  var closeX = document.createElement("button");
  closeX.type = "button";
  closeX.className = "settings-close";
  closeX.textContent = "✕";
  closeX.setAttribute("aria-label", IBOM.i18n.text("menu.close"));
  closeX.addEventListener("click", closeCheckboxColumnsEditor);
  header.appendChild(title);
  header.appendChild(closeX);
  panel.appendChild(header);

  var hint = document.createElement("div");
  hint.className = "cb-editor-hint";
  panel.appendChild(hint);

  var list = document.createElement("div");
  list.className = "cb-editor-list";
  panel.appendChild(list);

  var addRow = document.createElement("div");
  addRow.className = "cb-editor-add";
  var add = document.createElement("button");
  add.type = "button";
  add.className = "cb-editor-link";
  add.addEventListener("click", function () {
    var row = checkboxEditorDraftRow("", null);
    ibomState.ui.cbEditor.rows.push(row);
    renderCheckboxEditorRows();
    var input = list.querySelector('[data-row-id="' + row.id + '"] .cb-editor-name');
    if (input) input.focus();
  });
  addRow.appendChild(add);
  panel.appendChild(addRow);

  var err = document.createElement("div");
  err.className = "cb-editor-error";
  err.setAttribute("role", "alert");
  panel.appendChild(err);

  var preview = document.createElement("div");
  preview.className = "cb-editor-preview text-ellipsis";
  panel.appendChild(preview);

  var footer = document.createElement("div");
  footer.className = "cb-editor-footer";
  var cancel = document.createElement("button");
  cancel.type = "button";
  cancel.className = "ant-btn";
  cancel.textContent = IBOM.i18n.text("menu.colorCancel");
  cancel.addEventListener("click", closeCheckboxColumnsEditor);
  var confirm = document.createElement("button");
  confirm.type = "button";
  confirm.className = "ant-btn ant-btn-primary";
  confirm.textContent = IBOM.i18n.text("menu.colorConfirm");
  confirm.addEventListener("click", commitCheckboxColumnsEditor);
  footer.appendChild(cancel);
  footer.appendChild(confirm);
  panel.appendChild(footer);

  overlay.appendChild(panel);
  document.getElementById("topmostdiv").appendChild(overlay);
  ibomState.ui.cbEditor.overlay = overlay;
  ibomState.ui.cbEditor.panel = panel;
  ibomState.ui.cbEditor.err = err;
  localizeCheckboxEditorChrome();
  renderCheckboxEditorRows();
  window.addEventListener("keydown", checkboxEditorKeydown, true);
  closeX.focus();
}

function localizeCheckboxEditorChrome() {
  if (!ibomState.ui.cbEditor || !ibomState.ui.cbEditor.panel) return;
  var p = ibomState.ui.cbEditor.panel;
  p.querySelector(".cb-editor-title").textContent = IBOM.i18n.text("menu.checkboxColumnsTitle");
  p.querySelector(".cb-editor-hint").textContent = IBOM.i18n.text("menu.checkboxColumnsHint");
  p.querySelector(".cb-editor-add .cb-editor-link").textContent = "+ " + IBOM.i18n.text("menu.checkboxColumnsAdd");
  var btns = p.querySelectorAll(".cb-editor-footer .ant-btn");
  if (btns[0]) btns[0].textContent = IBOM.i18n.text("menu.colorCancel");
  if (btns[1]) btns[1].textContent = IBOM.i18n.text("menu.colorConfirm");
  updateCheckboxEditorPreview();
}

function renderCheckboxEditorRows() {
  if (!ibomState.ui.cbEditor) return;
  var list = ibomState.ui.cbEditor.panel.querySelector(".cb-editor-list");
  list.textContent = "";
  ibomState.ui.cbEditor.rows.forEach(function (row, index) {
    var item = document.createElement("div");
    item.className = "cb-editor-item";
    item.setAttribute("data-row-id", row.id);

    var name = document.createElement("input");
    name.type = "text";
    name.className = "ant-input cb-editor-name";
    name.value = row.name;
    name.setAttribute("aria-label", IBOM.i18n.text("menu.bomCheckboxes"));
    name.addEventListener("input", function () {
      row.name = name.value;
      ibomState.ui.cbEditor.err.textContent = "";
      updateCheckboxEditorPreview();
    });

    // 标记列是「至多一列」的单选语义：用真 Ant Radio（input[type=radio] +
    // .ant-radio-inner），不用 Switch/Checkbox——后者都表达多列可开，且会出现
    // 「开一列自动关另一列」的反直觉联动。再点一次可清除（Ant 原生 Radio 不可反选）。
    var markOn = ibomState.ui.cbEditor.markId === row.id;
    var mark = document.createElement("label");
    mark.className = "ant-radio cb-editor-mark" + (markOn ? " cb-editor-mark-on" : "");
    mark.setAttribute("data-ant-tip", IBOM.i18n.text("menu.markWhenChecked"));
    var markInput = document.createElement("input");
    markInput.type = "radio";
    markInput.name = "cb-editor-mark";
    markInput.checked = markOn;
    markInput.setAttribute("aria-label", IBOM.i18n.text("menu.markWhenChecked"));
    var markInner = document.createElement("span");
    markInner.className = "ant-radio-inner";
    mark.appendChild(markInput);
    mark.appendChild(markInner);
    mark.addEventListener("click", function (e) {
      // 由 draft 单向驱动 UI：不让原生 radio 先改 checked 再和 state 分叉。
      e.preventDefault();
      ibomState.ui.cbEditor.markId = ibomState.ui.cbEditor.markId === row.id ? null : row.id;
      renderCheckboxEditorRows();
    });
    // 键盘方向键在 radio group 内移动会只发 change、不发 click，需同步回 draft。
    markInput.addEventListener("change", function () {
      if (ibomState.ui.cbEditor.markId !== row.id) {
        ibomState.ui.cbEditor.markId = row.id;
        renderCheckboxEditorRows();
      }
    });

    var up = document.createElement("button");
    up.type = "button";
    up.className = "cb-editor-move";
    up.textContent = "↑";
    up.disabled = index === 0;
    up.setAttribute("aria-label", "↑");
    up.addEventListener("click", function () { moveCheckboxEditorRow(row.id, -1); });

    var down = document.createElement("button");
    down.type = "button";
    down.className = "cb-editor-move";
    down.textContent = "↓";
    down.disabled = index === ibomState.ui.cbEditor.rows.length - 1;
    down.setAttribute("aria-label", "↓");
    down.addEventListener("click", function () { moveCheckboxEditorRow(row.id, 1); });

    var del = document.createElement("button");
    del.type = "button";
    del.className = "cb-editor-delete";
    del.textContent = "✕";
    del.setAttribute("aria-label", IBOM.i18n.text("menu.close"));
    del.addEventListener("click", function () {
      ibomState.ui.cbEditor.rows = ibomState.ui.cbEditor.rows.filter(function (r) { return r.id !== row.id; });
      if (ibomState.ui.cbEditor.markId === row.id) ibomState.ui.cbEditor.markId = null;
      renderCheckboxEditorRows();
    });

    item.appendChild(up);
    item.appendChild(down);
    item.appendChild(name);
    item.appendChild(mark);
    item.appendChild(del);
    list.appendChild(item);
  });
  updateCheckboxEditorPreview();
}

function moveCheckboxEditorRow(id, delta) {
  var nextRows = IBOM.pure.moveRowIndex(ibomState.ui.cbEditor.rows, id, delta);
  if (nextRows === ibomState.ui.cbEditor.rows) return;
  ibomState.ui.cbEditor.rows = nextRows;
  renderCheckboxEditorRows();
  var moved = ibomState.ui.cbEditor.panel.querySelector('[data-row-id="' + id + '"] .cb-editor-move');
  if (moved && delta < 0) moved.focus();
  else {
    var list = ibomState.ui.cbEditor.panel.querySelectorAll('[data-row-id="' + id + '"] .cb-editor-move');
    if (list[1]) list[1].focus();
  }
}

function updateCheckboxEditorPreview() {
  if (!ibomState.ui.cbEditor || !ibomState.ui.cbEditor.panel) return;
  var preview = ibomState.ui.cbEditor.panel.querySelector(".cb-editor-preview");
  if (!preview) return;
  var names = ibomState.ui.cbEditor.rows.map(function (r) { return r.name.trim(); }).filter(Boolean);
  var markRow = ibomState.ui.cbEditor.rows.find(function (r) { return r.id === ibomState.ui.cbEditor.markId; });
  var markName = markRow ? markRow.name.trim() : "";
  var text = IBOM.i18n.text("menu.checkboxColumnsPreview") + ": " +
    formatCheckboxColumnList(names, markName);
  preview.textContent = text;
  preview.setAttribute("data-ant-tip", text);  // 省略后用 tooltip 看全名
}

function commitCheckboxColumnsEditor() {
  if (!ibomState.ui.cbEditor) return;
  var rows = ibomState.ui.cbEditor.rows;
  var names = rows.map(function (r) { return r.name.trim(); });
  var i18n = IBOM.i18n.text;
  if (names.some(function (n) { return !n; })) {
    ibomState.ui.cbEditor.err.textContent = i18n("menu.checkboxColumnsErrEmpty");
    return;
  }
  if (names.some(function (n) { return n.indexOf(",") >= 0 || n.indexOf("，") >= 0; })) {
    ibomState.ui.cbEditor.err.textContent = i18n("menu.checkboxColumnsErrComma");
    return;
  }
  var seen = Object.create(null);
  for (var n of names) {
    var key = n.toLowerCase();
    if (seen[key]) {
      ibomState.ui.cbEditor.err.textContent = i18n("menu.checkboxColumnsErrDup");
      return;
    }
    seen[key] = true;
  }
  var markRow = rows.find(function (r) { return r.id === ibomState.ui.cbEditor.markId; });
  var markName = markRow ? markRow.name.trim() : "";

  // 先快照全部旧列的勾选数据，再统一写入：支持改名/交换名而不互相覆盖。
  var snapshot = Object.create(null);
  for (var old of ibomState.ui.cbEditor.originalNames) {
    var v = IBOM.state.settings.checkboxStoredRefs[old];
    if (v === undefined) v = IBOM.storage.read("checkbox_" + old);
    snapshot[old] = v || "";
  }
  var finalSet = Object.create(null);
  for (var f of names) finalSet[f] = true;
  // 删除/改名后不再存在的旧列：清空其存储键与缓存。
  for (var old2 of ibomState.ui.cbEditor.originalNames) {
    if (!finalSet[old2]) {
      IBOM.storage.write("checkbox_" + old2, "");
      delete IBOM.state.settings.checkboxStoredRefs[old2];
    }
  }
  // 新列按 draft 顺序写入（新列为原始名 null，数据为空）。
  for (var row of rows) {
    var value = row.origName ? (snapshot[row.origName] || "") : "";
    IBOM.storage.write("checkbox_" + row.name.trim(), value);
    IBOM.state.settings.checkboxStoredRefs[row.name.trim()] = value;
  }

  // 让 setBomCheckboxes 内部那次 setMarkWhenChecked 直接用新标记列，避免双重重绘。
  IBOM.state.settings.markWhenChecked = markName;
  setBomCheckboxes(names.join(","));
  closeCheckboxColumnsEditor();
}

function checkboxEditorKeydown(e) {
  if (!ibomState.ui.cbEditor) return;
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    closeCheckboxColumnsEditor();
    return;
  }
  if (e.key === "Tab") {
    var focusables = ibomState.ui.cbEditor.panel.querySelectorAll(
      'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])');
    if (!focusables.length) return;
    var first = focusables[0], last = focusables[focusables.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault(); last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault(); first.focus();
    }
  }
}

function closeCheckboxColumnsEditor() {
  if (!ibomState.ui.cbEditor) return;
  window.removeEventListener("keydown", checkboxEditorKeydown, true);
  if (ibomState.ui.cbEditor.overlay && ibomState.ui.cbEditor.overlay.parentNode) {
    ibomState.ui.cbEditor.overlay.parentNode.removeChild(ibomState.ui.cbEditor.overlay);
  }
  var focus = ibomState.ui.cbEditor.returnFocus;
  ibomState.ui.cbEditor = null;
  if (focus && focus.focus) focus.focus();
}

// 主题/语言三态 Segmented：与高亮第一引脚同构，构建一次，语言切换经
// applyToDom 刷新 data-i18n 文案。
function populateTriSeg(containerId, options, currentValue, onPick, ariaKey) {
  var container = document.getElementById(containerId);
  if (!container || container.dataset.built) return;
  container.dataset.built = "1";
  var group = document.createElement("div");
  group.className = "mark-when-segmented";
  group.setAttribute("role", "radiogroup");
  group.setAttribute("aria-label", IBOM.i18n.text(ariaKey));
  for (let [value, i18nKey] of options) {
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "seg-btn";
    btn.setAttribute("role", "radio");
    btn.dataset.value = value;
    btn.setAttribute("data-i18n", i18nKey);
    btn.textContent = IBOM.i18n.text(i18nKey);
    btn.onclick = function () { onPick(value); };
    group.appendChild(btn);
  }
  container.appendChild(group);
  refreshTriSeg(containerId, currentValue());
  updateSegThumb(group, false);
}

function refreshTriSeg(containerId, currentValue) {
  var group = document.querySelector("#" + containerId + " .mark-when-segmented");
  if (!group) return;
  for (var btn of group.querySelectorAll(".seg-btn")) {
    var on = btn.dataset.value === currentValue;
    btn.classList.toggle("seg-active", on);
    btn.setAttribute("aria-checked", String(on));
  }
  if (group.dataset.segThumbReady === "1") updateSegThumb(group, true);
}

function populateThemeSeg() {
  populateTriSeg("themeSeg", [
    ["system", "menu.theme.system"],
    ["light", "menu.theme.light"],
    ["dark", "menu.theme.dark"],
  ], function () { return IBOM.state.settings.themeMode || "system"; },
    function (v) { IBOM.bom.setTheme(v); }, "menu.colorTheme");
}

function populateLanguageSeg() {
  populateTriSeg("languageSeg", [
    ["system", "menu.language.system"],
    ["zh-CN", "menu.language.zh_cn"],
    ["en", "menu.language.en"],
  ], function () { return IBOM.state.settings.language || "system"; },
    function (v) { IBOM.i18n.setLanguage(v); }, "menu.language");
}

// 高亮第一引脚：Segmented 单选组合（不高亮/始终/选中时）。选项是静态三项，
// 构建一次即可；语言切换经 applyToDom 刷新 data-i18n 文案。
const HIGHLIGHT_PIN1_OPTIONS = [
  ["none", "menu.pin1.none"],
  ["all", "menu.pin1.all"],
  ["selected", "menu.pin1.selected"],
];

function populateHighlightPin1Seg() {
  var container = document.getElementById("highlightPin1Container");
  if (!container || container.dataset.built) return;
  container.dataset.built = "1";

  var group = document.createElement("div");
  group.className = "mark-when-segmented";
  group.setAttribute("role", "radiogroup");
  group.setAttribute("aria-label", IBOM.i18n.text("menu.highlightPin1"));

  for (let [value, i18nKey] of HIGHLIGHT_PIN1_OPTIONS) {
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "seg-btn";
    btn.setAttribute("role", "radio");
    btn.dataset.value = value;
    btn.setAttribute("data-i18n", i18nKey);
    btn.textContent = IBOM.i18n.text(i18nKey);
    // let 绑定 value：每次迭代独立，闭包不共享循环末项（同 var 陷阱）。
    btn.onclick = function () { setHighlightPin1(value); };
    group.appendChild(btn);
  }
  container.appendChild(group);
  refreshHighlightPin1Seg();
  updateSegThumb(group, false);
}

// 选中态回刷：按 state.settings.highlightpin1 同步 .seg-active。
function refreshHighlightPin1Seg() {
  var group = document.querySelector("#highlightPin1Container .mark-when-segmented");
  if (!group) return;
  var cur = IBOM.state.settings.highlightpin1;
  for (var btn of group.querySelectorAll(".seg-btn")) {
    var on = btn.dataset.value === cur;
    btn.classList.toggle("seg-active", on);
    btn.setAttribute("aria-checked", String(on));
  }
}

function updateCheckboxStats(checkbox) {
  var checked = getStoredCheckboxRefs(checkbox).size;
  var total = pcbdata.footprints.length - pcbdata.bom.skipped.length;
  var percent = checked * 100.0 / total;
  var td = document.getElementById("checkbox-stats-" + checkbox);
  td.firstChild.style.width = percent + "%";
  td.lastChild.innerHTML = checked + "/" + total + " (" + Math.round(percent) + "%)";
}

function constrain(number, min, max) {
  return Math.min(Math.max(parseInt(number), min), max);
}

