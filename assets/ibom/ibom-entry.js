document.onkeydown = function (e) {
  // 组件自有键盘语义优先：[role=radiogroup]/[role=listbox]/range/switch/input
  // 上的方向键不能被全局 BOM 高亮或板图旋转抢走（Ant 组件均自行处理）。
  var t = e.target;
  if (t && t.closest && t.closest(
      '[role="radiogroup"], [role="listbox"], input[type="range"], .ant-switch, .ant-input, .ant-select select')) {
    return;
  }
  switch (e.key) {
    case "n":
      if (document.activeElement.type == "text") {
        return;
      }
      if (ibomState.highlight.currentHighlightedRowId !== null) {
        // 列名可自定义，沿用 markWhenChecked 的既有 fallback 口径。
        var col = IBOM.state.settings.markWhenChecked
          || (IBOM.state.settings.checkboxes[0] || "");
        if (col) checkBomCheckbox(ibomState.highlight.currentHighlightedRowId, col);
        highlightNextRow();
        e.preventDefault();
      }
      break;
    case "ArrowUp":
      highlightPreviousRow();
      e.preventDefault();
      break;
    case "ArrowDown":
      highlightNextRow();
      e.preventDefault();
      break;
    case "ArrowLeft":
    case "ArrowRight":
      if (document.activeElement.type != "text") {
        e.preventDefault();
        let boardRotationElement = document.getElementById("boardRotation")
        IBOM.state.settings.boardRotation = parseInt(boardRotationElement.value);  // degrees / 5
        if (e.key == "ArrowLeft") {
          IBOM.state.settings.boardRotation += 3;  // 15 degrees
        }
        else {
          IBOM.state.settings.boardRotation -= 3;
        }
        IBOM.state.settings.boardRotation = constrain(IBOM.state.settings.boardRotation, boardRotationElement.min, boardRotationElement.max);
        boardRotationElement.value = IBOM.state.settings.boardRotation
        IBOM.render.setBoardRotation(IBOM.state.settings.boardRotation);
      }
      break;
    default:
      break;
  }
  if (e.altKey) {
    switch (e.key) {
      case "r":
        focusRefLookupField();
        e.preventDefault();
        break;
      case "z":
        changeBomLayout("bom-only");
        e.preventDefault();
        break;
      case "x":
        changeBomLayout("left-right");
        e.preventDefault();
        break;
      case "c":
        changeBomLayout("top-bottom");
        e.preventDefault();
        break;
      case "v":
        changeCanvasLayout("F");
        e.preventDefault();
        break;
      case "b":
        changeCanvasLayout("FB");
        e.preventDefault();
        break;
      case "n":
        changeCanvasLayout("B");
        e.preventDefault();
        break;
      default:
        break;
    }
    if (e.key >= '1' && e.key <= '9') {
      toggleBomCheckbox(ibomState.highlight.currentHighlightedRowId, parseInt(e.key));
      e.preventDefault();
    }
  }
}

function hideNetlistButton() {
  // 无 netlist 数据时隐藏「网络清单」按钮，并让「展开BOM」成为组末（右圆角）。
  var ungrouped = document.getElementById("bom-ungrouped-btn");
  var netlist = document.getElementById("bom-netlist-btn");
  if (netlist) netlist.style.display = "none";
  if (ungrouped) ungrouped.classList.add("seg-last");
}

function topToggle() {
  var topmost = document.getElementById("topmostdiv");
  var collapsed = topmost.classList.toggle("top-collapsed");
  var toptoggle = document.getElementById("toptoggle");
  if (toptoggle) {
    toptoggle.setAttribute("aria-expanded", String(!collapsed));
    syncTopTogglePosition(collapsed);
  }
  // canvas 宽高是显式像素，不随 flex 增长；顶栏收放后须重算尺寸，否则底部留白。
  if (IBOM.state.allcanvas) IBOM.render.renderNow("all", "size");
}

// 收起按钮绝对定位叠加：展开时贴在顶栏底缘，收起时贴到顶部。
function syncTopTogglePosition(collapsed) {
  var toptoggle = document.getElementById("toptoggle");
  if (!toptoggle) return;
  var topEl = document.getElementById("top");
  var topHeight = collapsed ? 0 : topEl.offsetHeight;
  toptoggle.style.top = topHeight + "px";
}

// 全局单元素 tooltip：统一走 data-ant-tip，页面不留 title，避免原生气泡；
// 挂 topmostdiv 取深色令牌。Switch 保留原生 checkbox，仅补语义。
function initSwitchAria() {
  function sync(input) {
    var sw = input.closest && input.closest(".ant-switch");
    if (!sw) return;
    sw.setAttribute("role", "switch");
    sw.setAttribute("aria-checked", String(!!input.checked));
    if (input.disabled) sw.setAttribute("aria-disabled", "true");
    else sw.removeAttribute("aria-disabled");
  }
  document.querySelectorAll(".ant-switch input[type='checkbox']").forEach(sync);
  document.addEventListener("change", function (e) {
    if (e.target && e.target.matches && e.target.matches(".ant-switch input[type='checkbox']")) {
      sync(e.target);
    }
  });
}

function initAntFeedback() {
  var host = document.getElementById("topmostdiv") || document.body;
  var tip = document.createElement("div");
  tip.id = "ant-tooltip";
  tip.className = "ant-tooltip";
  tip.setAttribute("role", "tooltip");
  var arrow = document.createElement("span");
  arrow.className = "ant-tooltip-arrow";
  tip.appendChild(arrow);
  host.appendChild(tip);

  var showTimer = null;
  var hideTimer = null;
  var current = null; // 当前 tooltip 目标元素
  // Ant 6.7.2：mouseEnterDelay / mouseLeaveDelay 均 0.1s。
  var SHOW_DELAY = 100;
  var HIDE_DELAY = 100;

  function hide() {
    if (showTimer) { clearTimeout(showTimer); showTimer = null; }
    if (hideTimer) { clearTimeout(hideTimer); hideTimer = null; }
    if (tip.classList.contains("show")) tip.classList.remove("show");
    current = null;
  }

  function setTipText(text) {
    tip.textContent = "";
    tip.appendChild(document.createTextNode(text));
    tip.appendChild(arrow); // 箭头始终在末尾
  }

  function show(el) {
    if (!el) return;
    if (hideTimer) { clearTimeout(hideTimer); hideTimer = null; }
    var text = el.getAttribute("data-ant-tip");
    if (!text) return;
    setTipText(text);
    tip.classList.add("show");
    position(el);
    current = el;
  }

  // 状态切换时刷新正在显示的气泡：hover 中点击按钮，文案已变但气泡仍显示
  // 旧文本（show 只在首次读取缓存）。仅当气泡属于该元素时更新，避免串台。
  // 挂到共享 ibomState 供工具栏三个 refresh 调用（tip/current 是本函数私有）。
  ibomState.refreshTooltipFor = function (el, text) {
    if (current !== el || !tip.classList.contains("show")) return;
    setTipText(text);
    position(el);
  };

  // 定位：优先置于目标上方居中，顶部空间不足时翻到下方。
  function position(el) {
    var r = el.getBoundingClientRect();
    var tw = tip.offsetWidth;
    var th = tip.offsetHeight;
    var gap = 8;
    var x = r.left + r.width / 2 - tw / 2;
    var y = r.top - th - gap;
    var placement = "top";
    if (y < 0) {
      y = r.bottom + gap;
      placement = "bottom";
    }
    // 水平夹紧到视口内（避免超出左右边缘）。
    x = Math.max(8, Math.min(x, window.innerWidth - tw - 8));
    tip.style.left = x + "px";
    tip.style.top = y + "px";
    tip.setAttribute("data-placement", placement);
  }

  // 事件委托：所有气泡统一走 data-ant-tip，页面不再保留 title，避免原生气泡。
  // 兜底：动态节点若仍带 title，转成自定义气泡后清掉。
  document.addEventListener("mouseover", function (e) {
    var el = e.target.closest("[data-ant-tip], [title]");
    if (!el) { hide(); return; }
    if (el === current) return;
    var text = el.getAttribute("data-ant-tip");
    if (!text) {
      text = el.getAttribute("title");
      if (text) {
        el.setAttribute("data-ant-tip", text);
        el.removeAttribute("title");
      }
    }
    if (!text) { hide(); return; }
    if (hideTimer) { clearTimeout(hideTimer); hideTimer = null; }
    clearTimeout(showTimer);
    showTimer = setTimeout(function () { show(el); }, SHOW_DELAY);
  });

  // Ant mouseLeaveDelay：同元素子元素间移动不隐藏，否则气泡会闪断。
  document.addEventListener("mouseout", function (e) {
    var el = e.target.closest("[data-ant-tip], [title]");
    if (!el) return;
    if (el.contains && e.relatedTarget && el.contains(e.relatedTarget)) return;
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(hide, HIDE_DELAY);
  });
  document.addEventListener("scroll", hide, true);
  window.addEventListener("resize", hide);

  // Wave 挂到最近层叠上下文而非控件内部，否则被抽屉/弹层背景盖住；
  // fixed 视口坐标定位，同帧多次点击 latest-wins，下一帧读位置。
  var WAVE_SEL = "button, [role='button'], .ant-switch, .settings-select-trigger, " +
    ".ant-checkbox-wrapper, .ui-check-item, .help-link, .bom-checkbox input[type='checkbox']";
  var waveRaf = 0;
  var waveTarget = null;
  var reduceMotion = window.matchMedia
    ? window.matchMedia("(prefers-reduced-motion: reduce)") : null;

  // 最近的非 auto z-index 祖先 = 目标所在的弹层/抽屉层；光环必须挂在同一层
  // 才能盖住其背景。跳过带 transform/filter 的祖先，否则 fixed 坐标会相对它。
  function waveLayer(el) {
    for (var n = el.parentElement; n && n !== document.body; n = n.parentElement) {
      var cs = getComputedStyle(n);
      if (cs.zIndex !== "auto" && cs.transform === "none" && cs.filter === "none") return n;
    }
    return document.body;
  }

  function emitWave(el) {
    if (!el.isConnected || el.disabled || el.getAttribute("aria-disabled") === "true") return;
    // Ant WaveEffect：Checkbox 取消勾选不播波纹，只有勾选才反馈。
    var cbWrapper = el.closest && el.closest(".ant-checkbox-wrapper");
    var cbInput = cbWrapper && cbWrapper.querySelector("input");
    if (cbWrapper && cbInput && !cbInput.checked) return;
    var rect = el.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    var cs = getComputedStyle(el);
    // 与 Ant 的 --ant-wave-color 一样留局部覆盖口；必须从目标读取主题令牌，
    // 深色令牌挂在 .dark.topmostdiv 上，挂到 body 的光环读不到深色主色。
    var color = cs.getPropertyValue("--wave-color").trim() ||
      cs.getPropertyValue("--ui-accent").trim();
    var halo = document.createElement("span");
    // Ant CSSMotion 的 motionName="wave-motion"：className 必须含
    // "wave-motion-appear"，下一帧再加 "-active" 触发 active 规则。
    halo.className = "ant-wave wave-motion-appear";
    var isBomInput = el.matches(".bom-checkbox input[type='checkbox']");
    halo.style.left = rect.left + "px";
    halo.style.top = rect.top + "px";
    halo.style.width = rect.width + "px";
    halo.style.height = rect.height + "px";
    // 光环跟随目标圆角：Tree switcher 按 Ant 源码是 6px 圆角矩形，不是圆形。
    halo.style.borderRadius = isBomInput ? "2px" : cs.borderRadius;
    // Ant Checkbox/Radio 的 wave target 是内部 .ant-wave-target，小控件走
    // wave-quick（0.3s）；表格原生 checkbox 同属小控件。
    var isSmall = el.classList.contains("ant-wave-target") ||
      !!el.querySelector(".ant-wave-target") || isBomInput;
    if (isSmall) halo.classList.add("wave-quick");
    if (color) halo.style.color = color;
    waveLayer(el).appendChild(halo);
    // 触发 transition：先强制样式结算，再在下一帧只加 Ant 的 active 类，
    // box-shadow / opacity 目标值全部由 wave/style.ts 的 CSS 规则给出。
    // 双保险清理：transitionend（opacity 结束时）优先；个别浏览器不派发时
    // 用 setTimeout 兜底，避免光环残留。
    var cleaned = false;
    function clean() {
      if (cleaned) return;
      cleaned = true;
      halo.remove();
    }
    halo.addEventListener("transitionend", function (ev) {
      if (ev.propertyName === "opacity") clean();
    });
    // Ant 原值 opacity 2s（quick 0.3s），transitionend 优先清理；兜底 setTimeout
    // 略晚于各自 opacity 时长，避免淡出未完成就被移除（Ant motionDeadline 5000ms）。
    setTimeout(clean, isSmall ? 500 : 2200);
    void halo.offsetWidth;
    requestAnimationFrame(function () {
      halo.classList.add("wave-motion-appear-active");
    });
  }

  // 捕获阶段监听：导出/统计/设置按钮的 click 被 bindPopoverMenus 里
  // e.stopPropagation() 拦截，冒泡阶段收不到。捕获阶段在 stopPropagation
  // 之前触发；同时天然覆盖运行时新建的菜单项/抽屉按钮。
  document.addEventListener("click", function (e) {
    if (reduceMotion && reduceMotion.matches) return;
    var el = e.target.closest(WAVE_SEL);
    // 色块是轻量触发器，自身不参与波纹；设置行文字现在不转发到 Switch，
    // 只有真正点击开关本体才会切换并产生波纹。
    if (el && el.classList.contains("ant-color-picker-swatch")) return;
    if (!el) return;
    // useWave.ts：优先把波纹落在内部 .ant-wave-target（Checkbox 方框），
    // 而不是整行 wrapper；否则大 label 的 border-radius 会把光环拉成异形。
    var inner = el.querySelector(".ant-wave-target");
    if (inner) el = inner;
    waveTarget = el;  // 同一帧多次点击只保留最后一次
    if (waveRaf) return;
    waveRaf = requestAnimationFrame(function () {
      waveRaf = 0;
      var target = waveTarget;
      waveTarget = null;
      if (target) emitWave(target);
    });
  }, true);  // 捕获阶段
}

// 芯片图标只在 HTML 里内联一份（标题 .board-icon SVG）；favicon 在运行时从它
// 序列化生成，避免同一份 SVG 以 data URI 形式重复内联（原重复约 5.8 KB）。
// 图标是纯静态资源，不依赖 pcbdata，故在 onload 开头（await 解压前）即可设置。
function installFavicon() {
  var svg = document.querySelector(".board-icon");
  var link = document.querySelector('link[rel="icon"]');
  if (!svg || !link) return;
  link.href = "data:image/svg+xml," + encodeURIComponent(new XMLSerializer().serializeToString(svg));
}

window.onload = async function (e) {
  installFavicon();
  try {
    await window.pcbdataReady;
    // BRD 直通链的引脚编号是 gzip 异步解包；等它落地再首绘，
    // 否则首屏编号缺失，直到下一次重绘才出现。
    if (window.padnumbersReady) await window.padnumbersReady;
  } catch (err) {
    IBOM.log.error("failed to load board data", err);
    alert(IBOM.i18n.text("menu.decompressError"));
    return;
  }
  // ponytail: skipped 是脚注索引数组，后续 drawFootprints 在热循环里要反复查
  // "i 是否在 skipped 里"。预构建 Set 把 O(n) 扫描压到 O(1)。
  pcbdata.bom._skippedSet = new Set(pcbdata.bom.skipped);
  // official 链路 footprint 无 value（规格值只在 ibomState.dom.bom.fields），先回填再初始化渲染，
  // 否则 BOM 中心位号/规格值标签会被 drawBomLabel 的前置检查一起屏蔽。
  IBOM.util.backfillFootprintValues();
  IBOM.render.initRender();
  await IBOM.storage.init();
  IBOM.util.initDefaults();
  IBOM.util.initUtils();

  // 拼音组合期不提交（逐键重建会丢输入），compositionend 后提交；普通输入防抖 250ms。
  (function bindBomCheckboxInput() {
    var input = document.getElementById("bomCheckboxes");
    var composing = false;
    var timer = null;
    function commit() {
      if (composing) return;
      clearTimeout(timer);
      timer = setTimeout(function () {
        if (!composing) IBOM.bom.setBomCheckboxes(input.value);
      }, 250);
    }
    input.addEventListener("compositionstart", function () {
      composing = true;
      clearTimeout(timer);
    });
    input.addEventListener("compositionend", function () {
      composing = false;
      commit();
    });
    input.addEventListener("input", commit);
    input.addEventListener("change", commit);
  })();

  populateMetadata();
  ibomState.dom.bom = document.getElementById("bombody");
  ibomState.dom.bomhead = document.getElementById("bomhead");
  bindRowHighlightDelegation();
  ibomState.filter.reflookup = "";
  ibomState.filter.assemblyFilter.clear();
  initAssemblyFilter();
  refreshExactRefButton();
  if (!("nets" in pcbdata)) {
    hideNetlistButton();
  }
  ibomState.ui.initDone = true;
  setBomCheckboxes(document.getElementById("bomCheckboxes").value, true);
  // Triggers render — 唯一一次初始化建表
  changeBomLayout(IBOM.state.settings.bomlayout);

  // 订阅 render 画布点击事件（原 render.js 直接调 netClicked/footprintsClicked，
  // 现改为事件总线解耦 render↔ibom 循环依赖）。
  IBOM.events.on("netClick", netClicked);
  IBOM.events.on("footprintClick", footprintsClicked);
  // 渲染图层左键单击空白：清除高亮选中（与点空网络等价）。
  IBOM.events.on("clearSelection", function () {
    clearHighlightedFootprints();
    IBOM.state.highlightedNet = null;
    IBOM.render.renderNow("all", "highlight");
  });

  // 全屏状态：同步按钮 aria-pressed + 进入/退出图标（expand/shrink 两枚 SVG 切换）。
  document.addEventListener('fullscreenchange', () => {
    var btn = document.getElementById('fullscreenToggleBtn');
    if (!btn) return;
    var fs = !!document.fullscreenElement;
    btn.setAttribute('aria-pressed', String(fs));
    var expand = btn.querySelector('.icon-expand');
    var shrink = btn.querySelector('.icon-shrink');
    if (expand) expand.style.display = fs ? 'none' : '';
    if (shrink) shrink.style.display = fs ? '' : 'none';
  });

  // 导出/统计下拉：Ant Popover 形态，click 触发（点击按钮切换、点外部关闭）。
  // 区别于原 hover 触发：hover 会因鼠标划过而频繁弹收，且无法在移动端/触屏
  // 稳定触发。Ant Popover 默认 trigger 实为 hover；项目有意选 click。
  (function bindPopoverMenus() {
    var menus = document.querySelectorAll(".menu");
    for (var i = 0; i < menus.length; i++) {
      // 用 let 建立逐迭代独立绑定，避免闭包共享同一 var 导致误切到设置菜单。
      let menu = menus[i];
      // 设置抽屉不是 popover（已由 openSettings/closeSettings 管理），跳过。
      if (menu.querySelector(".settings-drawer")) continue;
      let btn = menu.querySelector(".iobtn, .statsbtn, .menubtn");
      let content = menu.querySelector(":scope > .menu-content");
      if (!btn || !content) continue;
      btn.addEventListener("click", function (e) {
        e.stopPropagation();
        closeFloatLayers(content);
        menu.classList.toggle("open");
      });
    }
    // 点击任意处（含另一 popover 按钮）关闭已打开的 popover。
    document.addEventListener("click", function (e) {
      document.querySelectorAll(".menu.open").forEach(function (m) {
        if (!m.contains(e.target)) m.classList.remove("open");
      });
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape") {
        document.querySelectorAll(".menu.open").forEach(function (m) {
          m.classList.remove("open");
        });
      }
    });
  })();

  // ESC 关闭设置抽屉（若打开）。
  document.addEventListener('keydown', (e) => {
    if (e.key === "Escape") closeSettings();
  });

  // 初始定位收起按钮（叠加在顶栏底缘）；窗口 resize 时按当前收起态同步位置。
  syncTopTogglePosition(
    document.getElementById("topmostdiv").classList.contains("top-collapsed"));
  window.addEventListener("resize", function() {
    syncTopTogglePosition(
      document.getElementById("topmostdiv").classList.contains("top-collapsed"));
    // 滚动条宽度随平台/主题变化，表头 padding 需同步以免两表列错位。
    IBOM.table.syncBomScrollbarWidth();
    scheduleRefsBadges();  // 视口宽度变化会改位号列宽
    updateAllSegThumbs(false);  // 换行/列宽变化后 thumb 重新贴合选中项
  });

  // 首屏加载完成：隐藏 Spin 覆盖层（首次渲染已在 changeBomLayout 里完成）。
  var spinOverlay = document.getElementById("spin-overlay");
  if (spinOverlay) {
    spinOverlay.style.opacity = "0";
    setTimeout(function () { spinOverlay.remove(); }, 320);  // Ant motionDurationSlow 0.3s
  }

  // Segmented thumb：首屏无动画落位，之后由 observer 跟踪 .seg-active 切换。
  syncBomModeSeg();
  updateAllSegThumbs(false);
  initSegThumbObserver();
  initSegmentedKeyboard();
  bindVisMenus();

  // Ant Tooltip（全局气泡）+ Wave（点击波纹）统一反馈层，见下方 initAntFeedback。
  initAntFeedback();
  initSwitchAria();

  // 首屏就绪摘要：只在初始化末尾输出一次，便于定位「页面开了但没渲染」。
  IBOM.log.info("ready", {
    groups: pcbdata.bom.F.length + pcbdata.bom.B.length + pcbdata.bom.both.length,
    footprints: (pcbdata.footprints || []).length,
    theme: IBOM.state.settings.themeMode,
    language: IBOM.state.settings.language
  });
}

function resizeOnViewportChange() {
  IBOM.render.renderNow("all", "size");
}
window.onresize = resizeOnViewportChange;
window.matchMedia("print").addListener(resizeOnViewportChange);

  // 对外 API：ibom.html（19 个内联入口）、util.js（getBomListByLayer/
  // prepCheckboxes + ibomState.dom.bomhead/ibomState.ui.initDone 共享）经 IBOM.ibomState.dom.bom.* 访问。
  return {
    // HTML 内联入口
    changeBomLayout: changeBomLayout,
    setViewMode: setViewMode,
    setCanvasDir: setCanvasDir,
    changeBomMode: changeBomMode,
    syncBomModeSeg: syncBomModeSeg,
    changeCanvasLayout: changeCanvasLayout,
    openSettings: openSettings,
    closeSettings: closeSettings,
    toggleSettings: toggleSettings,
    topToggle: topToggle,
    setTheme: setTheme,
    toggleTheme: toggleTheme,
    setFollowSystemTheme: setFollowSystemTheme,
    syncThemeSeg: syncThemeSeg,
    syncThemeToggle: syncThemeToggle,
    toggleFullscreen: toggleFullscreen,
    setBomCheckboxes: setBomCheckboxes,
    setMarkWhenChecked: setMarkWhenChecked,
    // 画布右键菜单数据 API
    describeRefs: describeRefs,
    refsForFootprintIndex: refsForFootprintIndex,
    mountTypeOf: mountTypeOf,
    netStats: netStats,
    padIdentityAt: padIdentityAt,
    setRefsCheckboxState: setRefsCheckboxState,
    getCheckboxState: getCheckboxState,
    setRefsAllCheckboxes: setRefsAllCheckboxes,
    clearRefsAllCheckboxes: clearRefsAllCheckboxes,
    setNetColor: setNetColor,
    getDefaultNetColor: getDefaultNetColor,
    syncDefaultNetColors: syncDefaultNetColors,
    closeFloatLayers: closeFloatLayers,
    populateThemeSeg: populateThemeSeg,
    populateLanguageSeg: populateLanguageSeg,
    refreshTriSeg: refreshTriSeg,
    setHighlightPin1: setHighlightPin1,
    setTextStroke: setTextStroke,
    setHighlightRowOnClick: setHighlightRowOnClick,
    toggleHighlightRowOnClick: toggleHighlightRowOnClick,
    refreshHighlightModeButton: refreshHighlightModeButton,
    setAutoLocateOnRowClick: setAutoLocateOnRowClick,
    toggleAutoLocateOnRowClick: toggleAutoLocateOnRowClick,
    refreshAutoLocateButton: refreshAutoLocateButton,
    updateRefLookup: updateRefLookup,
    scheduleRefLookup: scheduleRefLookup,
    refreshAssemblyFilterLabel: refreshAssemblyFilterLabel,
    setGroupSelectsFiltered: setGroupSelectsFiltered,
    padsVisible: padsVisible,
    referencesVisible: referencesVisible,
    valuesVisible: valuesVisible,
    padNumbersVisible: padNumbersVisible,
    tracksVisible: tracksVisible,
    zonesVisible: zonesVisible,
    dnpOutline: dnpOutline,
    fabricationVisible: fabricationVisible,
    fabricationTextVisible: fabricationTextVisible,
    fabricationEdgeVisible: fabricationEdgeVisible,
    fabricationGraphicsVisible: fabricationGraphicsVisible,
    silkscreenVisible: silkscreenVisible,
    silkTextVisible: silkTextVisible,
    silkGraphicsVisible: silkGraphicsVisible,
    toggleSilkSubLayers: toggleSilkSubLayers,
    toggleSubLayers: toggleSubLayers,
    syncLayerChildrenDisabled: syncLayerChildrenDisabled,
    syncRowSwatchStates: syncRowSwatchStates,
    // util.js 依赖
    getBomListByLayer: getBomListByLayer,
    prepCheckboxes: prepCheckboxes,
    refreshMarkWhenCheckedSeg: refreshMarkWhenCheckedSeg,
    updateCheckboxColumnsSummary: updateCheckboxColumnsSummary,
    openCheckboxColumnsEditor: openCheckboxColumnsEditor,
    closeCheckboxColumnsEditor: closeCheckboxColumnsEditor,
    populateHighlightPin1Seg: populateHighlightPin1Seg,
    refreshHighlightPin1Seg: refreshHighlightPin1Seg,
    updateSegThumb: updateSegThumb,
    updateAllSegThumbs: updateAllSegThumbs,
    populateBomTable: populateBomTable,
    updateRefsBadges: updateRefsBadges,
    setExactRefMode: setExactRefMode,
    toggleExactRefMode: toggleExactRefMode,
    refreshExactRefButton: refreshExactRefButton,
    invalidateVirtualRows: vbInvalidate,
    ensureVirtualRowVisible: vbEnsureVisible,
    refreshMetadataLabels: refreshMetadataLabels,
    // 共享状态/引用（util.js saveBomTable/overwriteSettings 读写）
    get bomhead() { return ibomState.dom.bomhead; },
    get bombody() { return bombody; },
    get initDone() { return ibomState.ui.initDone; },
    set initDone(v) { ibomState.ui.initDone = v; },
  };
})();
