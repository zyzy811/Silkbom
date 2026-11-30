/* window.IBOM.table：BOM 表头拖拽排序与列宽调整；由 ibom.js 注入回调驱动。 */
window.IBOM.table = (function () {

// 表头/表体分离后两表各自持有 colgroup；用同一份列宽快照保持列对齐。
// 参考 Ant Table（table-layout: fixed + colgroup 显式宽度）：宽度单一来源为
// 快照数组，拖拽时只改相邻两列，不再从实时 DOM 反读造成全表联动漂移。
let _colWidths = null;
let _colSignature = "";

function headThs() {
  const head = document.getElementById('bomhead');
  const row = head && head.firstElementChild;
  return row ? Array.from(row.children) : [];
}

// Ant Table 单元格使用 overflow-wrap: break-word；窄列必须留出至少 3 个汉字
// 的标题空间，否则「已焊接」被压到 19px 后序号列甚至换行。
function columnKind(th) {
  if (th.classList.contains('numCol')) return 'num';
  if (th.classList.contains('bom-checkbox')) return 'checkbox';
  if (th.classList.contains('assembly')) return 'assembly';
  if (th.classList.contains('quantity')) return 'quantity';
  if (th.classList.contains('references')) return 'references';
  if (th.classList.contains('value')) return 'value';
  if (th.classList.contains('footprint')) return 'footprint';
  return 'other';
}

function minColWidth(th) {
  const kind = columnKind(th);
  if (kind === 'num' || kind === 'other') return 44;
  if (kind === 'checkbox') return 26;
  if (kind === 'assembly') return 64;
  return 44;
}

// DOM 层只识别列类型；夹取与比例分配由 pure.js 单一实现，便于 Node 单测。
function clampColWidths(widths, ths, total) {
  return IBOM.pure.clampColumnWidths(widths, ths.map(minColWidth), total);
}

// 首次建表时按列类型给出接近原有比例的初始宽度；后续一律沿用快照，
// 不从被 CSS/fixed 布局改写过的 th 宽度反读。
function preferredColWidths(ths, total) {
  return IBOM.pure.preferredColumnWidths(ths.map(columnKind), total);
}

function measureColWidths() {
  const ths = headThs();
  if (!ths.length) return [];
  const table = document.getElementById('bomheadtable');
  // 先撤销上一轮 min-width 才能量到真实容器宽度；否则窄面板撑开表格后，
  // 再把面板拖宽时 table.clientWidth 被自己的 min-width 锁住，回不到新宽度。
  if (table) table.style.minWidth = '';
  const total = table ? table.clientWidth : ths.reduce((s, th) => s + th.getBoundingClientRect().width, 0);
  const signature = ths.map(th => th.getAttribute('col_name') || th.className).join('|');
  let base;
  if (_colWidths && signature === _colSignature && _colWidths.length === ths.length) {
    base = _colWidths.map(w => w * total);
  } else {
    _colSignature = signature;
    base = preferredColWidths(ths, total);
    _colWidths = base.map(w => w / (total || 1));
  }
  // 快照存比例而非像素：窄面板触发最小宽度夹取后，面板拖宽时仍能按原比例
  // 恢复；若把夹过的像素写回快照，勾选列会被永久放大（实测 46px→109px）。
  return clampColWidths(base, ths, total);
}

// persist=false 用于容器缩放引起的重算：只刷新 colgroup，不改写用户拖拽过的
// 列宽比例。拖拽手柄传 true（默认值）提交新的比例快照。
function writeColWidths(widths, persist) {
  if (!widths.length) return;
  const total = widths.reduce((a, b) => a + b, 0) || 1;
  if (persist !== false) _colWidths = widths.map(w => w / total);
  const cols = widths.map(w => `<col style="width:${(w * 100 / total).toFixed(4)}%">`).join('');
  for (const id of ['bomheadtable', 'bomtable']) {
    const table = document.getElementById(id);
    if (!table) continue;
    const old = table.querySelector('colgroup');
    if (old) old.remove();
    // 百分比列在容器变窄时会把「已焊接」压到比勾选框还窄，勾选框溢出单元格。
    // min-width 锁住夹过最小值后的表宽，超出部分交给 .bom-body 横向滚动。
    table.style.minWidth = Math.ceil(total) + 'px';
    const group = document.createElement('colgroup');
    group.innerHTML = cols;
    table.insertBefore(group, table.firstChild);
  }
  syncBomScrollbarWidth();
}

function syncBomColgroup() {
  writeColWidths(measureColWidths(), false);
  // 列宽变化会改变折行与行高；虚拟窗口的行高前缀和须跟着重测，否则滚动错位。
  if (IBOM.bom && IBOM.bom.invalidateVirtualRows) IBOM.bom.invalidateVirtualRows();
}

function syncBomScrollbarWidth() {
  const body = document.querySelector('.bom-body');
  const wrap = document.getElementById('bomtablewrap');
  if (!body || !wrap) return;
  wrap.style.setProperty('--bom-scrollbar-w', `${body.offsetWidth - body.clientWidth}px`);
}

// 表头与表体横向滚动同步（Ant Table scroll.x 行为）：表头容器 overflow:hidden，
// 随表体 scrollLeft 平移内层 table，保证勾选列始终对齐其单元格。
function syncBomHeaderScroll() {
  const body = document.querySelector('.bom-body');
  const head = document.getElementById('bomheadtable');
  if (!body || !head) return;
  head.style.transform = body.scrollLeft ? `translateX(${-body.scrollLeft}px)` : '';
}

// 容器宽度变化（窗口缩放 / 分栏拖拽 / 布局切换）后重算列宽快照。百分比
// colgroup 自己不会重夹最小宽度，必须显式调用；用 rAF 合并连续拖拽事件。
let _lastWrapWidth = -1;
let _bomWidthObserved = false;
function observeBomWidth() {
  if (_bomWidthObserved) return;
  const wrap = document.getElementById('bomtablewrap');
  if (!wrap) return;
  _bomWidthObserved = true;
  const body = document.querySelector('.bom-body');
  if (body) body.addEventListener('scroll', syncBomHeaderScroll);
  if (typeof ResizeObserver === 'undefined') {
    window.addEventListener('resize', syncBomColgroup);
    return;
  }
  new ResizeObserver(function () {
    const w = wrap.clientWidth;
    if (w === _lastWrapWidth) return;
    _lastWrapWidth = w;
    requestAnimationFrame(syncBomColgroup);
  }).observe(wrap);
}

// 表头列拖拽：只在 #bomhead 上挂一次委托监听，表头重建后无需逐 th 绑定。
var _columnDragBound = false;
function bindHeaderColumnDrag() {
  // 拖拽预览挂到外层容器（flex 定位参照），表头单独从 #bomhead 取。
  const bom = document.getElementById('bomtablewrap');
  const head = document.getElementById('bomhead');
  if (!bom || !head || _columnDragBound) return;

  let dragName;
  let placeHolderElements;
  let draggingElement;
  let forcePopulation;
  let xOffset;
  let yOffset;
  let wasDragged;

  const mouseUpHandler = function(e) {
    draggingElement.remove();

    bom.style.removeProperty("user-select");

    document.removeEventListener('mousemove', mouseMoveHandler);
    document.removeEventListener('mouseup', mouseUpHandler);

    if (wasDragged) {
      populateBomTable();
    }
  }

  const mouseMoveHandler = function(e) {
    wasDragged = true;

    draggingElement.style.removeProperty("display");

    draggingElement.style.left = `${e.screenX - xOffset}px`;
    draggingElement.style.top = `${e.screenY - yOffset}px`;

    if (forcePopulation) {
      forcePopulation = false;
      var phe = Array.from(placeHolderElements);
      populateBomHeader(dragName, phe);
      populateBomBody(dragName, phe);
      syncBomColgroup();
    }

    var hiddenColumns = Array.from(IBOM.state.settings.hiddenColumns);
    // 展开模式无数量列；未配置勾选字段时隐藏勾选列。
    if (IBOM.state.settings.bommode === "ungrouped")
      hiddenColumns.push("Quantity");
    if (IBOM.state.settings.checkboxes.length == 0)
      hiddenColumns.push("checkboxes");

    // 表头按勾选列 / 扩展字段 / 普通列分组
    const bh = document.getElementById("bomhead");
    var headers = Array.from(bh.querySelectorAll("th"))
    headers.shift() // numCol is not part of the columnOrder
    var headerGroups = []
    var lastCompoundClass = null;
    for (var i = 0; i < IBOM.state.settings.columnOrder.length; i++) {
      var cElem = IBOM.state.settings.columnOrder[i];
      if (hiddenColumns.includes(cElem)) {
        headerGroups.push([]);
        continue;
      }
      var elem = headers.filter(e => getColumnOrderName(e) === cElem)[0];
      if (elem.classList.contains("bom-checkbox")) {
        if (lastCompoundClass === "bom-checkbox") {
          var cbGroup = headerGroups.pop();
          cbGroup.push(elem);
          headerGroups.push(cbGroup);
        } else {
          lastCompoundClass = "bom-checkbox";
          headerGroups.push([elem])
        }
      } else {
        headerGroups.push([elem])
      }
    }

    // Copy IBOM.state.settings.columnOrder
    var columns = Array.from(IBOM.state.settings.columnOrder)

    // Set up array with indices of hidden columns
    var hiddenIndices = hiddenColumns.map(e => IBOM.state.settings.columnOrder.indexOf(e));
    var dragIndex = columns.indexOf(dragName);
    var swapIndex = dragIndex;
    var swapDone = false;

    // Check if the current dragged element is swapable with the left or right element
    if (dragIndex > 0) {
      // Get left headers boundingbox
      swapIndex = dragIndex - 1;
      while (hiddenIndices.includes(swapIndex) && swapIndex > 0)
        swapIndex--;
      if (!hiddenIndices.includes(swapIndex)) {
        var box = getBoundingClientRectFromMultiple(headerGroups[swapIndex]);
        if (e.clientX < box.left + window.scrollX + (box.width / 2)) {
          var swapElement = columns[dragIndex];
          columns.splice(dragIndex, 1);
          columns.splice(swapIndex, 0, swapElement);
          forcePopulation = true;
          swapDone = true;
        }
      }
    }
    if ((!swapDone) && dragIndex < headerGroups.length - 1) {
      // Get right headers boundingbox
      swapIndex = dragIndex + 1;
      while (hiddenIndices.includes(swapIndex))
        swapIndex++;
      if (swapIndex < headerGroups.length) {
        box = getBoundingClientRectFromMultiple(headerGroups[swapIndex]);
        if (e.clientX > box.left + window.scrollX + (box.width / 2)) {
          swapElement = columns[dragIndex];
          columns.splice(dragIndex, 1);
          columns.splice(swapIndex, 0, swapElement);
          forcePopulation = true;
          swapDone = true;
        }
      }
    }

    // Write back change to storage
    if (swapDone) {
      IBOM.state.settings.columnOrder = columns
      IBOM.storage.write("columnOrder", JSON.stringify(columns));
    }

  }

  const mouseDownHandler = function(e) {
    var target = e.target.closest && e.target.closest("th");
    if (!target || target.closest("#bomhead") !== head || target.classList.contains("numCol")) return;

    // Used to check if a dragging has ever happened
    wasDragged = false;

    // Create new element which will be displayed as the dragged column
    draggingElement = document.createElement("div")
    draggingElement.classList.add("dragging");
    draggingElement.style.display = "none";
    draggingElement.style.position = "absolute";
    draggingElement.style.overflow = "hidden";

    // Get bomhead and bombody elements
    const bh = document.getElementById("bomhead");
    const bb = document.getElementById("bombody");

    // Get all compound headers for the current column
    var compoundHeaders;
    if (target.classList.contains("bom-checkbox")) {
      compoundHeaders = Array.from(bh.querySelectorAll("th.bom-checkbox"));
    } else {
      compoundHeaders = [target];
    }

    // Create new table which will display the column
    var newTable = document.createElement("table");
    newTable.classList.add("bom");
    newTable.style.background = "white";
    draggingElement.append(newTable);

    // Create new header element
    var newHeader = document.createElement("thead");
    newTable.append(newHeader);

    // Set up array for storing all placeholder elements
    placeHolderElements = [];

    // Add all compound headers to the new thead element and placeholders
    compoundHeaders.forEach(function(h) {
      var clone = cloneElementWithDimensions(h);
      newHeader.append(clone);
      placeHolderElements.push(clone);
    });

    // Create new body element
    var newBody = document.createElement("tbody");
    newTable.append(newBody);

    // Get indices for compound headers
    var idxs = compoundHeaders.map(e => getBomTableHeaderIndex(e));

    // For each row in the BOM body...
    var rows = bb.querySelectorAll("tr");
    rows.forEach(function(row) {
      // ..get the cells for the compound column
      const tds = row.querySelectorAll("td");
      var copytds = idxs.map(i => tds[i]);
      // Add them to the new element and the placeholders
      var newRow = document.createElement("tr");
      copytds.forEach(function(td) {
        var clone = cloneElementWithDimensions(td);
        newRow.append(clone);
        placeHolderElements.push(clone);
      });
      newBody.append(newRow);
    });

    // Compute width for compound header
    var width = compoundHeaders.reduce((acc, x) => acc + x.clientWidth, 0);
    draggingElement.style.width = `${width}px`;

    // Insert the new dragging element and disable selection on BOM
    bom.insertBefore(draggingElement, null);
    bom.style.userSelect = "none";

    // Determine the mouse position offset
    xOffset = e.screenX - compoundHeaders.reduce((acc, x) => Math.min(acc, x.offsetLeft), compoundHeaders[0].offsetLeft);
    yOffset = e.screenY - compoundHeaders[0].offsetTop;

    // Get name for the column in IBOM.state.settings.columnOrder
    dragName = getColumnOrderName(target);

    // Change text and class for placeholder elements
    placeHolderElements = placeHolderElements.map(function(e) {
      var newElem = cloneElementWithDimensions(e);
      newElem.textContent = "";
      newElem.classList.add("placeholder");
      return newElem;
    });

    // On next mouse move, the whole BOM needs to be redrawn to show the placeholders
    forcePopulation = true;

      document.addEventListener('mousemove', mouseMoveHandler);
    document.addEventListener('mouseup', mouseUpHandler);
  }

  _columnDragBound = true;
  head.addEventListener("mousedown", function (e) {
    if (IBOM.state.settings.bommode === "netlist") return;
    mouseDownHandler(e);
  });
}

// 统一入口：宽度观察只挂一次，表头拖拽用委托，列宽手柄由 resizableGrid 幂等重建。
function setBomHandlers() {
  observeBomWidth();
  bindHeaderColumnDrag();
  IBOM.table.resizableGrid(document.getElementById("bomhead"));
}

function getBoundingClientRectFromMultiple(elements) {
  var elems = Array.from(elements);

  if (elems.length == 0)
    return null;

  var box = elems.shift()
    .getBoundingClientRect();

  elems.forEach(function(elem) {
    var elembox = elem.getBoundingClientRect();
    box.left = Math.min(elembox.left, box.left);
    box.top = Math.min(elembox.top, box.top);
    box.width += elembox.width;
    box.height = Math.max(elembox.height, box.height);
  });

  return box;
}

function cloneElementWithDimensions(elem) {
  var newElem = elem.cloneNode(true);
  newElem.style.height = window.getComputedStyle(elem).height;
  newElem.style.width = window.getComputedStyle(elem).width;
  return newElem;
}

function getBomTableHeaderIndex(elem) {
  const bh = document.getElementById('bomhead');
  const ths = Array.from(bh.querySelectorAll("th"));
  return ths.indexOf(elem);
}

function getColumnOrderName(elem) {
  var cname = elem.getAttribute("col_name");
  if (cname === "bom-checkbox")
    return "checkboxes";
  else
    return cname;
}

function resizableGrid(tablehead) {
  const cols = Array.from(tablehead.firstElementChild.children);
  // 单一宽度来源：先建立快照，手柄拖拽只改快照中的相邻两项。
  syncBomColgroup();

  for (var i = 1; i < cols.length - 1; i++) {
    // 幂等：手柄已存在时只复用，不再重复 remove/append 与叠加监听。
    var div = cols[i].querySelector('.column-width-handle');
    if (!div) {
      div = document.createElement('div');
      div.className = "column-width-handle";
      cols[i].appendChild(div);
      setListeners(div, i);
    }
  }

  function setListeners(div, idx) {
    var startX, startWidths;

    const mouseMoveHandler = function(e) {
      // Ant Splitter 的做法：拖拽开始时缓存尺寸，每次 move 用原始尺寸+偏移，
      // 不从被改动的 DOM 重新读取，避免误差累积到其它列。
      var diffX = e.pageX - startX;
      var minCur = minColWidth(cols[idx]);
      var minNext = minColWidth(cols[idx + 1]);
      diffX = Math.max(minCur - startWidths[idx],
                       Math.min(startWidths[idx + 1] - minNext, diffX));
      const widths = startWidths.slice();
      widths[idx] += diffX;
      widths[idx + 1] -= diffX;
      writeColWidths(widths);
    };

    const mouseUpHandler = function(e) {
      startX = undefined;
      startWidths = undefined;
      document.removeEventListener('mousemove', mouseMoveHandler);
      document.removeEventListener('mouseup', mouseUpHandler);
      // 位号列被拖窄/拖宽后，3 行截断的 +N 徽标必须按最终宽度重测。
      if (IBOM.bom && IBOM.bom.updateRefsBadges) IBOM.bom.updateRefsBadges();
    };

    div.addEventListener('mousedown', function(e) {
      e.preventDefault();
      e.stopPropagation();
      startX = e.pageX;
      startWidths = measureColWidths();
      document.addEventListener('mousemove', mouseMoveHandler);
      document.addEventListener('mouseup', mouseUpHandler);
    });
  }
}

  return {
    setBomHandlers: setBomHandlers,
    resizableGrid: resizableGrid,
    syncBomColgroup: syncBomColgroup,
    syncBomScrollbarWidth: syncBomScrollbarWidth,
  };
})();
