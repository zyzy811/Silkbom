// 旧格式存的是位号字符串，新格式存数字索引；一次性建索引，避免每次读取
// 勾选列都对全部 footprints 做线性 find（与 initUtils 同一类热点）。
ibomState.filter.footprintRefToIndex = null;
function refIndexByName(ref) {
  if (!ibomState.filter.footprintRefToIndex) {
    ibomState.filter.footprintRefToIndex = new Map();
    for (var i = 0; i < pcbdata.footprints.length; i++) {
      var name = pcbdata.footprints[i].ref;
      if (!ibomState.filter.footprintRefToIndex.has(name)) ibomState.filter.footprintRefToIndex.set(name, i);
    }
  }
  return ibomState.filter.footprintRefToIndex.has(ref) ? ibomState.filter.footprintRefToIndex.get(ref) : -1;
}

function getStoredCheckboxRefs(checkbox) {
  if (!(checkbox in IBOM.state.settings.checkboxStoredRefs)) {
    var val = IBOM.storage.read("checkbox_" + checkbox);
    IBOM.state.settings.checkboxStoredRefs[checkbox] = val ? val : "";
  }
  return new Set(IBOM.pure.parseCheckboxCsv(
    IBOM.state.settings.checkboxStoredRefs[checkbox], refIndexByName));
}

function getCheckboxState(checkbox, references) {
  return IBOM.pure.checkboxState(
    getStoredCheckboxRefs(checkbox),
    references.map(function (r) { return r[1]; })
  );
}

function setBomCheckboxState(checkbox, element, references) {
  var state = getCheckboxState(checkbox, references);
  element.checked = (state == "checked");
  element.indeterminate = (state == "indeterminate");
}

function createCheckboxHandlers(input, checkbox, references, row) {
  var clickHandler = () => {
    var refsSet = getStoredCheckboxRefs(checkbox);
    var markWhenChecked = IBOM.state.settings.markWhenChecked == checkbox;
    // 写入目标：默认整组；「仅对命中项勾选」开启且筛选激活时收窄到命中子集。
    // 三态显示仍对整组计算（getCheckboxState），与 AG Grid groupSelectsFiltered 一致。
    var writeRefs = (IBOM.state.settings.groupSelectsFiltered &&
                     IBOM.state.settings.bommode === "grouped" && isFilterActive())
      ? matchingRefs(references)
      : references;
    var eventArgs = {
      checkbox: checkbox,
      refs: references,
    }
    // 存储集合增删收敛到单一真相变换；markWhenChecked 联动与 UI 副作用按
    // 路径差异保留在分支内。
    var writeIndices = writeRefs.map(function (r) { return r[1]; });
    var storedCsv = IBOM.pure.applyCheckboxRefs(refsSet, writeIndices, input.checked);
    if (input.checked) {
      if (markWhenChecked) {
        row.classList.add("checked");
        for (var ref of writeIndices) {
          IBOM.state.markedFootprints.add(ref);
        }
        IBOM.render.renderNow("all", "highlight");
        // 合并态：已勾选位号在「位号」单元格标绿，勾选后即时刷新该行。
        renderRefsCell(row.querySelector("td.references"), references);
      }
      eventArgs.state = 'checked';
    } else {
      if (markWhenChecked) {
        row.classList.remove("checked");
        for (var ref of writeIndices) {
          IBOM.state.markedFootprints.delete(ref);
        }
        IBOM.render.renderNow("all", "highlight");
        renderRefsCell(row.querySelector("td.references"), references);
      }
      eventArgs.state = 'unchecked';
    }
    IBOM.state.settings.checkboxStoredRefs[checkbox] = storedCsv;
    IBOM.storage.write("checkbox_" + checkbox, storedCsv);
    // Ant Checkbox：原生激活会清 indeterminate，事件后按存储状态恢复三态。
    setBomCheckboxState(checkbox, input, references);
    updateCheckboxStats(checkbox);
    IBOM.events.emitEvent(IBOM.EVENT_TYPES.CHECKBOX_CHANGE_EVENT, eventArgs);
  }

  return [
    (e) => {
      clickHandler();
    },
    (e) => {
      e.preventDefault();
      if (row.onmousemove) row.onmousemove();
    },
    (e) => {
      e.preventDefault();
      input.checked = !input.checked;
      input.indeterminate = false;
      clickHandler();
    }
  ];
}

// 顶栏「选中网络」chip：网络选中是持久状态，常驻显示比短暂 toast 更实用。
// 画布 null（点空白）或清除高亮时隐藏；超长网络名由 title 提供完整值。
function updateNetBadge(net) {
  var badge = document.getElementById("net-badge");
  if (!badge) return;
  var nameEl = document.getElementById("net-badge-name");
  var valid = IBOM.render && IBOM.render.isHighlightGroup
    ? IBOM.render.isHighlightGroup(net) : (net !== null && net !== undefined && net !== "");
  if (!valid) {
    badge.hidden = true;
    badge.removeAttribute("title");
    if (nameEl) nameEl.textContent = "";
    return;
  }
  var name = (IBOM.render && net === IBOM.render.NO_NET_COPPER)
    ? IBOM.i18n.text("menu.ctxNoNetTitle") : String(net);
  if (nameEl) nameEl.textContent = name;
  badge.setAttribute("data-ant-tip", name);
  badge.hidden = false;
}

// BOM netlist 的 <no net> 行编码成 ""，写入伪网络键以便批量高亮无网络铜焊盘（显示为「无网络」）；
// null/undefined（点空白/器件行）保持原值，仍表示"无分组"。
function normalizeHighlightNet(net) {
  return net === "" ? IBOM.render.NO_NET_COPPER : net;
}

function clearHighlightedFootprints() {
  // 表重建后旧 id 已脱离 DOM；状态清理不能依赖按钮是否还存在。
  var row = ibomState.highlight.currentHighlightedRowId && document.getElementById(ibomState.highlight.currentHighlightedRowId);
  if (row) row.classList.remove("highlighted");
  ibomState.highlight.currentHighlightedRowId = null;
  cancelHoverLocate();
  IBOM.state.highlightedFootprints.clear();
  IBOM.state.highlightedNet = null;
  updateNetBadge(null);
}

// hover 定位停留阈值：划过表格时先高亮但不移动画布，停稳才定位。
var HOVER_LOCATE_DWELL_MS = 180;
ibomState.highlight.hoverLocateTimer = null;
ibomState.highlight.hoverLocateRowId = null;

function cancelHoverLocate() {
  if (ibomState.highlight.hoverLocateTimer) {
    clearTimeout(ibomState.highlight.hoverLocateTimer);
    ibomState.highlight.hoverLocateTimer = null;
  }
  ibomState.highlight.hoverLocateRowId = null;
}

// 返回是否发生了定位：true 表示 transform 已改，调用方须用 full 重绘。
function locateForRow(refs, mode, net) {
  // 只响应表格指针交互；画布点击/键盘导航等程序化高亮不改视图。
  if (mode !== "click" && mode !== "hover") return false;
  if (!IBOM.state.settings.autoLocateOnRowClick) return false;
  // BOM 行按元件定位；netlist 行没有 refs，按网络几何定位。
  var locator = null;
  if (refs && refs.length && IBOM.render.centerOnFootprints) {
    locator = function () { return IBOM.render.centerOnFootprints(refs); };
  } else if (net != null && IBOM.render.centerOnNet) {
    var targetNet = normalizeHighlightNet(net);
    locator = function () { return IBOM.render.centerOnNet(targetNet); };
  }
  if (!locator) return false;
  if (mode === "hover") {
    // 同一行只排一次；换行动画清掉旧定时器，快速划过不会连续跳画布。
    if (ibomState.highlight.hoverLocateRowId == ibomState.highlight.currentHighlightedRowId) return false;
    cancelHoverLocate();
    ibomState.highlight.hoverLocateRowId = ibomState.highlight.currentHighlightedRowId;
    ibomState.highlight.hoverLocateTimer = setTimeout(function () {
      ibomState.highlight.hoverLocateTimer = null;
      // 停留期间行可能已被清空或切走，落定时再核对一次。
      if (ibomState.highlight.currentHighlightedRowId != ibomState.highlight.hoverLocateRowId) return;
      if (IBOM.state.settings.highlightRowOnClick) return;  // 期间切到 click 模式则放弃
      if (locator()) IBOM.render.renderNow("all", "full");
    }, HOVER_LOCATE_DWELL_MS);
    return false;
  }
  cancelHoverLocate();
  return locator();
}

function createRowHighlightHandler(rowid, refs, net) {
  return function (mode) {
    if (ibomState.highlight.currentHighlightedRowId) {
      if (ibomState.highlight.currentHighlightedRowId == rowid) {
        // 已高亮的行再点一次：用户可能手动平移过画布，仍应能一键回到目标。
        // 视图未变时定位函数返回 false，不会重复重绘。
        if (mode === "click" && locateForRow(refs, mode, net)) {
          IBOM.render.renderNow("all", "full");
        }
        return;
      }
      document.getElementById(ibomState.highlight.currentHighlightedRowId).classList.remove("highlighted");
    }
    document.getElementById(rowid).classList.add("highlighted");
    ibomState.highlight.currentHighlightedRowId = rowid;
    IBOM.state.highlightedFootprints = new Set(refs ? refs.map(r => r[1]) : []);
    // <no net> 行（net === ""）写入伪网络键；真实网络原样透传。
    IBOM.state.highlightedNet = normalizeHighlightNet(net);
    updateNetBadge(IBOM.state.highlightedNet);
    // 定位先改 transform：成功则整幅重绘（含背景），否则只重绘高亮层。
    var located = locateForRow(refs, mode, net);
    IBOM.render.renderNow("all", located ? "full" : "highlight");
    IBOM.events.emitEvent(
      IBOM.EVENT_TYPES.HIGHLIGHT_EVENT, {
      rowid: rowid,
      refs: refs,
      net: net
    });
  }
}

// 行高亮事件用委托，而不是建表时把 mousedown/mousemove 焊在每行 DOM 上。
// 事件触发时才读 highlightRowOnClick，切换设置无需重建 716 行，也不依赖
// 结构签名记住这个纯设置；程序化高亮仍走 ibomState.highlight.footprintIndexToHandler/handler。
function onRowHighlightPointer(ev) {
  if (!ibomState.dom.bom || !ev.target || !ev.target.closest) return;
  var wantsClick = IBOM.state.settings.highlightRowOnClick;
  // click 模式只认 mousedown；hover 模式只认 mousemove。
  if ((ev.type === "mousedown") !== wantsClick) return;
  var row = ev.target.closest("tr[data-idx]");
  if (!row || !ibomState.dom.bom.contains(row) || !row._highlightHandler) return;
  row._highlightHandler(wantsClick ? "click" : "hover");
}

function bindRowHighlightDelegation() {
  if (ibomState.highlight.rowHighlightDelegationBound || !ibomState.dom.bom) return;
  ibomState.highlight.rowHighlightDelegationBound = true;
  ibomState.dom.bom.addEventListener("mousedown", onRowHighlightPointer);
  ibomState.dom.bom.addEventListener("mousemove", onRowHighlightPointer);
}

function updateNetColors() {
  IBOM.storage.write("netColors", JSON.stringify(IBOM.state.settings.netColors));
  redrawIfInitDone();
}

// 网络颜色唯一写入口：netlist 色块右键、画布右键菜单都走这里，
// 避免两处各自改 netColors 导致状态漂移。
function setNetColor(net, color) {
  if (color == null || color === "") {
    delete IBOM.state.settings.netColors[net];
  } else {
    IBOM.state.settings.netColors[net] = color;
  }
  updateNetColors();
  syncNetlistColor(net, color);
}

// netlist BOM 视图同步：画布由 updateNetColors 重绘，色块在这里原地刷新。
// 右键面板与 netlist 面板共用 setNetColor，任一处改色都立即反映到另一处。
function paintNetlistTrigger(el, color) {
  var block = el.querySelector(".ant-color-picker-color-block-inner");
  if (block) block.style.background = color;
  var text = el.querySelector(".ant-color-picker-trigger-text");
  if (text) text.textContent = IBOM.ui.formatColorLabel(color);
}

function syncNetlistColor(net, color) {
  var shown = color || getDefaultNetColor();
  for (var el of document.querySelectorAll(".netlist-color-trigger")) {
    if (String(el.dataset.net) !== String(net)) continue;
    paintNetlistTrigger(el, shown);
  }
}

// 走线默认色/主题变化时：只有未显式设色的网络回落到新默认值。
// netColors 里的项是用户覆盖，必须保持独立，不能被默认色改动波及。
function syncDefaultNetColors() {
  var triggers = document.querySelectorAll(".netlist-color-trigger");
  if (!triggers.length) return;
  var shown = getDefaultNetColor();
  for (var el of triggers) {
    if (IBOM.state.settings.netColors[el.dataset.net]) continue;
    paintNetlistTrigger(el, shown);
  }
}

function getDefaultNetColor() {
  return IBOM.render.themeColor("--pcb-copper");
}

// ---- 命中集驱动筛选（§5.8）----
// ibomState.filter.hitSet: fieldIndex → boolean，ibomState.filter.reflookup 变化时重算一次，两视图共享。
// 单一位号命中判断 refMatches(ref) 是唯一真相来源，entryMatches/_applyFilter/
// grouped 命中渲染都复用它，杜绝「过滤认得、展示认不得」的两套语义。
ibomState.filter.hitSet = new Map();
ibomState.filter.hitSetDirty = true;
// 查找上下文按“一次查询”构建：refMatches 逐位号调用时只读快照，不再逐次
// parseLookupField / hiddenColumns.includes。签名变化（输入、列显隐、模式）自动失效。
ibomState.filter.contextSig = null;
ibomState.filter.context = null;
ibomState.filter.lookupKeywordSig = null;
ibomState.filter.lookupKeyword = "";

function filterContext() {
  var hidden = IBOM.state.settings.hiddenColumns || [];
  var sig = [ibomState.filter.reflookup, !!IBOM.state.settings.exactRefMode, hidden.join(",")]
    .join("\u0000");
  if (sig === ibomState.filter.contextSig && ibomState.filter.context) return ibomState.filter.context;
  var q = parseLookupField(ibomState.filter.reflookup);
  var exact = !!IBOM.state.settings.exactRefMode;
  ibomState.filter.context = {
    exactRefMode: exact,
    keyword: exact ? ibomState.filter.reflookup : q.keyword,
    field: exact ? null : q.field,
    referencesVisible: hidden.indexOf("References") < 0,
    fields: config.fields,
    hiddenColumns: hidden,
    fieldValues: pcbdata.bom.fields
  };
  ibomState.filter.contextSig = sig;
  return ibomState.filter.context;
}

function lookupKeyword() {
  if (ibomState.filter.lookupKeywordSig !== ibomState.filter.reflookup) {
    ibomState.filter.lookupKeywordSig = ibomState.filter.reflookup;
    ibomState.filter.lookupKeyword = parseLookupField(ibomState.filter.reflookup).keyword;
  }
  return ibomState.filter.lookupKeyword;
}

function isFilterActive() {
  return !!(ibomState.filter.reflookup || ibomState.filter.assemblyFilter.size > 0);
}

// 解析查找串的字段前缀（如 `封装:SOT223`、`规格：1nF`、`位号:C18`）。
// 返回 { field, keyword }：field 为 null 表示未指定（匹配位号+所有可见字段）。
// 前缀别名：封装/footprint/package→Footprint，规格/value/val→Value，
//          位号/ref/reference(s)→References。
// 冒号：半角 `:` 与全角 `：` 均识别；冒号后空白（含全角空格）忽略。
function parseLookupField(raw) {
  return IBOM.pure.parseLookupField(raw);
}

// 单个 ref 是否命中当前查找串（模糊：位号 + 所有可见字段，或按前缀限定字段）。
function refMatches(ref) {
  var idx = ref[1];
  if (ibomState.filter.hitSetDirty) {
    ibomState.filter.hitSet.clear();
    ibomState.filter.hitSetDirty = false;
  }
  if (ibomState.filter.hitSet.has(idx)) return ibomState.filter.hitSet.get(idx);

  var ok = ibomState.filter.reflookup ? IBOM.pure.matchesRef(ref, filterContext()) : false;
  ibomState.filter.hitSet.set(idx, ok);
  return ok;
}

// 整组是否应显示：任一成员命中即显示。
function entryMatches(entry) {
  if (IBOM.state.settings.bommode == "netlist") {
    // entry is just a net name
    return entry.toLowerCase().indexOf(ibomState.filter.reflookup) >= 0;
  }
  if (!isFilterActive()) return true;
  // 装配类型筛选（与文本查找 AND）：entry 的贴装方式不在选中集内则隐藏。
  if (ibomState.filter.assemblyFilter.size > 0 && !ibomState.filter.assemblyFilter.has(mountTypeOf(entry))) {
    return false;
  }
  // 无文本查找时已通过装配类型检查。
  if (!ibomState.filter.reflookup) return true;
  for (var ref of entry) {
    if (refMatches(ref)) return true;
  }
  return false;
}

// 组内命中位号（供 grouped 只渲染命中位号 + m/n 计数）。
// 仅文本查找（ibomState.filter.reflookup）是 ref 级命中；装配类型筛选是 entry 级
// （整组全显或全隐），不在此处做 ref 级裁剪。
function matchingRefs(entry) {
  if (!ibomState.filter.reflookup) return entry;
  return entry.filter(r => refMatches(r));
}

// 把文本转成可安全塞进 innerHTML 的实体（& < > " '）。
// 供 highlightFilter 使用：netname/位号等 PCB 数据含任意字符，直接进
// innerHTML 会被当作标签解析（XSS / 布局破坏）。
function escapeHtml(s) {
  return IBOM.pure.escapeHtml(s);
}

function highlightFilter(s) {
  // 前缀语法只高亮关键词；keyword 按查询缓存，避免逐格重复解析查找串。
  return IBOM.pure.highlightKeyword(s, lookupKeyword());
}

// 网络清单的网络名列：建表与查找变化共用同一渲染入口。
// netlist 的匹配口径是「原始查找串在网络名中做子串查找」（entryMatches），
// 因此这里也用原始 ibomState.filter.reflookup 作关键词；若套用 lookupKeyword() 的前缀解析，
// 高亮会与过滤结果错位。空网络沿用界面既有的 <no net> 文案。
function renderNetCell(td, netname) {
  if (!td) return;
  td.innerHTML = IBOM.pure.highlightKeyword(
    netname ? String(netname) : "<no net>", ibomState.filter.reflookup || "");
}

function getBomListByLayer(layer) {
  switch (layer) {
    case 'F': return IBOM.data.bomGroup('F').slice();
    case 'B': return IBOM.data.bomGroup('B').slice();
    case 'FB': return IBOM.data.bomGroup('both').slice();
  }
  return [];
}

function getSelectedBomList() {
  if (IBOM.state.settings.bommode == "netlist") {
    return IBOM.data.nets().slice();
  }
  var out = getBomListByLayer(IBOM.state.settings.canvaslayout);

  if (IBOM.state.settings.bommode == "ungrouped") {
    var expandedTable = [];
    for (var bomentry of out) {
      for (var ref of bomentry) {
        expandedTable.push([ref]);
      }
    }
    return expandedTable;
  }

  return out;
}

function checkboxSetUnsetAllHandler(checkboxname) {
  return function () {
    var checkboxnum = 0;
    while (checkboxnum < IBOM.state.settings.checkboxes.length &&
      IBOM.state.settings.checkboxes[checkboxnum].toLowerCase() != checkboxname.toLowerCase()) {
      checkboxnum++;
    }
    if (checkboxnum >= IBOM.state.settings.checkboxes.length) {
      return;
    }
    var allset = true;
    var checkbox;
    var row;
    for (row of bombody.childNodes) {
      checkbox = row.childNodes[checkboxnum + 1].childNodes[0];
      if (!checkbox.checked || checkbox.indeterminate) {
        allset = false;
        break;
      }
    }
    for (row of bombody.childNodes) {
      checkbox = row.childNodes[checkboxnum + 1].childNodes[0];
      checkbox.checked = !allset;
      checkbox.indeterminate = false;
      checkbox.onchange();
    }
  }
}

function createColumnHeader(name, cls, comparator, is_checkbox = false, colName = null) {
  var th = document.createElement("TH");
  th.scope = "col";  // 焊接人员用屏幕阅读器逐列读 BOM 时，单元格能关联到列名
  th.textContent = name;
  th.classList.add(cls);
  if (is_checkbox) {
    th.setAttribute("col_name", "bom-checkbox");
    // 勾选列（已焊接/空贴等）表头不再挂 title 气泡：列名本身已表意，
    // 「双击全选」属隐藏操作，悬停提示反而干扰（且列名英文，气泡也英文）。
  }
  else
    // col_name is the canonical exportJson field used by columnOrder/
    // hiddenColumns; it must not change with the display language.
    th.setAttribute("col_name", colName || name);
  var span = document.createElement("SPAN");
  span.classList.add("sortmark");
  span.classList.add("none");
  th.appendChild(span);
  var spacer = document.createElement("div");
  spacer.className = "column-spacer";
  th.appendChild(spacer);
  spacer.onclick = function () {
    if (ibomState.sort.currentSortColumn && th !== ibomState.sort.currentSortColumn) {
      // Currently sorted by another column
      ibomState.sort.currentSortColumn.childNodes[1].classList.remove(ibomState.sort.currentSortOrder);
      ibomState.sort.currentSortColumn.childNodes[1].classList.add("none");
      ibomState.sort.currentSortColumn.removeAttribute("aria-sort");
      ibomState.sort.currentSortColumn = null;
      ibomState.sort.currentSortOrder = null;
    }
    if (ibomState.sort.currentSortColumn && th === ibomState.sort.currentSortColumn) {
      // Already sorted by this column
      if (ibomState.sort.currentSortOrder == "asc") {
        // Sort by this column, descending order
        ibomState.sort.bomSortFunction = function (a, b) {
          return -comparator(a, b);
        }
        ibomState.sort.currentSortColumn.childNodes[1].classList.remove("asc");
        ibomState.sort.currentSortColumn.childNodes[1].classList.add("desc");
        ibomState.sort.currentSortColumn.setAttribute("aria-sort", "descending");
        ibomState.sort.currentSortOrder = "desc";
      } else {
        // Unsort
        ibomState.sort.bomSortFunction = null;
        ibomState.sort.currentSortColumn.childNodes[1].classList.remove("desc");
        ibomState.sort.currentSortColumn.childNodes[1].classList.add("none");
        ibomState.sort.currentSortColumn.removeAttribute("aria-sort");
        ibomState.sort.currentSortColumn = null;
        ibomState.sort.currentSortOrder = null;
      }
    } else {
      // Sort by this column, ascending order
      ibomState.sort.bomSortFunction = comparator;
      ibomState.sort.currentSortColumn = th;
      ibomState.sort.currentSortColumn.childNodes[1].classList.remove("none");
      ibomState.sort.currentSortColumn.childNodes[1].classList.add("asc");
      ibomState.sort.currentSortColumn.setAttribute("aria-sort", "ascending");
      ibomState.sort.currentSortOrder = "asc";
    }
    populateBomBody();
  }
  if (is_checkbox) {
    spacer.onclick = IBOM.util.fancyDblClickHandler(
      spacer, spacer.onclick, checkboxSetUnsetAllHandler(name));
  }
  return th;
}

// 列显隐弹层只构建一次；勾选后原地刷新，保住焦点与滚动位置。
ibomState.dom.visCheckInsts = [];

function visMenuColumns() {
  return IBOM.state.settings.columnOrder.filter(function (column) {
    if (typeof column !== "string") return false;
    if (column === "checkboxes" && IBOM.state.settings.checkboxes.length === 0) return false;
    if (column === "Quantity" && IBOM.state.settings.bommode === "ungrouped") return false;
    return true;
  });
}

// 全显/全隐首项的三态：全显 checked / 全隐 unchecked / 混合 indeterminate。
function visAllState() {
  var cols = visMenuColumns();
  var hidden = cols.filter(function (c) {
    return IBOM.state.settings.hiddenColumns.indexOf(c) !== -1;
  }).length;
  if (hidden === 0) return "checked";
  if (hidden === cols.length) return "unchecked";
  return "indeterminate";
}

function refreshVisChecks() {
  for (var inst of ibomState.dom.visCheckInsts) inst.apply();
}

function applyColumnVisibility() {
  ibomState.filter.hitSetDirty = true;  // 可见列变化会改变字段命中集，缓存必须失效
  refreshVisChecks();
  var rl = document.getElementById("reflookup");
  if (rl) {
    var hideRefs = IBOM.state.settings.hiddenColumns.indexOf("References") !== -1;
    rl.disabled = hideRefs;
    // 位号通道关闭后旧查询不应继续隐式生效；与精确模式切换口径一致，清空查询。
    if (hideRefs && ibomState.filter.reflookup) {
      if (ibomState.ui.refLookupTimer !== null) {
        clearTimeout(ibomState.ui.refLookupTimer);
        ibomState.ui.refLookupTimer = null;
      }
      rl.value = "";
      ibomState.filter.reflookup = "";
      ibomState.filter.hitSetDirty = true;
    }
  }
  if (ibomState.ui.initDone) populateBomTable();
  redrawIfInitDone();
}

function setAllColumnsVisible(visible) {
  var hc = IBOM.state.settings.hiddenColumns;
  for (var c of visMenuColumns()) {
    var i = hc.indexOf(c);
    if (visible && i !== -1) hc.splice(i, 1);
    else if (!visible && i === -1) hc.push(c);
  }
  IBOM.storage.write("hiddenColumns", JSON.stringify(hc));
  applyColumnVisibility();
}

function ensureVisMenuContent() {
  var content = document.getElementById("vismenu-content");
  var cols = visMenuColumns();
  var signature = JSON.stringify(cols);
  if (content && content.getAttribute("data-cols") === signature) return content;
  if (!content) {
    content = document.createElement("div");
    content.classList.add("menu-content");
    content.id = "vismenu-content";
    (document.getElementById("topmostdiv") || document.body).appendChild(content);
  }
  // 列集合变化（BOM 模式/勾选列配置改变）才重建，普通勾选只原地刷新。
  content.innerHTML = "";
  content.setAttribute("data-cols", signature);
  ibomState.dom.visCheckInsts = [];

  var all = IBOM.ui.createItem(function () {
    var s = visAllState();
    return {
      state: s,
      label: s === "checked"
        ? IBOM.i18n.text("menu.colHideAll")
        : IBOM.i18n.text("menu.colShowAll")
    };
  }, function () {
    setAllColumnsVisible(visAllState() !== "checked");
  }, { role: "menuitemcheckbox", inputTabIndex: 0 });
  content.appendChild(all.el);
  ibomState.dom.visCheckInsts.push(all);
  content.appendChild(IBOM.ui.divider("ctx-divider"));

  for (var column of cols) {
    var inst = IBOM.ui.createItem(
      function (c) {
        return function () {
          return {
            state: IBOM.state.settings.hiddenColumns.indexOf(c) === -1 ? "checked" : "unchecked",
            label: IBOM.i18n.field(c)
          };
        };
      }(column),
      function (c) {
        return function () {
          // setShowBOMColumn 的第二参是「目标可见态」，必须传当前态的取反：
          // 当前隐藏（indexOf !== -1）→ 显示；当前可见 → 隐藏。传当前态会变成空操作。
          setShowBOMColumn(c, IBOM.state.settings.hiddenColumns.indexOf(c) !== -1);
        };
      }(column),
      { role: "menuitemcheckbox", inputTabIndex: 0 }
    );
    content.appendChild(inst.el);
    ibomState.dom.visCheckInsts.push(inst);
  }
  return content;
}

// 列显隐弹层：挂 #topmostdiv fixed 定位，避开 .ibomState.dom.bom-header 裁剪且继承深色令牌。
function placeVisMenu(content, button) {
  var rect = button.getBoundingClientRect();
  var w = content.offsetWidth, h = content.offsetHeight;
  var left = Math.max(4, Math.min(rect.left, window.innerWidth - w - 4));
  var top = rect.bottom + 2;
  if (top + h > window.innerHeight - 4) {
    top = Math.max(4, rect.top - h - 2);  // 下方空间不足时翻到上方
  }
  content.style.left = left + "px";
  content.style.top = top + "px";
}

// Ant 浮层同一时刻只保留一个激活项。三类浮层的 trigger 都 stopPropagation，
// 不能依赖 document click 做跨类互斥，统一在此关闭（except = 本次要打开者）。
function closeFloatLayers(except) {
  document.querySelectorAll(".menu.open").forEach(function (m) {
    if (m !== except) m.classList.remove("open");
  });
  var vis = document.getElementById("vismenu-content");
  if (vis && vis !== except) vis.classList.remove("open");
  var asm = document.querySelector(".assembly-filter-dropdown.open");
  if (asm && asm !== except) {
    asm.classList.remove("open");
    var trigger = asm.querySelector(".settings-select-trigger");
    if (trigger) trigger.setAttribute("aria-expanded", "false");
  }
}

function bindVisMenus() {
  document.addEventListener("click", function (e) {
    var btn = e.target.closest && e.target.closest(".visbtn");
    var content = document.getElementById("vismenu-content");
    if (btn && content && btn.closest("#vismenu")) {
      e.stopPropagation();
      closeFloatLayers(content);
      var opening = !content.classList.contains("open");
      content.classList.remove("open");
      if (opening) {
        content.classList.add("open");
        placeVisMenu(content, btn);
      }
      return;
    }
    // 点击弹层/触发按钮之外（含表格行）关闭。
    if (content && (!e.target.closest || !e.target.closest("#vismenu, #vismenu-content"))) {
      content.classList.remove("open");
    }
  });
  // 滚动/缩放会让 fixed 弹层与触发按钮脱节；项目简化为直接关闭
  // （Ant Dropdown 会重新对齐，零依赖模板不做 flip/shift）。
  document.addEventListener("scroll", function () {
    var content = document.getElementById("vismenu-content");
    if (content) content.classList.remove("open");
  }, true);
  window.addEventListener("resize", function () {
    var content = document.getElementById("vismenu-content");
    if (content) content.classList.remove("open");
  });
  document.addEventListener("keydown", function (e) {
    if (e.key !== "Escape") return;
    var content = document.getElementById("vismenu-content");
    if (content) content.classList.remove("open");
  });
}

function populateBomHeader(placeHolderColumn = null, placeHolderElements = null) {
  while (ibomState.dom.bomhead.firstChild) {
    ibomState.dom.bomhead.removeChild(ibomState.dom.bomhead.firstChild);
  }
  var tr = document.createElement("TR");
  var th = document.createElement("TH");
  th.scope = "col";
  th.classList.add("numCol");

  var vismenu = document.createElement("div");
  vismenu.id = "vismenu";

  var visbutton = document.createElement("button");
  visbutton.classList.add("visbtn");
  visbutton.classList.add("hideonprint");
  visbutton.type = "button";
  visbutton.setAttribute("aria-label", IBOM.i18n.text("menu.colVisibility"));
  visbutton.innerHTML = '<svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true"><g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/><path d="M15 3v18"/></g></svg>';

  // 弹层挂到 #topmostdiv（fixed 定位）：避开表头 overflow 裁剪，同时继承
  // .dark.topmostdiv 的深色令牌（挂 body 会读不到，深色模式不跟随）。
  // 弹层只构建一次（列集合变化才重建）；选项走公共 IBOM.ui.createItem，
  // 表头重建不再影响弹层，连续勾选不闪、不丢焦点。
  ensureVisMenuContent();

  vismenu.appendChild(visbutton);
  if (IBOM.state.settings.bommode != "netlist") {
    th.appendChild(vismenu);
  }
  // 点击开关/关外部由 bindVisMenus() 统一委托，避免每次重建表头都累加监听。
  tr.appendChild(th);

  var checkboxCompareClosure = function (checkbox) {
    return (a, b) => {
      var stateA = getCheckboxState(checkbox, a);
      var stateB = getCheckboxState(checkbox, b);
      if (stateA > stateB) return -1;
      if (stateA < stateB) return 1;
      return 0;
    }
  }
  var stringFieldCompareClosure = function (fieldIndex) {
    return (a, b) => {
      var fa = pcbdata.bom.fields[a[0][1]][fieldIndex];
      var fb = pcbdata.bom.fields[b[0][1]][fieldIndex];
      // 统一归一化：null/undefined/数字都按字符串比较，保证比较器反对称。
      var sa = fa == null ? "" : String(fa);
      var sb = fb == null ? "" : String(fb);
      return sa < sb ? -1 : sa > sb ? 1 : 0;
    }
  }
  // 锚定首段前缀+数字，尾部后缀（R1A / R1_B）留在 rest 做自然序比较。
  var referenceRegex = /^(?<prefix>[^0-9]*)(?<number>[0-9]+)(?<rest>.*)$/;
  var compareRefs = (a, b) => {
    // 空位号先按普通字符串稳定排序，避免 regex.exec(null) 抛错。
    if (!a || !b) return a === b ? 0 : (a < b ? -1 : 1);
    var ra = referenceRegex.exec(a);
    var rb = referenceRegex.exec(b);
    if (ra === null || rb === null) {
      return a < b ? -1 : a > b ? 1 : 0;
    }
    if (ra.groups.prefix !== rb.groups.prefix) {
      return ra.groups.prefix < rb.groups.prefix ? -1 : 1;
    }
    var na = parseInt(ra.groups.number, 10);
    var nb = parseInt(rb.groups.number, 10);
    if (na !== nb) return na < nb ? -1 : 1;
    // 数字数值相等（C01 vs C1）时逐段打破平局，保证反对称与自然序。
    if (ra.groups.number !== rb.groups.number) {
      return ra.groups.number < rb.groups.number ? -1 : 1;
    }
    return ra.groups.rest < rb.groups.rest ? -1 : ra.groups.rest > rb.groups.rest ? 1 : 0;
  }
  if (IBOM.state.settings.bommode == "netlist") {
    tr.appendChild(createColumnHeader(IBOM.i18n.field("Net"), "bom-netname", (a, b) => {
      // 首点标记 ascending，比较器必须同向（升序）。
      return a < b ? -1 : a > b ? 1 : 0;
    }, false, "Net"));
    tr.appendChild(createColumnHeader(IBOM.i18n.field("Color"), "bom-color", (a, b) => {
      return 0;
    }, false, "Color"));
  } else {
    // Filter hidden columns
    var columns = IBOM.state.settings.columnOrder.filter(e => !IBOM.state.settings.hiddenColumns.includes(e));
    var valueIndex = config.fields.indexOf("Value");
    var footprintIndex = config.fields.indexOf("Footprint");
    columns.forEach((column) => {
      if (column === placeHolderColumn) {
        var n = 1;
        if (column === "checkboxes")
          n = IBOM.state.settings.checkboxes.length;
        for (i = 0; i < n; i++) {
          td = placeHolderElements.shift();
          tr.appendChild(td);
        }
        return;
      } else if (column === "checkboxes") {
        for (var checkbox of IBOM.state.settings.checkboxes) {
          th = createColumnHeader(
            checkbox, "bom-checkbox", checkboxCompareClosure(checkbox), true);
          tr.appendChild(th);
        }
      } else if (column === "References") {
        tr.appendChild(createColumnHeader(IBOM.i18n.field("References"), "references", (a, b) => {
          var i = 0;
          while (i < a.length && i < b.length) {
            if (a[i][0] != b[i][0]) return compareRefs(a[i][0], b[i][0]);
            i++;
          }
          return a.length - b.length;
        }, false, "References"));
      } else if (column === "Value") {
        tr.appendChild(createColumnHeader(IBOM.i18n.field("Value"), "value", (a, b) => {
          var ra = a[0][1], rb = b[0][1];
          return IBOM.util.valueCompare(
            pcbdata.bom.parsedValues[ra], pcbdata.bom.parsedValues[rb],
            pcbdata.bom.fields[ra][valueIndex], pcbdata.bom.fields[rb][valueIndex]);
        }, false, "Value"));
        return;
      } else if (column === "Assembly") {
        tr.appendChild(createColumnHeader(IBOM.i18n.field("Assembly"), "assembly", (a, b) => {
          return mountTypeOf(a).localeCompare(mountTypeOf(b));
        }, false, "Assembly"));
      } else if (column === "Footprint") {
        tr.appendChild(createColumnHeader(
          IBOM.i18n.field("Footprint"), "footprint", stringFieldCompareClosure(footprintIndex),
          false, "Footprint"));
      } else if (column === "Quantity" && IBOM.state.settings.bommode == "grouped") {
        tr.appendChild(createColumnHeader(IBOM.i18n.field("Quantity"), "quantity", (a, b) => {
          return a.length - b.length;
        }, false, "Quantity"));
      } else {
        // Other fields
        var i = config.fields.indexOf(column);
        if (i < 0)
          return;
        tr.appendChild(createColumnHeader(
          IBOM.i18n.field(column), `field${i + 1}`, stringFieldCompareClosure(i),
          false, column));
      }
    });
  }
  ibomState.dom.bomhead.appendChild(tr);
}

// ---- BOM 虚拟窗口 ------------------------------------------------------------
// 视口外行设 display:none，全量行仍留在 #bombody：导出/勾选/高亮/测试断言都按
// 全量 DOM 工作，不翻转数据模型。spacer 用两个独立 tbody 放在 #bombody 前后，
// 不打乱 #bombody 的行序、斑马纹 nth-child 与 saveBomTable 的遍历。
// 所有模式都启用：grouped 行高虽不等，但位号列固定 3 行截断把高度收敛到
// 1–3 行，逐行实测 + 前缀和已能覆盖；过滤时另用「命中序列」窗口，避免
// 大板子命中多组时退化成全显。
ibomState.virtual.rows = [];
ibomState.virtual.heights = [];
ibomState.virtual.prefix = [0];
ibomState.virtual.range = [-1, -1];
// ibomState.virtual.shown 是当前真正展示的行集合；滚动时只改新旧窗口差集，不再全量扫行写 display。
// 建表后 DOM 默认全显，需要一次 normalize 把窗口外行收起来。
ibomState.virtual.shown = new Set();
ibomState.virtual.needsNormalize = true;
ibomState.virtual.filterVisible = [];
ibomState.virtual.filterSeq = [];
ibomState.virtual.filterPrefix = [0];
ibomState.virtual.filterSeqDirty = true;
ibomState.dom.spacerTop = null;
ibomState.dom.spacerBottom = null;
ibomState.dom.bomScroll = null;
ibomState.virtual.raf = 0;
ibomState.virtual.scrollBound = false;
const VB_OVERSCAN = 200;
const VB_PAD = 3;

function vbEnabled() {
  return !!bombody;
}

function vbRebuildPrefix() {
  ibomState.virtual.prefix = [0];
  for (var i = 0; i < ibomState.virtual.heights.length; i++) {
    ibomState.virtual.prefix.push(ibomState.virtual.prefix[i] + ibomState.virtual.heights[i]);
  }
}

function vbRebuildFilterPrefix() {
  ibomState.virtual.filterSeq = [];
  for (var i = 0; i < ibomState.virtual.rows.length; i++) {
    if (ibomState.virtual.filterVisible[i] === true) ibomState.virtual.filterSeq.push(i);
  }
  ibomState.virtual.filterPrefix = [0];
  for (var k = 0; k < ibomState.virtual.filterSeq.length; k++) {
    ibomState.virtual.filterPrefix.push(ibomState.virtual.filterPrefix[k] + ibomState.virtual.heights[ibomState.virtual.filterSeq[k]]);
  }
  ibomState.virtual.filterSeqDirty = false;
}

// 行高缓存同步：过滤只改命中位号（不改 DOM 结构），但位号列折行数会变；
// 徽标是绝对定位不影响行高。缓存行高若不跟着更新，spacer 与真实内容高度
// 不一致，表现为滚到底部时内容回弹、需要多次滚动才能看到最后一行。
// 只实测当前可见行，先把所有读数做完再统一重建前缀和。
function vbRemeasureShown() {
  if (!ibomState.virtual.rows.length || !ibomState.dom.bomScroll) return false;
  var dirty = false;
  var it = ibomState.virtual.shown.values();
  for (var s = it.next(); !s.done; s = it.next()) {
    var idx = s.value;
    var real = ibomState.virtual.rows[idx].getBoundingClientRect().height;
    if (real > 0 && Math.abs(real - ibomState.virtual.heights[idx]) > 0.5) {
      ibomState.virtual.heights[idx] = real;
      dirty = true;
    }
  }
  if (dirty) {
    vbRebuildPrefix();
    if (isFilterActive()) vbRebuildFilterPrefix();
  }
  return dirty;
}

function vbMeasure() {
  ibomState.virtual.rows = Array.prototype.slice.call(bombody.children);
  var fallback = IBOM.state.settings.bommode === "netlist" ? 33 : 28;
  ibomState.virtual.heights = ibomState.virtual.rows.map(function (r) {
    var h = r.getBoundingClientRect().height;
    return h > 0 ? h : fallback;
  });
  vbRebuildPrefix();
}

function vbMakeSpacer() {
  var ncol = document.querySelectorAll('#bomhead tr th').length || 1;
  var mk = function () {
    var tb = document.createElement("tbody");
    var tr = document.createElement("TR");
    var td = document.createElement("TD");
    td.colSpan = ncol;
    td.style.cssText = "padding:0;border:0;height:0;";
    tr.appendChild(td);
    tb.appendChild(tr);
    return tb;
  };
  ibomState.dom.spacerTop = mk();
  ibomState.dom.spacerBottom = mk();
  var table = document.getElementById("bomtable");
  table.insertBefore(ibomState.dom.spacerTop, bombody);
  table.appendChild(ibomState.dom.spacerBottom);
}

function vbApply() {
  if (!ibomState.virtual.rows.length) return false;
  var y = ibomState.dom.bomScroll.scrollTop, h = ibomState.dom.bomScroll.clientHeight;
  var seq = null;
  var prefix = ibomState.virtual.prefix;
  // 过滤激活时按「命中序列」开窗口，而不是全量序列：跨区命中（位号 X4 与
  // 字段 X4S16X12）都会被编入同一序列，滚动可达；大板子命中多组也不会退化成
  // 全显。行高用实测缓存，进入窗口时即时校正，避免 spacer 漂移。
  if (isFilterActive()) {
    if (ibomState.virtual.filterSeqDirty) vbRebuildFilterPrefix();
    seq = ibomState.virtual.filterSeq;
    prefix = ibomState.virtual.filterPrefix;
  }
  var win = IBOM.pure.computeVirtualWindow(prefix, y, h, VB_OVERSCAN, VB_PAD);
  var newSet = new Set();
  var i;
  if (seq) {
    for (i = win.start; i <= win.end && i < seq.length; i++) newSet.add(seq[i]);
  } else {
    for (i = win.start; i <= win.end && i < ibomState.virtual.rows.length; i++) newSet.add(i);
  }
  // 只在真正进出窗口时写 display；普通 scroll rAF 不再 O(n) 扫全表。
  var changed = ibomState.virtual.needsNormalize || newSet.size !== ibomState.virtual.shown.size;
  if (!changed) {
    var check = newSet.values();
    for (var step = check.next(); !step.done; step = check.next()) {
      if (!ibomState.virtual.shown.has(step.value)) { changed = true; break; }
    }
  }
  var enteringIdx = [];
  if (ibomState.virtual.needsNormalize) {
    for (i = 0; i < ibomState.virtual.rows.length; i++) ibomState.virtual.rows[i].style.display = "none";
    for (var normStep of newSet) enteringIdx.push(normStep);
  } else {
    var leaving = ibomState.virtual.shown.values();
    for (var oldStep = leaving.next(); !oldStep.done; oldStep = leaving.next()) {
      if (!newSet.has(oldStep.value)) ibomState.virtual.rows[oldStep.value].style.display = "none";
    }
    var entering = newSet.values();
    for (var showStep = entering.next(); !showStep.done; showStep = entering.next()) {
      if (!ibomState.virtual.shown.has(showStep.value)) enteringIdx.push(showStep.value);
    }
  }
  for (i = 0; i < enteringIdx.length; i++) ibomState.virtual.rows[enteringIdx[i]].style.display = "";

  // 新进入的行显示后实测高度：过滤后的位号列折行变化只有显示出来才量得到。
  // 先集中读数再统一重建前缀和，最后按新前缀重算 spacer，保证本帧落地高度
  // 与真实 DOM 一致，不会在后续滚动中反复伸缩。
  var remeasured = false;
  for (i = 0; i < enteringIdx.length; i++) {
    var idx = enteringIdx[i];
    var real = ibomState.virtual.rows[idx].getBoundingClientRect().height;
    if (real > 0 && Math.abs(real - ibomState.virtual.heights[idx]) > 0.5) {
      ibomState.virtual.heights[idx] = real;
      remeasured = true;
    }
  }
  if (remeasured) {
    vbRebuildPrefix();
    if (seq) vbRebuildFilterPrefix();
    prefix = seq ? ibomState.virtual.filterPrefix : ibomState.virtual.prefix;
    win = IBOM.pure.computeVirtualWindow(prefix, y, h, VB_OVERSCAN, VB_PAD);
  }

  ibomState.dom.spacerTop.firstChild.firstChild.style.height = win.top + "px";
  ibomState.dom.spacerBottom.firstChild.firstChild.style.height = win.bottom + "px";
  if (seq) {
    ibomState.virtual.range = [
      win.end >= win.start && win.start < seq.length ? seq[win.start] : -1,
      win.end >= win.start && win.end < seq.length ? seq[win.end] : -1
    ];
  } else {
    ibomState.virtual.range = [win.start, win.end];
  }
  ibomState.virtual.shown = newSet;
  ibomState.virtual.needsNormalize = false;
  return changed || remeasured;
}

function vbSchedule() {
  if (ibomState.virtual.raf) return;
  ibomState.virtual.raf = requestAnimationFrame(function () {
    ibomState.virtual.raf = 0;
    if (vbApply()) updateRefsBadges();
  });
}

function vbInit() {
  if (ibomState.dom.spacerTop && ibomState.dom.spacerTop.parentNode) ibomState.dom.spacerTop.parentNode.removeChild(ibomState.dom.spacerTop);
  if (ibomState.dom.spacerBottom && ibomState.dom.spacerBottom.parentNode) ibomState.dom.spacerBottom.parentNode.removeChild(ibomState.dom.spacerBottom);
  ibomState.dom.spacerTop = ibomState.dom.spacerBottom = null;
  ibomState.dom.bomScroll = document.querySelector(".bom-body");
  ibomState.virtual.filterVisible = [];
  ibomState.virtual.filterSeq = [];
  ibomState.virtual.filterPrefix = [0];
  ibomState.virtual.filterSeqDirty = true;
  ibomState.virtual.range = [-1, -1];
  ibomState.virtual.shown = new Set();
  ibomState.virtual.needsNormalize = true;
  if (!vbEnabled() || !ibomState.dom.bomScroll) {
    ibomState.virtual.rows = [];
    ibomState.virtual.heights = [];
    ibomState.virtual.prefix = [0];
    return;
  }
  vbMeasure();
  vbMakeSpacer();
  vbApply();
  if (!ibomState.virtual.scrollBound) {
    ibomState.dom.bomScroll.addEventListener("scroll", vbSchedule, { passive: true });
    ibomState.virtual.scrollBound = true;
  }
}

// 列宽变化后折行可能变高：只重测当前可见行（窗口外行 display:none 量不到），
// 新区域滚入时由后续 vbInit/vbInvalidate 再修正，overscan 缓冲避免露出空白。
function vbInvalidate() {
  if (!ibomState.virtual.rows.length || !ibomState.dom.bomScroll) return;
  for (var i = ibomState.virtual.range[0]; i <= ibomState.virtual.range[1] && i >= 0 && i < ibomState.virtual.rows.length; i++) {
    if (ibomState.virtual.rows[i].style.display === "none") continue;
    var h = ibomState.virtual.rows[i].getBoundingClientRect().height;
    if (h > 0) ibomState.virtual.heights[i] = h;
  }
  vbRebuildPrefix();
  if (isFilterActive()) ibomState.virtual.filterSeqDirty = true;
  vbApply();
}

// 键盘/画布定位：目标行在窗口外时先把滚动位置移到它附近，同步展开窗口，
// 否则 scrollIntoView 命中 display:none 元素，不会滚动。
function vbEnsureVisible(rowid) {
  if (!ibomState.virtual.rows.length) return;
  var row = document.getElementById(rowid);
  if (!row) return;
  // dataset.idx 在建表时写入，定位不再做 O(n) 的 ibomState.virtual.rows.indexOf(row)。
  var idx = Number(row.dataset.idx);
  if (!Number.isInteger(idx) || idx < 0 || idx >= ibomState.virtual.rows.length) return;
  if (ibomState.virtual.shown.has(idx)) return;
  if (isFilterActive() && ibomState.virtual.filterVisible[idx] === true && ibomState.virtual.filterSeq.length) {
    // 过滤时 scrollTop 按命中序列偏移，不能混用全量前缀和。
    var k = ibomState.virtual.filterSeq.indexOf(idx);
    if (k >= 0) {
      ibomState.dom.bomScroll.scrollTop = Math.max(0, ibomState.virtual.filterPrefix[k] - ibomState.dom.bomScroll.clientHeight / 2);
    }
  } else {
    ibomState.dom.bomScroll.scrollTop = Math.max(0, ibomState.virtual.prefix[idx] - ibomState.dom.bomScroll.clientHeight / 2);
  }
  vbApply();
}

function populateBomBody(placeholderColumn = null, placeHolderElements = null) {
  // 先清高亮：行重建后旧 id 失效，clearHighlightedFootprints 会变 no-op。
  var hadHighlight = !!(ibomState.highlight.currentHighlightedRowId || IBOM.state.highlightedFootprints.size ||
    IBOM.state.highlightedNet !== null);
  clearHighlightedFootprints();
  if (hadHighlight && ibomState.ui.initDone && IBOM.state.allcanvas) IBOM.render.renderNow("all", "highlight");
  while (ibomState.dom.bom.firstChild) {
    ibomState.dom.bom.removeChild(ibomState.dom.bom.firstChild);
  }
  ibomState.highlight.handlers = [];
  ibomState.highlight.footprintIndexToHandler = {};
  ibomState.highlight.footprintIndexToRefs = new Map();
  ibomState.highlight.netsToHandler = {};
  ibomState.highlight.currentHighlightedRowId = null;

  ibomState.dom.bomtable = getSelectedBomList();

  if (ibomState.sort.bomSortFunction) {
    ibomState.dom.bomtable = ibomState.dom.bomtable.sort(ibomState.sort.bomSortFunction);
  }
  // ponytail: 行攒到 DocumentFragment 一次挂载；frag 须在 _applyFilter 前 append。
  var frag = document.createDocumentFragment();
  for (var i in ibomState.dom.bomtable) {
    var bomentry = ibomState.dom.bomtable[i];
    // ponytail: 全量建行后统一切 display，不再按 ibomState.filter.reflookup 跳过。
    // 过滤状态在 _applyFilter 里处理，避免每次敲字符重建 tbody。
    var references = null;
    var netname = null;
    let tr = document.createElement("TR");  // let：每次迭代独立绑定，闭包(dblclick)不再共享末行
    // ponytail: 建行时缓存高频单元格引用。_applyFilter / updateRefsBadges 逐行
    // 查 td 曾是每次重建 2000+ 次 querySelector；行内结构建完即固定。
    tr._cells = { refs: null, clamp: null, badge: null, quantity: null, fields: [], net: null };
    var td = document.createElement("TD");
    var rownum = +i + 1;
    tr.id = "bomrow" + rownum;
    tr.dataset.idx = i;  // ponytail: _applyFilter 通过 idx 回查 ibomState.dom.bomtable[i]
    td.textContent = rownum;
    tr.appendChild(td);
    if (IBOM.state.settings.bommode == "netlist") {
      netname = bomentry;
      td = document.createElement("TD");
      td.className = "net-name-column";
      renderNetCell(td, netname);
      tr._cells.net = td;
      tr.appendChild(td);
      // 每次读取实时默认色：populate 后改走线色时，未覆盖的网络色块仍有正确基准。
      var color = IBOM.state.settings.netColors[netname] || getDefaultNetColor();
      td = document.createElement("TD");
      // 与右键菜单共用同一个 Ant 颜色面板（支持 alpha，原生 input 不支持）。
      // var netname 是函数作用域：不复制成 let，所有行回调都会引用末行的网络。
      let rowNet = netname == null ? "" : String(netname);
      // 必须 let：var colorBox 是函数作用域，所有行回调会共享末行按钮，
      // 导致面板锚点贴在表格底部、Esc 焦点跳到末行。
      let colorBox = document.createElement("BUTTON");
      colorBox.type = "button";
      colorBox.className = "ant-color-picker-trigger netlist-color-trigger";
      colorBox.dataset.net = rowNet;
      colorBox.innerHTML = '<span class="ant-color-picker-color-block">' +
        '<span class="ant-color-picker-color-block-inner"></span></span>' +
        '<span class="ant-color-picker-trigger-text"></span>';
      colorBox.querySelector(".ant-color-picker-color-block-inner").style.background = color;
      colorBox.querySelector(".ant-color-picker-trigger-text").textContent =
        IBOM.ui.formatColorLabel(color);
      colorBox.addEventListener("click", function (e) {
        e.stopPropagation();
        if (!ibomState.dom.netlistPicker) {
          ibomState.dom.netlistPicker = IBOM.ui.createColorPicker({
            // 草稿只在面板内预览；确定按钮触发 onCommit 才写 netColors。
            onCommit: function (c) {
              if (ibomState.dom.netlistPickerNet !== null) IBOM.bom.setNetColor(ibomState.dom.netlistPickerNet, c);
            }
          });
        }
        ibomState.dom.netlistPickerNet = rowNet;
        ibomState.dom.netlistPicker.open(colorBox, IBOM.state.settings.netColors[rowNet] || getDefaultNetColor());
      });
      colorBox.addEventListener("contextmenu", function (e) {
        e.preventDefault();
        e.stopPropagation();
        if (ibomState.dom.netlistPicker) ibomState.dom.netlistPicker.cancel();
        IBOM.bom.setNetColor(rowNet, null);
      });
      td.appendChild(colorBox);
      td.classList.add("color-column");
      tr.appendChild(td);
    } else {
      references = bomentry;  // ponytail: 始终用完整 entry，ibomState.filter.reflookup 在 _applyFilter 里处理
      tr._references = references;  // 供命中集增量渲染（ibomState.filter.reflookup 变化时读回完整 entry）
      // Filter hidden columns
      var columns = IBOM.state.settings.columnOrder.filter(e => !IBOM.state.settings.hiddenColumns.includes(e));
      columns.forEach((column) => {
        if (column === placeholderColumn) {
          var n = 1;
          if (column === "checkboxes")
            n = IBOM.state.settings.checkboxes.length;
          for (i = 0; i < n; i++) {
            td = placeHolderElements.shift();
            tr.appendChild(td);
          }
          return;
        } else if (column === "checkboxes") {
          for (var checkbox of IBOM.state.settings.checkboxes) {
            if (checkbox) {
              td = document.createElement("TD");
              td.classList.add("bom-checkbox");  // 与表头同 class，锁定列宽对齐（否则 fixed 布局下表头/表体列错位）
              var input = document.createElement("input");
              input.type = "checkbox";
              [input.onchange, td.ontouchstart, td.ontouchend] = createCheckboxHandlers(input, checkbox, references, tr);
              setBomCheckboxState(checkbox, input, references);
              if (input.checked && IBOM.state.settings.markWhenChecked == checkbox) {
                tr.classList.add("checked");
              }
              td.appendChild(input);
              tr.appendChild(td);
            }
          }
        } else if (column === "References") {
          td = document.createElement("TD");
          td.classList.add("references");
          // 完整 ref 串保留在 DOM（textContent 含全部位号，CSS 只隐藏溢出），
          // 过滤/查找仍能命中被截断隐藏的位号。
          var clampDiv = document.createElement("div");
          clampDiv.classList.add("refs-clamp");
          td.appendChild(clampDiv);
          var badge = document.createElement("span");
          badge.classList.add("refs-more");
          badge.style.display = "none";
          td.appendChild(badge);
          tr._cells.refs = td;
          tr._cells.clamp = clampDiv;
          tr._cells.badge = badge;
          // 双击打开完整位号浮层；仅 grouped 有意义（ungrouped 每行只一个位号）。
          // 闭包须捕获每行自己的 entry（tr._references），不能用循环共享的
          // var references（它指向最后一行，导致双击任何行都弹最后一行的位号）。
          td.addEventListener("dblclick", function(e) {
            e.stopPropagation();
            if (IBOM.state.settings.bommode !== "grouped") return;
            openRefsPopup(tr._references);
          });
          // 初始填充（ibomState.filter.reflookup 激活时只填命中位号，见 renderRefsCell）。
          renderRefsCell(td, references);
          tr.appendChild(td);
        } else if (column === "Quantity" && IBOM.state.settings.bommode == "grouped") {
          // Quantity（ibomState.filter.reflookup 激活时显示 m/n，见 renderQuantityCell）
          td = document.createElement("TD");
          td.classList.add("quantity");
          renderQuantityCell(td, references);
          tr._cells.quantity = td;
          tr.appendChild(td);
        } else if (column === "Assembly") {
          // 装配类型 SMT/DIP：通孔焊盘优先，见 mountTypeOf。
          td = document.createElement("TD");
          td.classList.add("assembly");
          renderAssemblyCell(td, references);
          tr.appendChild(td);
        } else {
          var field_index = config.fields.indexOf(column)
          if (field_index < 0)
            return;
          td = document.createElement("TD");
          td.dataset.field = field_index;  // 供 _applyFilter 重绘字段列（高亮随查找串刷新）
          renderFieldCell(td, references, field_index);
          tr._cells.fields.push(td);
          tr.appendChild(td);
        }
      });
    }
    frag.appendChild(tr);
    var handler = createRowHighlightHandler(tr.id, references, netname);
    // 事件绑定交给 tbody 委托；这里只保留行到 handler 的引用供程序化高亮使用。
    tr._highlightHandler = handler;
    ibomState.highlight.handlers.push({
      id: tr.id,
      handler: handler,
    });
    if (references !== null) {
      for (var refIndex of references.map(r => r[1])) {
        ibomState.highlight.footprintIndexToHandler[refIndex] = handler;
        ibomState.highlight.footprintIndexToRefs.set(refIndex, references);
      }
    }
    if (netname !== null) {
      ibomState.highlight.netsToHandler[netname] = handler;
    }
  }
  ibomState.dom.bom.appendChild(frag);
  vbInit();  // 先装窗口（量行高），再让 _applyFilter 写入过滤可见性
  _applyFilter(ibomState.dom.bomtable);  // ponytail: 全建完后统一切 display
  updateRefsBadges();  // 长位号截断徽标（在列宽稳定后测量）
  // 不在建表时自动选中任何行；筛选切换的定位由 revealSelectedRow 只在
  // 「用户已选中且仍命中」时触发，避免替操作人员改变选择。
  IBOM.events.emitEvent(
    IBOM.EVENT_TYPES.BOM_BODY_CHANGE_EVENT, {
    reflookup: ibomState.filter.reflookup,
    checkboxes: IBOM.state.settings.checkboxes,
    bommode: IBOM.state.settings.bommode,
  });
}

// 表格空状态的唯一入口：所有「有没有可见行」的判定都归一到这里，
// 由 _applyFilter 传入 visibleCount，集中切换空提示/表头/表体/滚动体，
// 避免出现第二处各自写 display 的重复实现。
function updateBomEmptyState(visibleCount) {
  var empty = document.getElementById("bomempty");
  var table = document.getElementById("bomtable");
  if (!empty || !table) return;
  var isEmpty = visibleCount === 0;
  empty.style.display = isEmpty ? "" : "none";
  table.style.display = isEmpty ? "none" : "";
  var header = document.querySelector(".bom-header");
  var bodyEl = document.querySelector(".bom-body");
  if (header) header.style.display = isEmpty ? "none" : "";
  if (bodyEl) bodyEl.style.display = isEmpty ? "none" : "";
}

// ponytail: 过滤/查找只切 display:none，避免每次敲字符重建 tbody DOM。
// 输入 ibomState.dom.bomtable 是当前排序后的完整列表，每行 tr.dataset.idx 对应其在列表中的下标。
// grouped 下筛选激活时，行仍显示（整组命中即显示），但位号单元格只渲染命中位号，
// 数量列显示 m/n；ungrouped 下每行一位号，天然只显示命中行。两种模式下可见行的
// 位号列与字段列都会在查找串变化时重绘，保证 <mark> 高亮规则一致。
function _applyFilter(sortedTable) {
  var grouped = IBOM.state.settings.bommode == "grouped";
  var active = isFilterActive();
  var visibleCount = 0;
  for (var row of bombody.childNodes) {
    var idx = row.dataset.idx;
    if (idx === undefined) continue;
    var entry = sortedTable[idx];
    var show = true;
    if (active && !entryMatches(entry)) show = false;
    // 虚拟窗口下过滤结果先记入命中序列，display 由 vbApply 按窗口差集统一写；
    // 这里直接写会破坏「只改进出窗口行」的增量前提。
    if (ibomState.virtual.rows.length) {
      ibomState.virtual.filterVisible[+idx] = show;
      ibomState.virtual.filterSeqDirty = true;
    } else {
      row.style.display = show ? "" : "none";
    }
    if (!show) continue;
    visibleCount++;
    // 网络清单没有 _references：网络名列随查找串刷新，否则切到 netlist 后
    // 再改查询时 <mark> 停留在建表时的旧状态（过滤生效但不高亮）。
    if (IBOM.state.settings.bommode == "netlist") {
      renderNetCell(row._cells.net, sortedTable[idx]);
    }
    // 字段列（Value/Footprint）高亮随查找串刷新：字段列 td 带 data-field，
    // 重绘使 highlightFilter 生效（此前字段列只在建表渲染一次，高亮永远失效）。
    if (row._references) {
      var fieldTds = row._cells.fields;
      for (var ft of fieldTds) {
        renderFieldCell(ft, row._references, +ft.dataset.field);
      }
    }
    // 位号列与字段列共用同一高亮刷新路径：ungrouped 也必须重绘，
    // 否则查找串变化时位号列的 <mark> 停留在建表时的状态（字段列却已刷新）。
    if (row._references) {
      renderRefsCell(row._cells.refs, row._references);
    }
    // grouped 命中渲染：数量列显示 m/n。
    if (grouped && row._references) {
      renderQuantityCell(row._cells.quantity, row._references);
    }
  }
  // 空状态统一入口（表格上方提示 + 隐藏表头/表体/滚动体）。
  updateBomEmptyState(visibleCount);
  // 过滤写完后先实测当前可见行的新高度，再由窗口重新合并 display。
  // 这一步必须在 vbApply 之前：过滤改写了位号/字段列内容，行高可能变矮，
  // 缓存不更新会让 spacer 偏高，滚到底部出现回弹。
  if (ibomState.virtual.rows.length) {
    vbRemeasureShown();
    vbApply();
  }
}

// 渲染位号单元格：过滤激活时只填命中位号，否则填完整位号串。
// 无论过滤与否都保持 3 行截断：命中项再多也只占 1–3 行，超出用 +N 提示，
// 双击开浮层看全部。这样 grouped 行高收敛，虚拟窗口的前缀和才稳定。
function renderRefsCell(td, references) {
  if (!td) return;
  var clamp = td.querySelector(".refs-clamp");
  if (!clamp) return;
  var refs = isFilterActive() ? matchingRefs(references) : references;
  // 逐位号渲染：合并态下已勾选（markedFootprints）的位号标绿，未勾选保持默认；
  // 查找高亮（<mark>）与勾选绿互不冲突（绿作用在 <span> 上，mark 在内部）。
  var marked = IBOM.state.markedFootprints;
  var html = refs.map(function (r) {
    var label = highlightFilter(r[0]);
    return marked.has(r[1]) ? '<span class="ref-checked">' + label + '</span>' : label;
  }).join(", ");
  clamp.innerHTML = html;
}

// 装配类型：判定一组 footprint 的贴装方式（SMT 贴片 / DIP 插件）。
function mountTypeOf(references) {
  return IBOM.pure.mountTypeForRefs(
    references,
    pcbdata.footprints,
    typeof padmounts !== "undefined" ? padmounts : null
  );
}

// 渲染装配类型列：SMT/DIP，用 Ant Tag 形态着色区分。
function renderAssemblyCell(td, references) {
  if (!td) return;
  var type = mountTypeOf(references);
  if (!type) { td.textContent = ""; return; }
  var tag = document.createElement("span");
  tag.className = "ant-tag ant-tag-" + (type === "SMT" ? "smd" : "dip");
  tag.textContent = type;
  td.textContent = "";
  td.appendChild(tag);
}

// 字段列：组内去重值用 ", " 连接，命中项高亮；建表与 _applyFilter 共用，
// 确保查找串变化时与位号列同步刷新。
function renderFieldCell(td, references, field_index) {
  if (!td) return;
  var valueSet = new Set();
  references.map(r => r[1]).forEach((id) => valueSet.add(pcbdata.bom.fields[id][field_index]));
  var output = new Array();
  for (let item of valueSet) {
    const visible = highlightFilter(String(item));
    // 仅对 http/https 链接生成 <a>，其余一律当纯文本（既防 javascript: 等
    // 协议注入，也避免 PCB 字段值里的引号破坏 href 属性）。
    if (typeof item === 'string' && /^https?:\/\//i.test(item)) {
      output.push(`<a href="${escapeHtml(item)}" target="_blank" rel="noopener">${visible}</a>`);
    } else {
      output.push(visible);
    }
  }
  td.innerHTML = output.join(", ");
}

// 渲染数量列：grouped 聚合用 Ant Badge 呈现数量；ibomState.filter.reflookup 激活时显示 m/n
// （命中 m / 整组 n），否则仅显示 n。ungrouped 无此列。
function renderQuantityCell(td, references) {
  if (!td) return;
  // m/n 命中态只在文本查找（ref 级命中）下有意义；
  // 装配类型筛选是 entry 级（整组全显），数量仍显示纯 n。
  var hit = !!ibomState.filter.reflookup;
  var m = hit ? matchingRefs(references).length : references.length;
  var total = references.length;
  // Ant Badge 形态：数字胶囊，命中态拆分 m/n 两级视觉。
  var badge = document.createElement("span");
  badge.className = "ant-badge-count";
  if (hit) {
    badge.setAttribute("data-ant-tip", m + " / " + total);
    var mEl = document.createElement("span");
    mEl.className = "badge-hit";
    mEl.textContent = m;
    var sep = document.createElement("span");
    sep.className = "badge-total";
    sep.textContent = "/";
    var nEl = document.createElement("span");
    nEl.className = "badge-total";
    nEl.textContent = total;
    badge.appendChild(mEl);
    badge.appendChild(sep);
    badge.appendChild(nEl);
    td.classList.add("quantity-hit");
  } else {
    badge.textContent = total;
    badge.setAttribute("data-ant-tip", String(total));
    td.classList.remove("quantity-hit");
  }
  td.textContent = "";
  td.appendChild(badge);
}

ibomState.ui.refsBadgeProbe = null;
// 长位号徽标：textContent 保留完整位号，CSS 截断超过 3 行时显示 +N；
// 列宽变化后必须重测，否则 N 停留在旧宽度下的结果。
function updateRefsBadges() {
  var clampLineHeight = 1.45;  // 与 CSS .refs-clamp 的 line-height 一致
  // 第一遍只读、第二遍只写。原实现逐行交替「写 badge」与「读下一行 clamp」，
  // 716 行会触发数百次强制同步布局（实测重建表格 352 次 layout）。
  var pending = [];
  for (var row of bombody.childNodes) {
    if (row.style.display === "none") continue;
    var cells = row._cells;
    var clamp = cells && cells.clamp;
    var badge = cells && cells.badge;
    if (!clamp || !badge) continue;
    var fullText = clamp.textContent;
    var refs = fullText.split(",").map(s => s.trim()).filter(Boolean);
    if (refs.length <= 1) {
      pending.push({ badge: badge, hide: true });
      continue;
    }
    var lineH = parseFloat(getComputedStyle(clamp).lineHeight) || (parseFloat(getComputedStyle(clamp).fontSize) * clampLineHeight);
    var maxLines = 3;
    var visibleCount = refs.length;
    // 简单近似：用 scrollHeight 与 3 行高比较判断是否溢出。
    if (clamp.scrollHeight > clamp.clientHeight + 1 && clamp.clientHeight > 0) {
      // 探针须复刻 .refs-clamp 的 word-break:break-all，否则可见数偏大、+N 不显示。
      var clampStyle = getComputedStyle(clamp);
      // 模块级单探针复用，避免拖分栏时每行增删 DOM 触发同步布局。
      if (!ibomState.ui.refsBadgeProbe) ibomState.ui.refsBadgeProbe = document.createElement("div");
      ibomState.ui.refsBadgeProbe.style.cssText = "visibility:hidden;position:absolute;left:-9999px;top:0;"
        + "box-sizing:border-box;width:" + clamp.clientWidth + "px;"
        + "font-size:" + clampStyle.fontSize + ";"
        + "line-height:" + clampStyle.lineHeight + ";"
        + "font-family:" + clampStyle.fontFamily + ";"
        + "word-wrap:break-word;word-break:break-all;";
      var probe = ibomState.ui.refsBadgeProbe;
      if (!probe.parentNode) document.body.appendChild(probe);
      // 上界用真实 clientHeight（3 行截断后的实际像素高），比 lineHeight*3
      // 的四舍五入更稳；lineH 仅作 clientHeight 不可用时的兜底。
      var maxHeight = clamp.clientHeight > 0 ? clamp.clientHeight : lineH * maxLines;
      // scrollHeight(n) 对 n 单调不减：二分找最后一个放得下的前缀。
      // 原实现逐 n 写探针再读 scrollHeight，长位号组每行 O(refs) 次强制布局。
      visibleCount = IBOM.pure.largestFittingPrefix(refs.length - 1, function (n) {
        probe.textContent = refs.slice(0, n).join(", ");
        return probe.scrollHeight;
      }, maxHeight);
    }
    pending.push({ badge: badge, hidden: refs.length - visibleCount });
  }
  // 集中写入：避免 badge 写入使布局失效后，下一行的 clamp 读取再强制重排。
  for (var p of pending) {
    if (p.hide || p.hidden <= 0) {
      p.badge.style.display = "none";
    } else {
      p.badge.textContent = "+" + p.hidden;
      p.badge.style.display = "inline";
      p.badge.setAttribute("aria-label", IBOM.i18n.text("menu.moreRefsBadge").replace("{n}", p.hidden));
    }
  }
  if (ibomState.ui.refsBadgeProbe && ibomState.ui.refsBadgeProbe.parentNode) {
    ibomState.ui.refsBadgeProbe.parentNode.removeChild(ibomState.ui.refsBadgeProbe);
  }
}

// 分栏/列宽/窗口变化合帧重测：拖拽 move 每帧最多测一次，避免 400+ 行
// 逐行建探针阻塞拖拽；松手与双击时同步再测一次，保证最终态准确。
ibomState.ui.refsBadgeRaf = 0;
ibomState.ui.refsPopupKeyHandler = null;
ibomState.ui.refsPopupReturnFocus = null;
function scheduleRefsBadges() {
  if (ibomState.ui.refsBadgeRaf) return;
  ibomState.ui.refsBadgeRaf = requestAnimationFrame(function () {
    ibomState.ui.refsBadgeRaf = 0;
    updateRefsBadges();
  });
}

// 双击位号单元格：完整位号浮层（Ant Modal 复刻）。
// 逐位号一行展开显示，每行带 checkbox 联动 BOM 勾选列（单一位号粒度），
// 点击行文本定位高亮该位号。不再提供搜索框。
function openRefsPopup(references) {
  var previousFocus = document.activeElement;
  hideRefsPopup();
  ibomState.ui.refsPopupReturnFocus = previousFocus;
  var overlay = document.createElement("div");
  overlay.id = "refs-popup";
  overlay.addEventListener("click", function (e) { if (e.target === overlay) hideRefsPopup(); });

  var panel = document.createElement("div");
  panel.className = "refs-popup-panel";
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-modal", "true");
  panel.setAttribute("tabindex", "-1");

  // 头：标题 + 关闭。
  var header = document.createElement("div");
  header.className = "refs-popup-header";
  var title = document.createElement("span");
  title.className = "refs-popup-title";
  title.textContent = IBOM.i18n.text("menu.refsPopupTitle") + " (" + references.length + ")";
  var closeX = document.createElement("button");
  closeX.className = "settings-close";
  closeX.textContent = "✕";
  closeX.setAttribute("aria-label", IBOM.i18n.text("menu.refsPopupClose"));
  closeX.addEventListener("click", hideRefsPopup);
  header.appendChild(title);
  header.appendChild(closeX);
  panel.appendChild(header);

  // 勾选列：联动 markWhenChecked（若空则 checkboxes[0]），单一位号粒度。
  var checkboxCol = IBOM.state.settings.markWhenChecked
    || (IBOM.state.settings.checkboxes[0] || "");

  // 工具行：全选 / 清空。
  var toolbar = document.createElement("div");
  toolbar.className = "refs-popup-toolbar";
  var selAll = document.createElement("span");
  selAll.className = "refs-popup-link";
  selAll.textContent = IBOM.i18n.text("menu.refsPopupSelectAll");
  var selNone = document.createElement("span");
  selNone.className = "refs-popup-link";
  selNone.textContent = IBOM.i18n.text("menu.refsPopupSelectNone");
  toolbar.appendChild(selAll);
  toolbar.appendChild(selNone);
  panel.appendChild(toolbar);

  // 位号列表：每行 checkbox + 位号，逐行展开。
  var list = document.createElement("div");
  list.className = "refs-popup-list";
  panel.appendChild(list);

  var checkboxes = [];  // { refIndex, label, input }

  function setRefChecked(refIndex, checked) {
    var refsSet = getStoredCheckboxRefs(checkboxCol);
    var storedCsv = IBOM.pure.applyCheckboxRefs(refsSet, [refIndex], checked);
    IBOM.state.settings.checkboxStoredRefs[checkboxCol] = storedCsv;
    IBOM.storage.write("checkbox_" + checkboxCol, storedCsv);
    // 联动 markedFootprints（若该列是 markWhenChecked）。
    if (checkboxCol === IBOM.state.settings.markWhenChecked) {
      if (checked) IBOM.state.markedFootprints.add(refIndex);
      else IBOM.state.markedFootprints.delete(refIndex);
    }
    updateCheckboxStats(checkboxCol);
    if (checkboxCol === IBOM.state.settings.markWhenChecked) IBOM.render.renderNow("all", "highlight");
    // 同步 BOM 表行内勾选三态：直接重建（与其它勾选路径一致），
    // 弹窗挂在 body 上不受影响。
    IBOM.bom.populateBomTable(true);
  }

  // 全选/全不选批量路径：只解析一次 CSV、只写一次 storage、只刷新一次。
  // 逐项走 setRefChecked 会把 O(N) 的 CSV 解析和 localStorage 写放大到 O(N²)/N 次。
  function setRefsCheckedBatch(items, checked) {
    if (!items.length) return;
    var refsSet = getStoredCheckboxRefs(checkboxCol);
    var storedCsv = IBOM.pure.applyCheckboxRefs(
      refsSet, items.map(function (c) { return c.refIndex; }), checked);
    IBOM.state.settings.checkboxStoredRefs[checkboxCol] = storedCsv;
    IBOM.storage.write("checkbox_" + checkboxCol, storedCsv);
    if (checkboxCol === IBOM.state.settings.markWhenChecked) {
      for (var c of items) {
        if (checked) IBOM.state.markedFootprints.add(c.refIndex);
        else IBOM.state.markedFootprints.delete(c.refIndex);
      }
    }
    updateCheckboxStats(checkboxCol);
  }

  function refreshAfterBatch() {
    if (checkboxCol === IBOM.state.settings.markWhenChecked) IBOM.render.renderNow("all", "highlight");
    IBOM.bom.populateBomTable(true);
  }

  var refsSet = getStoredCheckboxRefs(checkboxCol);
  // let r/cb：每次迭代独立绑定，闭包(change/click)不共享循环末项。
  for (let r of references) {
    var item = document.createElement("div");
    item.className = "refs-popup-item";
    let cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = refsSet.has(r[1]);
    cb.addEventListener("change", function () { setRefChecked(r[1], cb.checked); });
    var refLabel = document.createElement("span");
    refLabel.className = "refs-popup-ref";
    refLabel.textContent = r[0];
    item.appendChild(cb);
    item.appendChild(refLabel);
    // 点击行（非 checkbox）→ 高亮定位该位号，不切勾选。
    item.addEventListener("click", function (e) {
      if (e.target === cb) return;
      var h = ibomState.highlight.footprintIndexToHandler[r[1]];
      if (h) h();
      // handler 已把 ibomState.highlight.currentHighlightedRowId 指向重建后的行；不能用旧对象引用
      // indexOf(references)，否则勾选后列表重建会滚到不存在的 bomrow0。
      if (ibomState.highlight.currentHighlightedRowId) {
        IBOM.util.smoothScrollToRow(ibomState.highlight.currentHighlightedRowId);
      }
    });
    list.appendChild(item);
    checkboxes.push({ refIndex: r[1], label: refLabel, input: cb });
  }

  selAll.addEventListener("click", function () {
    var changed = [];
    for (var c of checkboxes) {
      if (c.input.checked) continue;  // 已勾选无需写存储/重建
      c.input.checked = true;
      changed.push(c);
    }
    setRefsCheckedBatch(changed, true);
    if (changed.length) refreshAfterBatch();
  });
  selNone.addEventListener("click", function () {
    var changed = [];
    for (var c of checkboxes) {
      if (!c.input.checked) continue;
      c.input.checked = false;
      changed.push(c);
    }
    setRefsCheckedBatch(changed, false);
    if (changed.length) refreshAfterBatch();
  });

  // 底：复制 + 关闭。
  var footer = document.createElement("div");
  footer.className = "refs-popup-footer";
  var copyBtn = document.createElement("button");
  copyBtn.className = "ant-btn";
  copyBtn.textContent = IBOM.i18n.text("menu.refsPopupCopy");
  copyBtn.addEventListener("click", function () {
    IBOM.util.copyText(references.map(r => r[0]).join(", "), function (ok) {
      IBOM.util.flashCopyFeedback(copyBtn, ok);
    });
  });
  var closeBtn = document.createElement("button");
  closeBtn.className = "ant-btn";
  closeBtn.textContent = IBOM.i18n.text("menu.refsPopupClose");
  closeBtn.addEventListener("click", hideRefsPopup);
  footer.appendChild(copyBtn);
  footer.appendChild(closeBtn);
  panel.appendChild(footer);

  overlay.appendChild(panel);
  // 挂到 topmostdiv（而非 body）：深色令牌（.dark.topmostdiv 作用域）才能
  // 生效，弹窗背景跟随主题；fixed 定位不受父 overflow:hidden 裁剪。
  topmostdiv.appendChild(overlay);

  // Ant Modal：ESC 关闭 + Tab 焦点收拢在弹窗内 + 关闭后归还焦点。
  ibomState.ui.refsPopupKeyHandler = function (e) {
    if (e.key === "Escape") {
      e.preventDefault();
      hideRefsPopup();
      return;
    }
    if (e.key !== "Tab") return;
    var focusables = panel.querySelectorAll(
      "button:not(:disabled), input:not(:disabled), a[href], [tabindex]:not([tabindex='-1'])");
    if (!focusables.length) return;
    var first = focusables[0], last = focusables[focusables.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  };
  document.addEventListener("keydown", ibomState.ui.refsPopupKeyHandler);
  closeX.focus();
}

function hideRefsPopup() {
  if (ibomState.ui.refsPopupKeyHandler) {
    document.removeEventListener("keydown", ibomState.ui.refsPopupKeyHandler);
    ibomState.ui.refsPopupKeyHandler = null;
  }
  var el = document.getElementById("refs-popup");
  if (el) el.remove();
  if (ibomState.ui.refsPopupReturnFocus && ibomState.ui.refsPopupReturnFocus.focus) {
    ibomState.ui.refsPopupReturnFocus.focus();
  }
  ibomState.ui.refsPopupReturnFocus = null;
}

function highlightPreviousRow() {
  if (!ibomState.highlight.handlers.length) return;  // 空 BOM/无网络时无行可导航
  if (!ibomState.highlight.currentHighlightedRowId) {
    ibomState.highlight.handlers[ibomState.highlight.handlers.length - 1].handler();
  } else {
    if (ibomState.highlight.handlers.length > 1 &&
      ibomState.highlight.handlers[0].id == ibomState.highlight.currentHighlightedRowId) {
      ibomState.highlight.handlers[ibomState.highlight.handlers.length - 1].handler();
    } else {
      for (var i = 0; i < ibomState.highlight.handlers.length - 1; i++) {
        if (ibomState.highlight.handlers[i + 1].id == ibomState.highlight.currentHighlightedRowId) {
          ibomState.highlight.handlers[i].handler();
          break;
        }
      }
    }
  }
  IBOM.util.smoothScrollToRow(ibomState.highlight.currentHighlightedRowId);
}

function highlightNextRow() {
  if (!ibomState.highlight.handlers.length) return;  // 空 BOM/无网络时无行可导航
  if (!ibomState.highlight.currentHighlightedRowId) {
    ibomState.highlight.handlers[0].handler();
  } else {
    if (ibomState.highlight.handlers.length > 1 &&
      ibomState.highlight.handlers[ibomState.highlight.handlers.length - 1].id == ibomState.highlight.currentHighlightedRowId) {
      ibomState.highlight.handlers[0].handler();
    } else {
      for (var i = 1; i < ibomState.highlight.handlers.length; i++) {
        if (ibomState.highlight.handlers[i - 1].id == ibomState.highlight.currentHighlightedRowId) {
          ibomState.highlight.handlers[i].handler();
          break;
        }
      }
    }
  }
  IBOM.util.smoothScrollToRow(ibomState.highlight.currentHighlightedRowId);
}

