/* Utility functions — B1-7: 迁入 window.IBOM.util (IIFE)。
 * 对外 API（ibom.js / ibom.html 调用）在尾部 return；其余闭包私有。
 * 依赖外部注入：IBOM.state/IBOM.storage/IBOM.render、pcbdata、config、
 * IBOM.bom（bomhead/bombody/getBomListByLayer/prepCheckboxes）、topmostdiv。
 */
window.IBOM.util = (function () {

function fancyDblClickHandler(el, onsingle, ondouble) {
  return function () {
    if (el.getAttribute("data-dblclick") == null) {
      el.setAttribute("data-dblclick", 1);
      setTimeout(function () {
        if (el.getAttribute("data-dblclick") == 1) {
          onsingle();
        }
        el.removeAttribute("data-dblclick");
      }, 200);
    } else {
      el.removeAttribute("data-dblclick");
      ondouble();
    }
  }
}

function smoothScrollToRow(rowid) {
  var row = document.getElementById(rowid);
  if (!row) return;
  // 虚拟窗口下目标行可能 display:none，scrollIntoView 不生效；先展开窗口。
  if (IBOM.bom.ensureVirtualRowVisible) IBOM.bom.ensureVirtualRowVisible(rowid);
  row.scrollIntoView({
    behavior: "smooth",
    block: "center",
    inline: "nearest"
  });
}

function focusInputField(input) {
  input.scrollIntoView(false);
  input.focus();
  input.select();
}

// 剪贴板写入：优先现代 Clipboard API，失败回退隐藏 textarea + execCommand。
// done(ok) 在完成（含异步 API）后回调，供调用方做成功/失败反馈。
function copyText(text, done) {
  function finish(ok) { if (typeof done === "function") done(ok); }
  function fallback() {
    var ta = document.createElement("textarea");
    ta.value = text;
    ta.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0;";
    document.body.appendChild(ta);
    ta.select();
    var ok = false;
    try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
    document.body.removeChild(ta);
    return ok;
  }
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(text).then(
      function () { finish(true); },
      function () { finish(fallback()); }
    );
  } else {
    finish(fallback());
  }
}

// 复制反馈：成功时按钮短暂变成对号图标并显示「已复制」；失败只改文案，
// 不冒充成功。同一按钮连续点击复用一个 timer，避免旧 timer 提前还原。
var COPY_FEEDBACK_MS = 1800;
function flashCopyFeedback(btn, ok) {
  if (!btn) return;
  if (btn._copyFeedbackTimer) {
    clearTimeout(btn._copyFeedbackTimer);
    btn._copyFeedbackTimer = null;
  }
  if (!btn._copyFeedbackOrig) {
    btn._copyFeedbackOrig = {
      html: btn.innerHTML,
      tip: btn.getAttribute("data-ant-tip"),
      aria: btn.getAttribute("aria-label"),
      i18nTitle: btn.getAttribute("data-i18n-title")
    };
  }
  var orig = btn._copyFeedbackOrig;
  var label = IBOM.i18n && IBOM.i18n.text
    ? IBOM.i18n.text(ok ? "menu.copied" : "menu.copyFailed")
    : (ok ? "已复制" : "复制失败，请手动复制");
  btn.classList.toggle("copy-feedback-ok", !!ok);
  btn.classList.toggle("copy-feedback-fail", !ok);
  if (ok) {
    btn.innerHTML = '<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">'
      + '<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"'
      + ' stroke-linejoin="round" d="M3 8.5l3.2 3.2L13 5"/></svg>';
  }
  btn.setAttribute("data-ant-tip", label);
  btn.setAttribute("aria-label", label);
  btn.removeAttribute("data-i18n-title");
  btn._copyFeedbackTimer = setTimeout(function () {
    btn._copyFeedbackTimer = null;
    btn.innerHTML = orig.html;
    btn.classList.remove("copy-feedback-ok", "copy-feedback-fail");
    if (orig.tip !== null) btn.setAttribute("data-ant-tip", orig.tip); else btn.removeAttribute("data-ant-tip");
    if (orig.aria !== null) btn.setAttribute("aria-label", orig.aria); else btn.removeAttribute("aria-label");
    if (orig.i18nTitle !== null) btn.setAttribute("data-i18n-title", orig.i18nTitle);
  }, COPY_FEEDBACK_MS);
}

function saveBomTable(output, btn) {
  var text = '';
  for (var node of IBOM.bom.bomhead.childNodes[0].childNodes) {
    if (node.firstChild) {
      var name = node.firstChild.nodeValue ?? "";
      if (output == 'csv') {
        // 列名可自定义，表头与数据格同样需要阻断公式注入。
        if (/^[=+\-@\t\r]/.test(name)) name = "'" + name;
        text += `"${name.replace(/\"/g, '\"\"')}"`;
      } else {
        text += name;
      }
    }
    if (node != IBOM.bom.bomhead.childNodes[0].lastChild) {
      text += (output == 'csv' ? ',' : '\t');
    }
  }
  text += '\n';
  for (var row of IBOM.bom.bombody.childNodes) {
    for (var cell of row.childNodes) {
      let val = '';
      for (var node of cell.childNodes) {
        if (node.nodeName == "INPUT") {
          if (node.checked) {
            val += '✓';
          }
        } else {
          // Text, highlight marks and links (which may contain marks)
          val += node.textContent;
        }
      }
      if (output == 'csv') {
        // Excel/WPS 把 =+-@ 开头的字符串当公式执行；前置单引号阻断 CSV 注入。
        if (/^[=+\-@\t\r]/.test(val)) val = "'" + val;
        val = val.replace(/\"/g, '\"\"'); // pair of double-quote characters
        if (isNumeric(val) && String(+val) === val) {
          val = +val;                     // use number if it is lossless
        } else {
          val = `"${val}"`;               // enclosed within double-quote
        }
      }
      text += val;
      if (cell != row.lastChild) {
        text += (output == 'csv' ? ',' : '\t');
      }
    }
    text += '\n';
  }

  if (output != 'clipboard') {
    // To file: csv or txt
    var blob = new Blob([text], {
      type: `text/${output}`
    });
    saveFile(`${pcbdata.metadata.title}.${output}`, blob);
  } else {
    // To clipboard
    var textArea = document.createElement("textarea");
    textArea.classList.add('clipboard-temp');
    textArea.value = text;

    document.body.appendChild(textArea);
    textArea.focus();
    textArea.select();

    var ok = false;
    try {
      ok = document.execCommand('copy');
      if (ok) IBOM.log.debug('BOM copied to clipboard');
      else IBOM.log.warn('clipboard copy command was rejected');
    } catch (err) {
      IBOM.log.warn('clipboard copy failed', err);
    }

    document.body.removeChild(textArea);
    flashCopyFeedback(btn, ok);
    return ok;
  }
}

function isNumeric(str) {
  /* https://stackoverflow.com/a/175787 */
  return (typeof str != "string" ? false : !isNaN(str) && !isNaN(parseFloat(str)));
}

// 单位前缀/正则/解析全部由 pure.js 单一实现；util.js 只保留运行时实例。
var units = IBOM.pure.createUnits();

function initUtils() {
  IBOM.pure.prepareUnits(units);
  if (!config.fields.includes("Value")) return;
  var index = config.fields.indexOf("Value");
  pcbdata.bom.parsedValues = {};
  // 原实现是 fields × allList 的 O(F·R) find（主样本 1122×1122）。
  // 索引一次到位，保持 first-wins 口径：同 index 重复出现时取首个 ref。
  var refByIndex = new Map();
  for (var item of IBOM.bom.getBomListByLayer('FB').flat()) {
    var idx = Number(item[1]);
    if (!refByIndex.has(idx)) refByIndex.set(idx, item[0]);
  }
  for (var id in pcbdata.bom.fields) {
    var ref = refByIndex.get(Number(id)) || "";
    pcbdata.bom.parsedValues[id] = parseValue(pcbdata.bom.fields[id][index], ref);
  }
}

function parseValue(val, ref) {
  return IBOM.pure.parseValue(val, ref, units);
}

function valueCompare(a, b, stra, strb) {
  return IBOM.pure.valueCompare(a, b, stra, strb);
}

function validateSaveImgDimension(element) {
  var valid = false;
  var intValue = 0;
  if (/^[1-9]\d*$/.test(element.value)) {
    intValue = parseInt(element.value);
    if (intValue <= 16000) {
      valid = true;
    }
  }
  if (valid) {
    element.classList.remove("invalid");
  } else {
    element.classList.add("invalid");
  }
  return intValue;
}

function saveImage(layer) {
  var width = validateSaveImgDimension(document.getElementById("render-save-width"));
  var height = validateSaveImgDimension(document.getElementById("render-save-height"));
  var bgcolor = null;
  if (!document.getElementById("render-save-transparent").checked) {
    var style = getComputedStyle(topmostdiv);
    bgcolor = style.getPropertyValue("background-color");
  }
  if (!width || !height) return;

  var filename = pcbdata.metadata.title;
  if (pcbdata.metadata.revision) {
    filename += `.${pcbdata.metadata.revision}`;
  }
  filename += `.${layer}.png`;

  // 让出一帧先关闭导出浮层，再在主线程重绘；toBlob 编码本身异步。
  requestAnimationFrame(function () {
    var canvas = document.createElement("canvas");
    var layerdict = {
      transform: {
        x: 0,
        y: 0,
        s: 1,
        panx: 0,
        pany: 0,
        zoom: 1,
      },
      bg: canvas,
      fab: canvas,
      silk: canvas,
      highlight: canvas,
      layer: layer,
    };
    IBOM.render.recalcLayerScale(layerdict, width, height);
    IBOM.render.prepareLayer(layerdict);
    IBOM.render.clearCanvas(canvas, bgcolor);
    IBOM.render.drawBackground(layerdict, false);
    IBOM.render.drawHighlightsOnLayer(layerdict, false);

    canvas.toBlob(function (blob) {
      if (blob) {
        saveFile(filename, blob);
      } else {
        IBOM.log.error("PNG encoding failed");
      }
    }, "image/png");
  });
}

function saveSettings() {
  var data = {
    type: "InteractiveHtmlBom settings",
    version: 1,
    pcbmetadata: pcbdata.metadata,
    settings: IBOM.state.settings,
  }
  var blob = new Blob([JSON.stringify(data, null, 4)], {
    type: "application/json"
  });
  saveFile(`${pcbdata.metadata.title}.settings.json`, blob);
}

function loadSettings() {
  var input = document.createElement("input");
  input.type = "file";
  input.accept = ".settings.json";
  input.onchange = function (e) {
    var file = e.target.files[0];
    var reader = new FileReader();
    reader.onload = readerEvent => {
      var content = readerEvent.target.result;
      var newSettings;
      try {
        newSettings = JSON.parse(content);
      } catch (e) {
        alert("Not an InteractiveHtmlBom settings file.");
        return;
      }
      if (newSettings.type != "InteractiveHtmlBom settings") {
        alert("Not an InteractiveHtmlBom settings file.");
        return;
      }
      var metadataMatches = newSettings.hasOwnProperty("pcbmetadata");
      if (metadataMatches) {
        for (var k in pcbdata.metadata) {
          if (!newSettings.pcbmetadata.hasOwnProperty(k) || newSettings.pcbmetadata[k] != pcbdata.metadata[k]) {
            metadataMatches = false;
          }
        }
      }
      if (!metadataMatches) {
        var currentMetadata = JSON.stringify(pcbdata.metadata, null, 4);
        var fileMetadata = JSON.stringify(newSettings.pcbmetadata, null, 4);
        var msg = IBOM.i18n.text("menu.save.importMetadataMismatch")
          .replace("{page}", currentMetadata)
          .replace("{file}", fileMetadata);
        if (!confirm(msg)) {
          return;
        }
      }
      overwriteSettings(newSettings.settings);
    }
    reader.readAsText(file, 'UTF-8');
  }
  input.click();
}

// 「本板」档：只清当前板卡数据，保留主题/语言/配色等通用偏好。
function resetSettings() {
  if (!confirm(IBOM.i18n.text("menu.save.resetConfirm"))) {
    return;
  }
  IBOM.storage.reset();
  location.reload();
}

// 「通用」档：只清跨板偏好，不动任何板卡数据。
function resetUserSettings() {
  if (!confirm(IBOM.i18n.text("menu.settings.resetUserConfirm"))) {
    return;
  }
  IBOM.storage.resetUser();
  location.reload();
}

// 设置面板里的「全部」档：当前板卡设置 + 所有通用偏好一起复位。
function resetAllSettings() {
  if (!confirm(IBOM.i18n.text("menu.settings.resetAllConfirm"))) {
    return;
  }
  IBOM.storage.resetAll();
  location.reload();
}

function overwriteSettings(newSettings) {
  IBOM.bom.initDone = false;
  // 导入的设置文件可能来自旧版或被手改；类型不对的字段直接忽略，
  // 否则后续 .join/.indexOf 会抛错并中断整个初始化。
  for (var key of ["checkboxes", "columnOrder", "hiddenColumns"]) {
    if (key in newSettings && !Array.isArray(newSettings[key])) delete newSettings[key];
  }
  for (var objKey of ["checkboxStoredRefs", "customColors", "colorEnabled", "netColors"]) {
    var v = newSettings[objKey];
    if (objKey in newSettings && (!v || typeof v !== "object" || Array.isArray(v))) {
      delete newSettings[objKey];
    }
  }
  Object.assign(IBOM.state.settings, newSettings);
  // 取消正在防抖的查找：否则旧查询词会在导入后落到新设置上。
  IBOM.bom.updateRefLookup("");
  IBOM.i18n.setLanguage(IBOM.state.settings.language || "system");
  IBOM.storage.write("bomlayout", IBOM.state.settings.bomlayout);
  if (IBOM.state.settings.canvasDir) {
    IBOM.storage.write("canvasDir", IBOM.state.settings.canvasDir);
  }
  IBOM.storage.write("bommode", IBOM.state.settings.bommode);
  IBOM.bom.syncBomModeSeg();
  IBOM.storage.write("canvaslayout", IBOM.state.settings.canvaslayout);
  IBOM.storage.write("bomCheckboxes", IBOM.state.settings.checkboxes.join(","));
  document.getElementById("bomCheckboxes").value = IBOM.state.settings.checkboxes.join(",");
  for (var checkbox of IBOM.state.settings.checkboxes) {
    IBOM.storage.write("checkbox_" + checkbox, IBOM.state.settings.checkboxStoredRefs[checkbox]);
  }
  IBOM.storage.write("markWhenChecked", IBOM.state.settings.markWhenChecked);
  IBOM.bom.padsVisible(IBOM.state.settings.renderPads);
  document.getElementById("padsCheckbox").checked = IBOM.state.settings.renderPads;
  IBOM.bom.fabricationVisible(IBOM.state.settings.renderFabrication);
  document.getElementById("fabricationCheckbox").checked = IBOM.state.settings.renderFabrication;
  IBOM.bom.silkscreenVisible(IBOM.state.settings.renderSilkscreen);
  document.getElementById("silkscreenCheckbox").checked = IBOM.state.settings.renderSilkscreen;
  IBOM.bom.silkTextVisible(IBOM.state.settings.renderSilkText);
  document.getElementById("silkTextCheckbox").checked = IBOM.state.settings.renderSilkText;
  IBOM.bom.silkGraphicsVisible(IBOM.state.settings.renderSilkGraphics);
  document.getElementById("silkGraphicsCheckbox").checked = IBOM.state.settings.renderSilkGraphics;
  IBOM.bom.referencesVisible(IBOM.state.settings.renderReferences);
  document.getElementById("referencesCheckbox").checked = IBOM.state.settings.renderReferences;
  IBOM.bom.valuesVisible(IBOM.state.settings.renderValues);
  document.getElementById("valuesCheckbox").checked = IBOM.state.settings.renderValues;
  IBOM.bom.padNumbersVisible(IBOM.state.settings.renderPadNumbers);
  document.getElementById("padNumbersCheckbox").checked =
    IBOM.state.settings.renderPadNumbers;
  IBOM.bom.tracksVisible(IBOM.state.settings.renderTracks);
  document.getElementById("tracksCheckbox").checked = IBOM.state.settings.renderTracks;
  IBOM.bom.zonesVisible(IBOM.state.settings.renderZones);
  document.getElementById("zonesCheckbox").checked = IBOM.state.settings.renderZones;
  IBOM.bom.dnpOutline(IBOM.state.settings.renderDnpOutline);
  document.getElementById("dnpOutlineCheckbox").checked = IBOM.state.settings.renderDnpOutline;
  IBOM.render.setRedrawOnDrag(IBOM.state.settings.redrawOnDrag);
  document.getElementById("dragCheckbox").checked = IBOM.state.settings.redrawOnDrag;
  IBOM.bom.setHighlightRowOnClick(IBOM.state.settings.highlightRowOnClick);
  document.getElementById("highlightRowOnClickCheckbox").checked = IBOM.state.settings.highlightRowOnClick;
  IBOM.bom.setTheme(IBOM.state.settings.themeMode);
  IBOM.bom.populateThemeSeg();
  IBOM.bom.populateLanguageSeg();
  IBOM.bom.setHighlightPin1(IBOM.state.settings.highlightpin1);
  IBOM.storage.write("boardRotation", IBOM.state.settings.boardRotation);
  document.getElementById("boardRotation").value = IBOM.state.settings.boardRotation / 5;
  document.getElementById("rotationDegree").textContent = IBOM.state.settings.boardRotation;
  IBOM.render.setOffsetBackRotation(IBOM.state.settings.offsetBackRotation);
  document.getElementById("offsetBackRotationCheckbox").checked = IBOM.state.settings.offsetBackRotation;
  IBOM.bom.initDone = true;
  IBOM.bom.prepCheckboxes();
  IBOM.bom.changeBomLayout(IBOM.state.settings.bomlayout);
}

function saveFile(filename, blob) {
  var link = document.createElement("a");
  var objurl = URL.createObjectURL(blob);
  link.download = filename;
  link.href = objurl;
  link.click();
  setTimeout(function () { URL.revokeObjectURL(objurl); }, 0);
}

// settings 对象已迁入 window.IBOM.state.settings（namespace.js）。

// 回填 official JSON 缺失的 footprint.value；否则 drawBomLabel 连位号一起跳过。
function backfillFootprintValues() {
  var bom = pcbdata.bom;
  if (!bom || !bom.fields) return;
  // 列顺序由 config.fields 决定（上游 ibom.py 按 show_fields 生成 fields 行），
  // 必须与 initUtils 的 parsedValues 一样动态取 index，不能硬编码 0。
  var valueIndex = config.fields.indexOf("Value");
  if (valueIndex < 0) return;
  // bom.fields 的 key 就是 footprint 数组索引（上游 index_to_fields），按索引回填
  // 不依赖位号唯一性；skipped(DNP) 元件上游本就不生成 fields，无值可填，
  // 但位号仍会显示（drawBomLabel 只要求 ref 或 value 至少一个）。
  var footprints = pcbdata.footprints;
  for (var i = 0; i < footprints.length; i++) {
    if ("value" in footprints[i]) continue;
    var row = bom.fields[String(i)];
    if (row && row[valueIndex]) footprints[i].value = row[valueIndex];
  }
}

function initDefaults() {
  // 语言三态：system（跟随浏览器）/ zh-CN / en；storage 优先，config 仅缺省。
  var storedLanguage = IBOM.storage.read("language");
  var languageMode = storedLanguage === null ? config.language : storedLanguage;
  if (!["system", "zh-CN", "en"].includes(languageMode)) languageMode = "system";
  IBOM.i18n.setLanguage(languageMode);
  IBOM.i18n.watchSystemLanguage();
  IBOM.state.settings.bomlayout = IBOM.storage.read("bomlayout");
  if (IBOM.state.settings.bomlayout === null) {
    IBOM.state.settings.bomlayout = config.bom_view;
  }
  if (!['bom-only', 'canvas-only-lr', 'canvas-only-tb', 'left-right', 'top-bottom'].includes(IBOM.state.settings.bomlayout)) {
    IBOM.state.settings.bomlayout = config.bom_view;
  }
  // 方向状态：从 bomlayout 推导（bom-only 无方向，回退默认 left-right）。
  IBOM.state.settings.canvasDir = IBOM.storage.read("canvasDir");
  if (!['left-right', 'top-bottom'].includes(IBOM.state.settings.canvasDir)) {
    IBOM.state.settings.canvasDir =
      (IBOM.state.settings.bomlayout === "top-bottom" || IBOM.state.settings.bomlayout === "canvas-only-tb")
        ? "top-bottom" : "left-right";
  }
  IBOM.state.settings.bommode = IBOM.storage.read("bommode");
  if (IBOM.state.settings.bommode === null) {
    IBOM.state.settings.bommode = config.bom_mode || "ungrouped";
  }
  if (IBOM.state.settings.bommode == "netlist" && IBOM.data.nets().length === 0) {
    IBOM.state.settings.bommode = "ungrouped";
  }
  if (!["grouped", "ungrouped", "netlist"].includes(IBOM.state.settings.bommode)) {
    IBOM.state.settings.bommode = "ungrouped";
  }
  IBOM.state.settings.canvaslayout = IBOM.storage.read("canvaslayout");
  if (IBOM.state.settings.canvaslayout === null) {
    IBOM.state.settings.canvaslayout = config.layer_view;
  }
  var bomCheckboxes = IBOM.storage.read("bomCheckboxes");
  if (bomCheckboxes === null) {
    bomCheckboxes = config.checkboxes;
  }
  IBOM.state.settings.checkboxes = bomCheckboxes.split(",").filter((e) => e);
  document.getElementById("bomCheckboxes").value = bomCheckboxes;

  // 「只勾选搜到的」初始态（storage 或默认关闭）。任意 BOM 模式都可设置；
  // 写入收窄只在合并BOM模式下生效（见 createCheckboxHandlers）。
  var gsf = IBOM.storage.read("groupSelectsFiltered");
  IBOM.state.settings.groupSelectsFiltered = gsf === null
    ? !!config.group_selects_filtered
    : (gsf === "true" || gsf === true);
  var gsfEl = document.getElementById("groupSelectsFiltered");
  if (gsfEl) gsfEl.checked = IBOM.state.settings.groupSelectsFiltered;

  // 精确位号模式是查找入口偏好，与筛选开关分开存储；按钮激活态由 refreshExactRefButton 统一同步。
  var exactRef = IBOM.storage.read("exactRefMode");
  IBOM.state.settings.exactRefMode = exactRef === null
    ? !!config.exact_ref_mode
    : (exactRef === "true" || exactRef === true);

  var highlightpin1 = IBOM.storage.read("highlightpin1") || config.highlight_pin1;
  if (highlightpin1 === "false") highlightpin1 = "none";
  if (highlightpin1 === "true") highlightpin1 = "all";
  IBOM.bom.setHighlightPin1(highlightpin1);
  IBOM.bom.populateHighlightPin1Seg();

  IBOM.state.settings.markWhenChecked = IBOM.storage.read("markWhenChecked");
  if (IBOM.state.settings.markWhenChecked == null) {
    IBOM.state.settings.markWhenChecked = config.mark_when_checked;
  }
  IBOM.bom.updateCheckboxColumnsSummary();

  function initBooleanSetting(storageString, def, elementId, func) {
    var b = IBOM.storage.read(storageString);
    if (b === null) {
      b = def;
    } else {
      b = (b == "true");
    }
    document.getElementById(elementId).checked = b;
    func(b);
  }

  // key 必须与 makeVisibilitySetter()/setHighlight 等写入端完全一致：
  // 读写都走 storage.prefixFor(key)，加 "IBOM.bom." 前缀会读到另一个 key。
  initBooleanSetting("padsVisible", config.show_pads, "padsCheckbox", IBOM.bom.padsVisible);
  initBooleanSetting("fabricationVisible", config.show_fabrication, "fabricationCheckbox", IBOM.bom.fabricationVisible);
  initBooleanSetting("fabricationTextVisible", config.fabrication_text_visible, "fabricationTextCheckbox", IBOM.bom.fabricationTextVisible);
  initBooleanSetting("fabricationEdgeVisible", config.fabrication_edge_visible, "fabricationEdgeCheckbox", IBOM.bom.fabricationEdgeVisible);
  initBooleanSetting("fabricationGraphicsVisible", config.fabrication_graphics_visible, "fabricationGraphicsCheckbox", IBOM.bom.fabricationGraphicsVisible);
  initBooleanSetting("silkscreenVisible", config.show_silkscreen, "silkscreenCheckbox", IBOM.bom.silkscreenVisible);
  initBooleanSetting("silkTextVisible", config.silk_text_visible, "silkTextCheckbox", IBOM.bom.silkTextVisible);
  initBooleanSetting("silkGraphicsVisible", config.silk_graphics_visible, "silkGraphicsCheckbox", IBOM.bom.silkGraphicsVisible);
  initBooleanSetting("referencesVisible", config.references_visible, "referencesCheckbox", IBOM.bom.referencesVisible);
  initBooleanSetting("valuesVisible", config.values_visible, "valuesCheckbox", IBOM.bom.valuesVisible);
  initBooleanSetting("padNumbersVisible", config.pad_numbers_visible, "padNumbersCheckbox", IBOM.bom.padNumbersVisible);
  initBooleanSetting("textStroke", config.text_stroke, "textStrokeCheckbox", IBOM.bom.setTextStroke);
  if ("tracks" in pcbdata) {
    initBooleanSetting("tracksVisible", config.tracks_visible, "tracksCheckbox", IBOM.bom.tracksVisible);
    initBooleanSetting("zonesVisible", config.zones_visible, "zonesCheckbox", IBOM.bom.zonesVisible);
  } else {
    document.getElementById("tracksAndZonesCheckboxes").style.display = "none";
    IBOM.bom.tracksVisible(false);
    IBOM.bom.zonesVisible(false);
  }
  initBooleanSetting("dnpOutline", config.dnp_outline, "dnpOutlineCheckbox", IBOM.bom.dnpOutline);
  initBooleanSetting("redrawOnDrag", config.redraw_on_drag, "dragCheckbox", IBOM.render.setRedrawOnDrag);
  initBooleanSetting("highlightRowOnClick", config.highlight_row_on_click, "highlightRowOnClickCheckbox", IBOM.bom.setHighlightRowOnClick);
  initBooleanSetting("autoLocateOnRowClick", config.auto_locate_on_row_click, "autoLocateOnRowClickCheckbox", IBOM.bom.setAutoLocateOnRowClick);
  // 主题三态：system（跟随系统，默认）/ light / dark；只认 theme 键。
  var theme = IBOM.storage.read("theme");
  if (!["system", "light", "dark"].includes(theme)) theme = config.theme || "system";
  if (!["system", "light", "dark"].includes(theme)) theme = "system";
  IBOM.bom.setTheme(theme);
  // 正常加载路径也要构建三态 Segmented；只放在 overwriteSettings 会导致
  // 设置抽屉里只有空容器，顶栏快捷切换虽可用但抽屉三态按钮缺失。
  IBOM.bom.populateThemeSeg();
  IBOM.bom.populateLanguageSeg();

  var fields = ["checkboxes", "Assembly", "References"].concat(config.fields).concat(["Quantity"]);
  var hcols = IBOM.storage.readJson("hiddenColumns", []);
  if (!Array.isArray(hcols)) hcols = [];
  IBOM.state.settings.hiddenColumns = hcols.filter(e => fields.includes(e));
  document.getElementById("reflookup").disabled = IBOM.state.settings.hiddenColumns.includes("References");

  var bomRatio = IBOM.storage.read("bomSplitRatio");
  IBOM.state.settings.bomSplitRatio = bomRatio === null
    ? config.bom_split_ratio : parseFloat(bomRatio);
  var canvasRatio = IBOM.storage.read("canvasSplitRatio");
  IBOM.state.settings.canvasSplitRatio = canvasRatio === null
    ? config.canvas_split_ratio : parseFloat(canvasRatio);

  var cord = IBOM.storage.readJson("columnOrder", null);
  if (cord === null || !Array.isArray(cord)) {
    cord = fields;
  } else {
    cord = cord.filter(e => fields.includes(e));
    if (cord.length != fields.length)
      cord = fields;
  }
  IBOM.state.settings.columnOrder = cord;

  IBOM.state.settings.boardRotation = IBOM.storage.read("boardRotation");
  if (IBOM.state.settings.boardRotation === null) {
    IBOM.state.settings.boardRotation = config.board_rotation * 5;
  } else {
    IBOM.state.settings.boardRotation = parseInt(IBOM.state.settings.boardRotation);
  }
  document.getElementById("boardRotation").value = IBOM.state.settings.boardRotation / 5;
  document.getElementById("rotationDegree").textContent = IBOM.state.settings.boardRotation;
  // 每项文字标签独立字号比例。
  ["Ref", "Value", "Pad"].forEach(function (which) {
    var key = "labelRatio" + which;
    var stored = IBOM.storage.read(key);
    var ratioDefault = which === "Ref" ? config.label_ratio_ref
      : (which === "Value" ? config.label_ratio_value : config.label_ratio_pad);
    IBOM.render.setLabelRatio(which, stored == null ? ratioDefault : parseFloat(stored));
    var input = document.getElementById("labelRatio" + which);
    if (input) input.value = IBOM.state.settings[key];
  });

  // 自定义画布颜色：先回读 state，再 inline 覆盖 token，最后挂载侧栏色块。
  // 旧格式是扁平 {--var: color}，迁移为深浅两桶共享同一值。
  var storedColors = IBOM.storage.readJson("customColors", null);
  if (storedColors && typeof storedColors === "object" && !Array.isArray(storedColors)) {
    if (storedColors.light && storedColors.dark) {
      IBOM.state.settings.customColors = storedColors;
    } else {
      IBOM.state.settings.customColors = {
        light: Object.assign({}, storedColors),
        dark: Object.assign({}, storedColors)
      };
    }
  }
  var storedEnabled = IBOM.storage.readJson("colorEnabled", null);
  if (storedEnabled && typeof storedEnabled === "object" && !Array.isArray(storedEnabled)) {
    IBOM.state.settings.colorEnabled = storedEnabled;
  }
  IBOM.render.applyCustomColors();
  IBOM.render.registerColorSwatchSync(IBOM.ui.syncColorSwatches);
  IBOM.ui.initColorSwatches();
  IBOM.ui.initSettingsLabelGuard();
  IBOM.ui.initWheelAdjust();
  // 色块是上面才挂载的，挂载后再刷一遍父层禁用态。
  IBOM.bom.syncLayerChildrenDisabled(
    "fabricationSubLayers", !!IBOM.state.settings.renderFabrication);
  IBOM.bom.syncLayerChildrenDisabled(
    "silkSubLayers", !!IBOM.state.settings.renderSilkscreen);
  // 行级开关的初始态（如装配位号/规格/引脚默认关闭）也要禁用对应色块。
  IBOM.bom.syncRowSwatchStates();

  // Ant Slider 填充段进度：所有 slider 初始化后统一刷一次。
  ["boardRotation", "labelRatioRef", "labelRatioValue", "labelRatioPad"].forEach(function (id) {
    var input = document.getElementById(id);
    if (input) IBOM.render.syncSliderProgress(input);
  });
  initBooleanSetting("offsetBackRotation", config.offset_back_rotation, "offsetBackRotationCheckbox", IBOM.render.setOffsetBackRotation);

  var storedNetColors = IBOM.storage.readJson("netColors", {});
  IBOM.state.settings.netColors = (storedNetColors && typeof storedNetColors === "object"
    && !Array.isArray(storedNetColors)) ? storedNetColors : {};
}

  // 对外 API：ibom.js / ibom.html 经 IBOM.util.* 调用。
  return {
    fancyDblClickHandler: fancyDblClickHandler,
    smoothScrollToRow: smoothScrollToRow,
    focusInputField: focusInputField,
    copyText: copyText,
    flashCopyFeedback: flashCopyFeedback,
    initUtils: initUtils,
    valueCompare: valueCompare,
    backfillFootprintValues: backfillFootprintValues,
    initDefaults: initDefaults,
    saveBomTable: saveBomTable,
    saveImage: saveImage,
    saveSettings: saveSettings,
    loadSettings: loadSettings,
    resetSettings: resetSettings,
    resetUserSettings: resetUserSettings,
    resetAllSettings: resetAllSettings,
    validateSaveImgDimension: validateSaveImgDimension,
  };
})();

/* 公共状态型 checkbox：右键勾选列 / 列显隐 / 装配筛选共用。
 * getView()→{state,label,hint?,selected?,disabled?}；onToggle(e,inst) 由宿主实现；
 * inst.apply() 原地刷新以保住浮层焦点与位置，点击语义由宿主 opts 决定。 */
window.IBOM.ui = (function () {
  function createItem(getView, onToggle, opts) {
    opts = opts || {};
    var el = document.createElement(opts.tag || "div");
    el.className = "ui-check-item" + (opts.className ? " " + opts.className : "");
    el.setAttribute("role", opts.role || "menuitemcheckbox");
    el.tabIndex = opts.tabIndex == null ? -1 : opts.tabIndex;
    if (opts.id) el.id = opts.id;

    var wrapper = document.createElement("label");
    wrapper.className = "ant-checkbox-wrapper ui-checkbox-wrapper" +
      (opts.wrapperClass ? " " + opts.wrapperClass : "");
    var input = document.createElement("input");
    input.type = "checkbox";
    input.className = "ant-checkbox-input ui-check-input" +
      (opts.inputClass ? " " + opts.inputClass : "");
    input.tabIndex = opts.inputTabIndex == null ? -1 : opts.inputTabIndex;
    if (opts.value != null) input.value = opts.value;
    if (opts.inputId) input.id = opts.inputId;
    var mark = document.createElement("span");
    mark.className = "ant-checkbox" + (opts.wave === false ? "" : " ant-wave-target");
    wrapper.appendChild(input);
    wrapper.appendChild(mark);

    var text = document.createElement("span");
    text.className = "ui-check-label" + (opts.labelClass ? " " + opts.labelClass : "");
    el.appendChild(wrapper);
    el.appendChild(text);

    var inst = { el: el, input: input, text: text, apply: apply };
    function apply() {
      var view = getView() || {};
      var checked = view.state === "checked";
      var mixed = view.state === "indeterminate";
      el.setAttribute("aria-checked", mixed ? "mixed" : String(checked));
      if ("selected" in view) el.setAttribute("aria-selected", String(!!view.selected));
      if ("disabled" in view) {
        el.classList.toggle("ui-check-disabled", !!view.disabled);
        input.disabled = !!view.disabled;
      }
      input.checked = checked;
      input.indeterminate = mixed;
      text.textContent = view.label + (view.hint ? " \u00b7 " + view.hint : "");
    }
    apply();
    el.addEventListener("click", function (e) {
      if (el.classList.contains("ui-check-disabled")) { e.preventDefault(); return; }
      onToggle(e, inst);
    });
    return inst;
  }

  // 公共分隔线：全选/全显首项与具体列之间使用，不依赖宿主前缀。
  function divider(cls) {
    var d = document.createElement("div");
    d.className = "ui-divider" + (cls ? " " + cls : "");
    d.setAttribute("role", "separator");
    return d;
  }

  /* 精简颜色选择器：状态 {h:0..359,s,b,a:0..1}；onChange 由 rAF 合并，
   * onCommit 在 pointerup/change/blur 触发，避免拖动时高频写存储与重绘。 */
  var activeColorPicker = null;
  var scratchCtx = null;
  var pickerSeq = 0;
  // 预设色：Tailwind v3 官方调色板（联网核对 v3.tailwindcss.com/docs/customizing-colors）
  // 的冷/暖/自然三组 + 本地 Ant 6.7.2 默认主色阶；只取代表色，避免色板过长。
  var PRESET_GROUPS = [
    { label: "menu.colorPresetCool", colors: [
      "#7dd3fc", "#0ea5e9", "#6366f1", "#8b5cf6",
      "#cbd5e1", "#64748b", "#0f172a", "#38bdf8"] },
    { label: "menu.colorPresetWarm", colors: [
      "#fbbf24", "#f59e0b", "#f97316", "#ef4444",
      "#fda4af", "#f43f5e", "#fdba74", "#7c2d12"] },
    { label: "menu.colorPresetNature", colors: [
      "#6ee7b7", "#10b981", "#14b8a6", "#84cc16",
      "#34d399", "#059669", "#0f766e", "#064e3b"] },
    { label: "menu.colorPresetAnt", colors: [
      "#e6f4ff", "#91caff", "#4096ff", "#1677ff",
      "#0958d9", "#003eb3", "#1d39c4", "#001c7c"] }
  ];

  // 颜色数值变换在 pure.js；这里只保留 canvas 对 CSS 变量/具名色的兜底。
  function colorClamp(v, lo, hi) { return IBOM.pure.colorClamp(v, lo, hi); }
  function rgbToHsv(r, g, b) { return IBOM.pure.rgbToHsv(r, g, b); }
  function hsvToRgb(h, s, b) { return IBOM.pure.hsvToRgb(h, s, b); }
  function hexByte(n) { return IBOM.pure.hexByte(n); }

  function parseColor(value) {
    var parsed = IBOM.pure.parseColorLiteral(value);
    if (parsed) return parsed;
    var s = String(value == null ? "" : value).trim();
    if (!s) return null;
    if (!scratchCtx) scratchCtx = document.createElement("canvas").getContext("2d");
    if (!scratchCtx) return null;
    scratchCtx.fillStyle = "#000";
    scratchCtx.fillStyle = s;
    var normalized = String(scratchCtx.fillStyle);
    if (normalized === s) return null;
    return parseColor(normalized);
  }

  function colorToCss(st) { return IBOM.pure.colorToCss(st); }
  function formatColorLabel(value) { return IBOM.pure.formatColorLabel(value); }

  // 与右键二级菜单同一套翻转/夹取策略（fixed 浮层，右侧不足翻到左侧）。
  function placeFloating(panel, anchor) {
    var r = anchor.getBoundingClientRect();
    var w = panel.offsetWidth || 234, h = panel.offsetHeight || 280;
    var vw = window.innerWidth, vh = window.innerHeight;
    var left = r.right + 4;
    if (left + w + 4 > vw) left = r.left - w - 4;
    panel.style.left = Math.max(4, Math.min(left, vw - w - 4)) + "px";
    panel.style.top = Math.max(4, Math.min(r.top - 4, vh - h - 4)) + "px";
  }

  function createColorPicker(opts) {
    opts = opts || {};
    var st = { h: 0, s: 1, b: 1, a: 1 };
    var parsed = parseColor(opts.value);
    if (parsed) { st = parsed.hsv; st.a = parsed.a; }
    var format = "rgb", trigger = null, raf = 0, inst;
    // 打开时锁定基准色：拖动只改草稿，取消/Esc/点外部回滚，确定才提交。
    var base = null;
    var presetButtons = [];

    var panel = document.createElement("div");
    panel.className = "ant-color-picker-inner ant-color-picker-float";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", IBOM.i18n.text("menu.colorTitle"));
    panel.innerHTML =
      '<div class="ant-color-picker-inner-content">' +
        '<div class="ant-color-picker-panel">' +
          '<div class="ant-color-picker-select">' +
            '<div class="ant-color-picker-palette" tabindex="0" role="slider" ' +
              'aria-label="' + IBOM.i18n.text("menu.colorSV") + '" ' +
              'aria-valuemin="0" aria-valuemax="100">' +
              '<span class="ant-color-picker-handler"></span>' +
              '<div class="ant-color-picker-saturation"></div>' +
            '</div>' +
          '</div>' +
          '<div class="ant-color-picker-slider-container">' +
            '<div class="ant-color-picker-slider-group">' +
              '<div class="ant-color-picker-slider ant-color-picker-hue-slider" data-kind="hue" ' +
                'role="slider" tabindex="0" aria-label="' + IBOM.i18n.text("menu.colorHue") + '" ' +
                'data-wheel-kind="hue" data-wheel-step="1" ' +
                'aria-valuemin="0" aria-valuemax="359" aria-orientation="horizontal">' +
                '<div class="ant-color-picker-slider-rail"></div>' +
                '<div class="ant-color-picker-slider-handle"></div></div>' +
              '<div class="ant-color-picker-slider ant-color-picker-alpha-slider" data-kind="alpha" ' +
                'role="slider" tabindex="0" aria-label="' + IBOM.i18n.text("menu.colorAlpha") + '" ' +
                'data-wheel-kind="alpha" data-wheel-step="1" ' +
                'aria-valuemin="0" aria-valuemax="100" aria-orientation="horizontal">' +
                '<div class="ant-color-picker-slider-rail"></div>' +
                '<div class="ant-color-picker-slider-handle"></div></div>' +
            '</div>' +
            '<div class="ant-color-picker-color-block">' +
              '<div class="ant-color-picker-color-block-inner"></div></div>' +
          '</div>' +
        '</div>' +
        '<div class="ant-color-picker-input-container">' +
          '<div class="ant-color-picker-format-wrapper">' +
            '<button type="button" class="ant-color-picker-format-select" role="combobox" ' +
              'aria-haspopup="listbox" aria-expanded="false" ' +
              'aria-label="' + IBOM.i18n.text("menu.colorFormat") + '">' +
              '<span class="ant-color-picker-format-text">RGB</span>' +
              '<svg class="ant-select-arrow" viewBox="0 0 16 16" width="10" height="10" ' +
                'aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.5" ' +
                'stroke-linecap="round" stroke-linejoin="round" d="M4 6l4 4 4-4"/></svg>' +
            '</button>' +
            '<div class="ant-color-picker-format-dropdown" role="listbox" ' +
              'aria-label="' + IBOM.i18n.text("menu.colorFormat") + '">' +
              '<div class="ant-color-picker-format-option ant-select-item-option" role="option" ' +
                'tabindex="-1" data-format="hex" aria-selected="false">HEX</div>' +
              '<div class="ant-color-picker-format-option ant-select-item-option" role="option" ' +
                'tabindex="-1" data-format="hsb" aria-selected="false">HSB</div>' +
              '<div class="ant-color-picker-format-option ant-select-item-option" role="option" ' +
                'tabindex="-1" data-format="rgb" aria-selected="true">RGB</div>' +
            '</div>' +
          '</div>' +
          '<div class="ant-color-picker-input"></div>' +
          '<div class="ant-color-picker-steppers ant-color-picker-alpha-input">' +
            '<input class="ant-color-picker-alpha-value" type="text" inputmode="numeric" ' +
              'role="spinbutton" aria-valuemin="0" aria-valuemax="100" ' +
              'aria-label="' + IBOM.i18n.text("menu.colorAlpha") + '">' +
          '</div>' +
        '</div>' +
        // Ant ColorPickerPanel：Picker + Divider + Presets。本项目保留单个
        // 「预设配色」折叠项（用户口径），内部 4 组按 ColorPresets.tsx 静态分组。
        '<div class="ant-color-picker-presets">' +
          '<button type="button" class="ant-color-picker-presets-toggle" ' +
            'aria-expanded="false" aria-controls="color-picker-presets-' + (++pickerSeq) + '">' +
            '<svg class="ant-select-arrow" viewBox="0 0 16 16" width="10" height="10" ' +
              'aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.5" ' +
              'stroke-linecap="round" stroke-linejoin="round" d="M6 4l4 4-4 4"/></svg>' +
            '<span class="ant-color-picker-presets-label">' +
              IBOM.i18n.text("menu.colorPresets") + '</span>' +
          '</button>' +
          '<div class="ant-color-picker-presets-panel" ' +
            'id="color-picker-presets-' + pickerSeq + '"></div>' +
        '</div>' +
        '<div class="ant-color-picker-footer">' +
          '<button type="button" class="ant-btn ant-color-picker-cancel">' +
            IBOM.i18n.text("menu.colorCancel") + '</button>' +
          '<button type="button" class="ant-btn ant-btn-primary ant-color-picker-confirm">' +
            IBOM.i18n.text("menu.colorConfirm") + '</button>' +
        '</div>' +
      '</div>';

    var palette = panel.querySelector(".ant-color-picker-palette");
    var handler = panel.querySelector(".ant-color-picker-handler");
    var hue = panel.querySelector(".ant-color-picker-hue-slider");
    var alpha = panel.querySelector(".ant-color-picker-alpha-slider");
    var formatWrapper = panel.querySelector(".ant-color-picker-format-wrapper");
    var formatBtn = panel.querySelector(".ant-color-picker-format-select");
    var formatText = panel.querySelector(".ant-color-picker-format-text");
    var formatDropdown = panel.querySelector(".ant-color-picker-format-dropdown");
    var formatOptions = Array.prototype.slice.call(
      panel.querySelectorAll(".ant-color-picker-format-option"));
    var inputBox = panel.querySelector(".ant-color-picker-input");
    var alphaInput = panel.querySelector(".ant-color-picker-alpha-value");
    var preview = panel.querySelector(".ant-color-picker-color-block-inner");
    var presetsToggle = panel.querySelector(".ant-color-picker-presets-toggle");
    var presetsPanel = panel.querySelector(".ant-color-picker-presets-panel");

    // 草稿变更只发 onPreview（rAF 合并），绝不写业务状态；onCommit 只在确定按钮提交。
    function emit() {
      var css = colorToCss(st);
      panel.dataset.color = css;
      if (!raf) {
        raf = requestAnimationFrame(function () {
          raf = 0;
          if (opts.onPreview) opts.onPreview(css, inst);
          else if (opts.onChange) opts.onChange(css, inst);
        });
      }
    }

    function inputValue(field) {
      // Ant ColorHexInput：展示 6 位（alpha 由独立输入框负责），prefix "#" 在样式层。
      if (format === "hex") return colorToCss(st).slice(1, 7).toUpperCase();
      if (format === "rgb") return String(hsvToRgb(st.h, st.s, st.b)[field]);
      // ColorHsbInput.tsx：H 用 getRoundNumber 不带单位；S/B 用 formatter `N%`。
      if (field === "h") return String(Math.round(st.h));
      return Math.round((field === "s" ? st.s : st.b) * 100) + "%";
    }

    function apply(force) {
      var css = colorToCss(st), rgb = hsvToRgb(st.h, st.s, st.b);
      panel.dataset.color = css;
      panel.style.setProperty("--cp-rgb", rgb.r + "," + rgb.g + "," + rgb.b);
      palette.style.backgroundColor = colorToCss({ h: st.h, s: 1, b: 1, a: 1 });
      handler.style.left = (st.s * 100) + "%";
      handler.style.top = ((1 - st.b) * 100) + "%";
      hue.setAttribute("aria-valuenow", String(Math.round(st.h)));
      hue.querySelector(".ant-color-picker-slider-handle").style.left = (st.h / 359 * 100) + "%";
      alpha.setAttribute("aria-valuenow", String(Math.round(st.a * 100)));
      alpha.querySelector(".ant-color-picker-slider-handle").style.left = (st.a * 100) + "%";
      preview.style.background = css;
      // Ant ColorAlphaInput 用 InputNumber formatter `${step}%`：数值与单位同一个
      // 输入框内容，不再用绝对定位的 % span（避免出现 "100 %" 空隙）。
      alphaInput.value = Math.round(st.a * 100) + "%";
      alphaInput.setAttribute("aria-valuenow", String(Math.round(st.a * 100)));
      // 正在输入时不回写，避免覆盖用户键入过程。
      for (var input of inputBox.querySelectorAll("input")) {
        if (force || document.activeElement !== input) input.value = inputValue(input.dataset.field);
      }
      // Ant InputNumber 到边界时禁用对应箭头。
      for (var act of panel.querySelectorAll(".ant-input-number-action")) {
        var owner = act.closest(".ant-color-picker-steppers");
        if (!owner) continue;
        var field = act.dataset.field;
        var num = parseFloat(String(owner.querySelector("input").value)
          .replace(/[^\d.-]/g, ""));
        var mx = field === "alpha" ? 100
          : (field === "h" ? 359 : (format === "rgb" ? 255 : 100));
        act.disabled = act.dataset.dir === "up" ? num >= mx : num <= 0;
      }
      syncPresetChecks();
    }

    // Ant ColorSteppers.tsx 用的是 <InputNumber size="small">；上下箭头来自
    // input-number/style/index.ts:206-253 的 -actions：默认半透明、hover/
    // focus-within 展开。这里用原生 button + SVG 复刻，点击语义与 InputNumber 一致。
    function fieldMax(field) {
      return field === "h" ? 359 : (format === "rgb" ? 255 : 100);
    }
    function commitField(field, raw) {
      var v = parseFloat(String(raw).replace(/[^\d.-]/g, ""));
      if (!isFinite(v)) { apply(true); return; }
      v = colorClamp(Math.round(v), 0, fieldMax(field));
      if (format === "rgb") {
        var rgb = hsvToRgb(st.h, st.s, st.b), hsv;
        rgb[field] = v;
        hsv = rgbToHsv(rgb.r, rgb.g, rgb.b);
        st.h = hsv.h; st.s = hsv.s; st.b = hsv.b;
      } else if (field === "h") st.h = v % 360;
      else st[field] = v / 100;
      apply(); emit();
    }
    function stepActions(input, field, commit) {
      var actions = document.createElement("span");
      actions.className = "ant-input-number-actions";
      for (var k = 0; k < 2; k++) {
        var up = k === 0;
        var btn = document.createElement("button");
        btn.type = "button";
        btn.className = "ant-input-number-action ant-input-number-action-" + (up ? "up" : "down");
        btn.dataset.dir = up ? "up" : "down";
        btn.dataset.field = field;
        btn.setAttribute("aria-label", (up ? "+" : "-") + IBOM.i18n.text("menu.colorValue"));
        btn.innerHTML = '<svg viewBox="0 0 8 8" width="8" height="8" aria-hidden="true">' +
          '<path d="' + (up ? "M1 5.5L4 2.5L7 5.5" : "M1 2.5L4 5.5L7 2.5") +
          '" fill="none" stroke="currentColor" stroke-width="1.2" ' +
          'stroke-linecap="round" stroke-linejoin="round"/></svg>';
        btn.addEventListener("click", function (e) {
          e.stopPropagation();
          var cur = parseFloat(String(input.value).replace(/[^\d.-]/g, ""));
          if (!isFinite(cur)) cur = 0;
          commit(cur + (this.dataset.dir === "up" ? 1 : -1));
        });
        actions.appendChild(btn);
      }
      return actions;
    }

    function buildInputs() {
      inputBox.innerHTML = "";
      if (format === "hex") {
        // Ant ColorHexInput：Input(prefix="#", size=small) —— # 在输入框内部，
        // 只展示 6 位；输入 8 位仍可设 alpha，change 后回落 6 位（alpha 由独立框显示）。
        var affix = document.createElement("span");
        affix.className = "ant-color-picker-hex-affix";
        var prefix = document.createElement("span");
        prefix.className = "ant-color-picker-hex-prefix";
        prefix.textContent = "#";
        var hexInput = document.createElement("input");
        hexInput.type = "text";
        hexInput.className = "ant-color-picker-hex-input";
        hexInput.dataset.field = "hex";
        hexInput.maxLength = 8;
        hexInput.spellcheck = false;
        hexInput.setAttribute("role", "textbox");
        hexInput.setAttribute("aria-label", IBOM.i18n.text("menu.colorHex"));
        hexInput.value = inputValue("hex");
        hexInput.addEventListener("input", function (e) {
          var v = String(e.target.value || "").replace(/[^0-9a-f]/gi, "").slice(0, 8).toUpperCase();
          e.target.value = v;
          if (v.length !== 6 && v.length !== 8) return;
          var c = parseColor("#" + v);
          if (!c) return;
          st = c.hsv; st.a = c.a;
          apply(); emit();
        });
        hexInput.addEventListener("change", function () { apply(true); });
        affix.appendChild(prefix);
        affix.appendChild(hexInput);
        inputBox.appendChild(affix);
        return;
      }
      var fields = format === "rgb"
        ? [["r", "menu.colorRed", 255], ["g", "menu.colorGreen", 255], ["b", "menu.colorBlue", 255]]
        : [["h", "menu.colorHue", 359], ["s", "menu.colorSaturation", 100],
           ["b", "menu.colorBrightness", 100]];
      for (var i = 0; i < fields.length; i++) {
        // 必须 let：stepActions 的回调会捕获 field，var 会让三个箭头都改到最后一格。
        let field = fields[i];
        var wrap = document.createElement("span");
        wrap.className = "ant-color-picker-steppers " +
          (format === "rgb" ? "ant-color-picker-rgb-input" : "ant-color-picker-hsb-input");
        var input = document.createElement("input");
        input.type = "text";
        input.inputMode = "numeric";
        input.className = "ant-color-picker-input-number";
        input.dataset.field = field[0];
        input.setAttribute("role", "spinbutton");
        input.setAttribute("aria-valuemin", "0");
        input.setAttribute("aria-valuemax", String(field[2]));
        input.setAttribute("aria-label", IBOM.i18n.text(field[1]));
        input.value = inputValue(field[0]);
        input.addEventListener("change", function (e) {
          commitField(e.target.dataset.field, e.target.value);
          // InputNumber formatter：提交后立刻把单位写回，焦点仍在框内也要格式化。
          e.target.value = inputValue(e.target.dataset.field);
        });
        input.addEventListener("blur", function () { apply(true); });
        wrap.appendChild(input);
        wrap.appendChild(stepActions(input, field[0], function (v) {
          commitField(field[0], v);
        }));
        inputBox.appendChild(wrap);
      }
    }

    // Ant ColorPresets.tsx + style/presets.ts：4 组折叠分组，chevron + 标题
    // 左对齐；色块 24px / gap 6，选中勾用 ::after。外层开关与分组头同款观感，
    // 外层面板默认收起（保持初始面板紧凑），内部 4 组默认展开（用户口径），
    // 分组仍可独立收起/展开。
    function buildPresets() {
      var html = "";
      for (var g = 0; g < PRESET_GROUPS.length; g++) {
        var group = PRESET_GROUPS[g];
        var bodyId = "color-picker-preset-" + pickerSeq + "-" + g;
        html += '<div class="ant-color-picker-presets-group open">' +
          '<button type="button" class="ant-color-picker-presets-group-header" ' +
            'aria-expanded="true" aria-controls="' + bodyId + '">' +
            '<svg class="ant-select-arrow" viewBox="0 0 16 16" width="10" height="10" ' +
              'aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="1.5" ' +
              'stroke-linecap="round" stroke-linejoin="round" d="M6 4l4 4-4 4"/></svg>' +
            '<span class="ant-color-picker-presets-group-label">' +
              IBOM.i18n.text(group.label) + '</span>' +
          '</button>' +
          '<div class="ant-color-picker-presets-group-body" id="' + bodyId + '">' +
            '<div class="ant-color-picker-presets-items">';
        for (var c = 0; c < group.colors.length; c++) {
          var hex = group.colors[c], parsed = parseColor(hex), bright = false;
          if (parsed) {
            var rgb = hsvToRgb(parsed.hsv.h, parsed.hsv.s, parsed.hsv.b);
            bright = rgb.r * 0.299 + rgb.g * 0.587 + rgb.b * 0.114 > 192;
          }
          html += '<button type="button" class="ant-color-picker-presets-color ' +
            'ant-color-picker-color-block' + (bright ? " bright" : "") + '" ' +
            'data-color="' + hex + '" title="' + hex.toUpperCase() + '">' +
            '<span class="ant-color-picker-color-block-inner" style="background:' + hex + '">' +
            '</span></button>';
        }
        html += '</div></div></div>';
      }
      presetsPanel.innerHTML = html;
      presetButtons = Array.prototype.slice.call(
        presetsPanel.querySelectorAll(".ant-color-picker-presets-color"));
      for (var btn of presetButtons) {
        btn.addEventListener("click", function (e) {
          e.stopPropagation();
          var c = parseColor(this.dataset.color);
          if (!c) return;
          st = c.hsv; st.a = c.a;
          apply(true); emit();
        });
      }
      for (var header of presetsPanel.querySelectorAll(".ant-color-picker-presets-group-header")) {
        header.addEventListener("click", function (e) {
          e.stopPropagation();
          var groupEl = this.closest(".ant-color-picker-presets-group");
          var open = groupEl.classList.toggle("open");
          this.setAttribute("aria-expanded", String(open));
          // 分组高度变化后重新按锚点避让，避免浮层越过视口。
          if (trigger && panel.classList.contains("open")) placeFloating(panel, trigger);
        });
      }
    }
    function syncPresetChecks() {
      var cur = colorToCss(st).toUpperCase();
      for (var btn of presetButtons) {
        var checked = btn.dataset.color.toUpperCase() === cur;
        btn.classList.toggle("checked", checked);
        btn.setAttribute("aria-pressed", String(checked));
      }
    }

    function bindDrag(el, fn) {
      var active = false;
      el.addEventListener("pointerdown", function (e) {
        active = true;
        if (el.setPointerCapture) el.setPointerCapture(e.pointerId);
        fn(e); e.preventDefault(); e.stopPropagation();
      });
      el.addEventListener("pointermove", function (e) { if (active) fn(e); });
      function stop(e) {
        if (!active) return;
        active = false;
        if (e && el.releasePointerCapture && el.hasPointerCapture(e.pointerId)) {
          el.releasePointerCapture(e.pointerId);
        }
        emit();
      }
      el.addEventListener("pointerup", stop);
      el.addEventListener("pointercancel", stop);
    }

    function ratioX(el, e) {
      var r = el.getBoundingClientRect();
      return colorClamp((e.clientX - r.left) / r.width, 0, 1);
    }

    bindDrag(palette, function (e) {
      var r = palette.getBoundingClientRect();
      st.s = colorClamp((e.clientX - r.left) / r.width, 0, 1);
      st.b = 1 - colorClamp((e.clientY - r.top) / r.height, 0, 1);
      apply(); emit();
    });
    bindDrag(hue, function (e) { st.h = ratioX(hue, e) * 359; apply(); emit(); });
    bindDrag(alpha, function (e) { st.a = ratioX(alpha, e); apply(); emit(); });

    palette.addEventListener("keydown", function (e) {
      var step = e.shiftKey ? 0.1 : 0.01, handled = true;
      if (e.key === "ArrowLeft") st.s = colorClamp(st.s - step, 0, 1);
      else if (e.key === "ArrowRight") st.s = colorClamp(st.s + step, 0, 1);
      else if (e.key === "ArrowUp") st.b = colorClamp(st.b + step, 0, 1);
      else if (e.key === "ArrowDown") st.b = colorClamp(st.b - step, 0, 1);
      else handled = false;
      if (handled) { e.preventDefault(); e.stopPropagation(); apply(); emit(); }
    });
    for (var slider of [hue, alpha]) {
      slider.addEventListener("keydown", function (e) {
        var isHue = this.dataset.kind === "hue", max = isHue ? 359 : 100;
        var cur = isHue ? st.h : st.a * 100, next = cur, handled = true;
        var step = e.shiftKey ? 10 : 1;
        if (e.key === "ArrowLeft" || e.key === "ArrowDown") next = cur - step;
        else if (e.key === "ArrowRight" || e.key === "ArrowUp") next = cur + step;
        else if (e.key === "Home") next = 0;
        else if (e.key === "End") next = max;
        else handled = false;
        if (handled) {
          e.preventDefault(); e.stopPropagation();
          next = colorClamp(next, 0, max);
          if (isHue) st.h = next; else st.a = next / 100;
          apply(); emit();
        }
      });
    }
    // 滚轮调节共用 initWheelAdjust 的悬停门槛；writer 直接挂在元素上，
    // 保证复用的面板也更新自己的 st；全局注册表保留作按 kind 的 fallback。
    var hueWriter = function (delta) {
      var next = colorClamp(st.h + delta, 0, 359);
      if (next === st.h) return false;
      st.h = next; apply(); emit();
      return true;
    };
    var alphaWriter = function (delta) {
      var next = colorClamp(st.a * 100 + delta, 0, 100) / 100;
      if (next === st.a) return false;
      st.a = next; apply(); emit();
      return true;
    };
    hue._wheelWriter = hueWriter;
    alpha._wheelWriter = alphaWriter;
    registerWheelSlider("hue", hueWriter);
    registerWheelSlider("alpha", alphaWriter);
    function commitAlpha(raw) {
      // InputNumber formatter 展示 "50%"，解析时去掉单位；非法值回落到基准。
      var v = parseFloat(String(raw == null ? "" : raw).replace(/[^\d.]/g, ""));
      st.a = isFinite(v) ? colorClamp(v, 0, 100) / 100 : st.a;
      apply(); emit();
    }
    alphaInput.addEventListener("change", function () {
      commitAlpha(this.value);
      this.value = Math.round(st.a * 100) + "%";
    });
    alphaInput.addEventListener("blur", function () { apply(true); });
    // ColorAlphaInput.tsx 同样走 ColorSteppers（InputNumber），右侧也有上下箭头。
    alphaInput.parentNode.appendChild(stepActions(alphaInput, "alpha", commitAlpha));
    // Ant Select（小尺寸）观感的格式切换：原生 button/listbox + ↑↓/Home/End/Enter/Esc。
    function setFormat(value) {
      format = (value === "hsb" || value === "hex") ? value : "rgb";
      formatText.textContent = format.toUpperCase();
      for (var opt of formatOptions) {
        opt.setAttribute("aria-selected", String(opt.dataset.format === format));
      }
      buildInputs(); apply();
    }
    function openFormat() {
      formatDropdown.classList.add("open");
      formatBtn.setAttribute("aria-expanded", "true");
      var selected = formatDropdown.querySelector('[aria-selected="true"]') || formatOptions[0];
      selected.focus();
    }
    function closeFormat(restoreFocus) {
      if (!formatDropdown.classList.contains("open")) return;
      formatDropdown.classList.remove("open");
      formatBtn.setAttribute("aria-expanded", "false");
      if (restoreFocus) formatBtn.focus();
    }
    presetsToggle.addEventListener("click", function (e) {
      e.stopPropagation();
      var open = presetsPanel.classList.toggle("open");
      presetsToggle.setAttribute("aria-expanded", String(open));
      // 展开后高度变化，重新按锚点避让，避免超出视口。
      if (trigger && panel.classList.contains("open")) placeFloating(panel, trigger);
    });
    formatBtn.addEventListener("click", function (e) {
      e.stopPropagation();
      if (formatDropdown.classList.contains("open")) closeFormat(false);
      else openFormat();
    });
    formatBtn.addEventListener("keydown", function (e) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
        e.preventDefault(); e.stopPropagation(); openFormat();
      }
    });
    for (var i = 0; i < formatOptions.length; i++) {
      (function (opt, index) {
        opt.addEventListener("click", function (e) {
          e.stopPropagation(); setFormat(opt.dataset.format); closeFormat(true);
        });
        opt.addEventListener("keydown", function (e) {
          var next = -1;
          if (e.key === "ArrowDown") next = (index + 1) % formatOptions.length;
          else if (e.key === "ArrowUp") next = (index - 1 + formatOptions.length) % formatOptions.length;
          else if (e.key === "Home") next = 0;
          else if (e.key === "End") next = formatOptions.length - 1;
          else if (e.key === "Enter" || e.key === " ") {
            e.preventDefault(); e.stopPropagation(); setFormat(opt.dataset.format); closeFormat(true); return;
          } else if (e.key === "Escape") {
            e.preventDefault(); e.stopPropagation(); closeFormat(true); return;
          } else return;
          e.preventDefault(); e.stopPropagation(); formatOptions[next].focus();
        });
      })(formatOptions[i], i);
    }

    function onDocPointer(e) {
      if (formatDropdown.classList.contains("open") && !formatWrapper.contains(e.target)) {
        closeFormat(false);
      }
      if (!panel.contains(e.target) && !(trigger && trigger.contains(e.target))) cancel();
    }
    function onKey(e) {
      if (e.key !== "Escape") return;
      if (formatDropdown.classList.contains("open")) {
        e.preventDefault(); e.stopPropagation(); closeFormat(true); return;
      }
      e.preventDefault(); e.stopPropagation();
      cancel();
      if (trigger && trigger.focus) trigger.focus();
    }
    function open(anchor, value) {
      // 同一锚点重复点击保留草稿与基准值，不重置用户正在做的选择。
      if (panel.classList.contains("open") && trigger === anchor) return;
      if (activeColorPicker && activeColorPicker !== inst) activeColorPicker.close();
      if (value != null) setColor(value);
      base = { h: st.h, s: st.s, b: st.b, a: st.a };
      trigger = anchor || null;
      var host = document.getElementById("topmostdiv") || document.body;
      if (panel.parentElement !== host) host.appendChild(panel);
      panel.classList.add("open");
      if (anchor) placeFloating(panel, anchor);
      activeColorPicker = inst;
      document.addEventListener("pointerdown", onDocPointer, true);
      // 挂 window 捕获：右键菜单的 document 捕获监听先注册，挂 document 会在
      // 同一节点上后执行，stopPropagation 挡不住它（会连带菜单一起销毁）。
      window.addEventListener("keydown", onKey, true);
      palette.focus();
    }
    function close() {
      if (!panel.classList.contains("open")) return;
      closeFormat(false);
      panel.classList.remove("open");
      document.removeEventListener("pointerdown", onDocPointer, true);
      window.removeEventListener("keydown", onKey, true);
      if (activeColorPicker === inst) activeColorPicker = null;
    }
    function cancel() {
      if (raf) { cancelAnimationFrame(raf); raf = 0; }
      if (base) { st = base; base = null; apply(true); }
      close();
    }
    function commit() {
      if (raf) { cancelAnimationFrame(raf); raf = 0; }
      base = null;
      if (opts.onCommit) opts.onCommit(colorToCss(st), inst);
      close();
    }
    function setColor(value) {
      var c = parseColor(value);
      if (!c) return;
      st = c.hsv; st.a = c.a;
      apply(true);
    }

    inst = { el: panel, open: open, close: close, cancel: cancel, commit: commit,
             setColor: setColor, getBase: function () {
               return base ? colorToCss(base) : null;
             },
             getColor: function () { return colorToCss(st); }, apply: apply };
    panel.querySelector(".ant-color-picker-cancel").addEventListener("click", function (e) {
      e.stopPropagation(); cancel();
      if (trigger && trigger.focus) trigger.focus();
    });
    panel.querySelector(".ant-color-picker-confirm").addEventListener("click", function (e) {
      e.stopPropagation(); commit();
      if (trigger && trigger.focus) trigger.focus();
    });
    buildPresets();
    buildInputs();
    apply();
    return inst;
  }

  /* ---- 设置侧栏色块：仅颜色方块（Ant showText=false 观感）----------------
   * 与 netlist/右键触发器的差别：不挂文字，紧凑 20px，用于设置行开关左侧。
   * data-vars 支持一个色块同时改多个 CSS 变量（如叠加高亮态）。
   */
  var settingSwatches = [];

  function currentColor(vars) {
    // 与画布共用主题色缓存：用户覆盖来自 colorBuckets，回退来自初始化时的
    // CSS 快照，避免切主题后读 computed 值触发整页样式重算。
    return IBOM.render.themeColor(vars[0]);
  }

  function createColorSwatch(opts) {
    opts = opts || {};
    var vars = Array.isArray(opts.vars) ? opts.vars : [opts.vars];
    // 用 span 而非 button：色块嵌在 label.ant-form-item 内，button 是 labelable
    // 元素会劫持 label 点击（点文字变成点色块，Switch 不再切换）。span 不劫持，
    // role/tabindex/keydown 补齐按钮语义与键盘可达。
    var btn = document.createElement("span");
    btn.className = "ant-color-picker-swatch";
    btn.setAttribute("role", "button");
    btn.tabIndex = 0;
    var label = opts.label || IBOM.i18n.text("menu.colorHint");
    var themeAware = vars.some(function (v) { return IBOM.render.isThemeColorVar(v); });
    var hint = label + "\n" + IBOM.i18n.text("menu.colorResetHint");
    if (themeAware) hint += "\n" + IBOM.i18n.text("menu.colorThemeScope");
    btn.setAttribute("data-ant-tip", hint);
    btn.setAttribute("aria-label", label);
    btn.setAttribute("data-color-vars", vars.join(","));
    btn.setAttribute("data-theme-aware", String(themeAware));
    // 深浅分桶只保留在 tooltip 文案里，不再画 9px 日月标记：实测看不清。
    btn.innerHTML = '<span class="ant-color-picker-color-block">' +
      '<span class="ant-color-picker-color-block-inner"></span></span>';

    var picker = createColorPicker({
      value: currentColor(vars),
      onCommit: function (color) { IBOM.render.setCustomColor(vars, color); }
    });
    picker.el.classList.add("settings-color-picker");

    function open(e) {
      // 色块虽是 span，但仍嵌在 label.ant-form-item 内；任何点击（包括禁用态）
      // 都必须取消默认动作，否则浏览器会转发给同一 label 内的 Switch。
      if (e && e.cancelable) e.preventDefault();
      e.stopPropagation();
      if (btn.getAttribute("aria-disabled") === "true") return;
      picker.setColor(currentColor(vars));
      picker.open(btn);
    }
    btn.addEventListener("click", open);
    btn.addEventListener("keydown", function (e) {
      if (e.key === "Enter" || e.key === " ") { e.preventDefault(); open(e); }
    });
    // 右键直接恢复主题默认值：删除全部 inline 覆盖（多变量项一起恢复），
    // 深色/浅色主题各自回落到对应令牌色，而非写死某个主题的色值。
    btn.addEventListener("contextmenu", function (e) {
      e.preventDefault();
      e.stopPropagation();
      if (btn.getAttribute("aria-disabled") === "true") return;
      IBOM.render.setCustomColor(vars, null);
    });

    var entry = { btn: btn, vars: vars };
    settingSwatches.push(entry);
    syncSwatch(entry);
    return btn;
  }

  // 关闭颜色覆盖时画布回落到主题色，但色块仍显示用户已保存的选色：
  // 开关表达“是否应用”，色块表达“选了什么”，两者不应互相覆盖。
  function swatchColorWhenDisabled(vars) {
    var all = IBOM.state.settings.customColors || {};
    var root = document.getElementById("topmostdiv");
    var theme = root && root.classList.contains("dark") ? "dark" : "light";
    var bucket = all[theme] || {};
    for (var v of vars) {
      if (bucket[v]) return bucket[v];
    }
    return currentColor(vars);
  }

  function syncSwatch(entry) {
    var btn = entry.btn;
    var enabled = IBOM.state.settings.colorEnabled || {};
    var disabled = btn.dataset.layerDisabled === "true" ||
      btn.dataset.rowDisabled === "true" ||
      entry.vars.some(function (v) { return enabled[v] === false; });
    btn.setAttribute("aria-disabled", String(disabled));
    btn.tabIndex = disabled ? -1 : 0;
    btn.classList.toggle("swatch-disabled", disabled);
    var block = btn.querySelector(".ant-color-picker-color-block-inner");
    if (block) {
      block.style.background = disabled
        ? swatchColorWhenDisabled(entry.vars)
        : currentColor(entry.vars);
    }
  }

  function syncColorSwatches() {
    for (var entry of settingSwatches) syncSwatch(entry);
  }

  function initColorSwatches() {
    settingSwatches.length = 0;
    var slots = document.querySelectorAll(".settings-color-swatch-slot");
    for (var slot of slots) {
      var vars = (slot.dataset.vars || "").split(",").map(function (s) {
        return s.trim();
      }).filter(Boolean);
      if (!vars.length) continue;
      var label = slot.getAttribute("data-ant-tip") || slot.dataset.label ||
        IBOM.i18n.text("menu.colorHint");
      var swatch = createColorSwatch({ vars: vars, label: label });
      slot.replaceWith(swatch);
    }
    syncColorSwitches();
    syncColorSwatches();
  }

  // 颜色覆盖开关：和 customColors 分开持久化（开关状态深浅共用）。
  function syncColorSwitches() {
    var enabled = IBOM.state.settings.colorEnabled || {};
    var inputs = document.querySelectorAll(".color-enable");
    for (var input of inputs) {
      var vars = (input.dataset.vars || "").split(",").filter(Boolean);
      input.checked = vars.every(function (v) { return enabled[v] !== false; });
      var label = IBOM.i18n.text("menu.colorEnabled");
      input.setAttribute("data-ant-tip", label);
      input.setAttribute("aria-label", label);
    }
  }

  // 设置行的 label 包裹了整行文字与控件；原生 label 会把文字点击转发给
  // 同行的 Switch。取消非交互区域的 click 默认动作即可保留 label 的可访问
  // 名称，同时让 Switch 只在自身（含透明 input 覆盖层）被点击时切换。
  var labelGuardBound = false;
  function initSettingsLabelGuard() {
    if (labelGuardBound) return;
    labelGuardBound = true;
    var interactive = "input, button, select, textarea, a, [role='button'], .ant-switch";
    document.addEventListener("click", function (e) {
      var label = e.target && e.target.closest
        ? e.target.closest(".settings-drawer label.ant-form-item") : null;
      if (!label || e.target.closest(interactive)) return;
      e.preventDefault();
      // Tree 父节点例外：文字/空白区是折叠热区，但仍不碰父行自己的 Switch。
      // 开关本体命中 interactive 已在上面 return，点它只切换开关、不收合子节点。
      if (label.classList.contains("settings-tree-parent")
          && !e.target.closest(".ant-form-control")) {
        var switcher = label.querySelector(".ant-tree-switcher");
        var childrenId = switcher && switcher.getAttribute("aria-controls");
        if (childrenId && IBOM.bom && IBOM.bom.toggleSubLayers) {
          IBOM.bom.toggleSubLayers(childrenId, switcher);
        }
      }
    });
  }

  // 滚轮按 step 网格对齐（10.5↑→11），非网格值一次归位；悬停满 300ms
  // 才接管滚轮，避免滚页误调。移出、失焦或切换控件都会重新计时。
  var WHEEL_HOVER_DELAY_MS = 300;
  var wheelAdjustBound = false;
  var wheelHoverEl = null;
  var wheelHoverTimer = null;
  var wheelArmedEl = null;
  // 自定义 slider（颜色 hue/alpha）不是 input，没有 value/step 语义；
  // 由控件在构建时注册按 kind 的写值回调，滚轮 handler 统一调度。
  var wheelSliderWriters = {};
  function registerWheelSlider(kind, writer) {
    wheelSliderWriters[kind] = writer;
  }
  function parseWheelValue(raw) {
    var m = /^\s*([+-]?\d+(?:\.\d+)?)(.*)$/.exec(String(raw == null ? "" : raw));
    if (!m) return null;
    return { value: parseFloat(m[1]), suffix: m[2] || "" };
  }
  function initWheelAdjust() {
    if (wheelAdjustBound) return;
    wheelAdjustBound = true;
    var selector = ".settings-drawer input[type=range], input[type=number], " +
      "input[role=spinbutton][inputmode=numeric], [data-wheel-kind]";
    function eligible(target) {
      return target && target.closest ? target.closest(selector) : null;
    }
    function clearWheelHover() {
      if (wheelHoverTimer) {
        clearTimeout(wheelHoverTimer);
        wheelHoverTimer = null;
      }
      wheelHoverEl = null;
      wheelArmedEl = null;
    }
    function trackWheelHover(el) {
      if (wheelHoverEl === el) return;
      clearWheelHover();
      if (!el || el.disabled || el.readOnly) return;
      wheelHoverEl = el;
      wheelHoverTimer = setTimeout(function () {
        wheelHoverTimer = null;
        if (wheelHoverEl === el) wheelArmedEl = el;
      }, WHEEL_HOVER_DELAY_MS);
    }
    document.addEventListener("mouseover", function (e) {
      trackWheelHover(eligible(e.target));
    });
    document.addEventListener("mouseout", function (e) {
      var el = eligible(e.target);
      if (!el || el !== wheelHoverEl) return;
      // 只在真正离开该控件时撤销；若在控件内部节点间移动，继续保留计时。
      if (e.relatedTarget && el.contains(e.relatedTarget)) return;
      clearWheelHover();
    });
    window.addEventListener("blur", clearWheelHover);
    document.addEventListener("wheel", function (e) {
      var el = eligible(e.target);
      if (!el || el !== wheelArmedEl || !e.deltaY || el.disabled || el.readOnly) return;
      // 自定义 slider：统一走注册回调（颜色 hue/alpha），共用同一套悬停门槛。
      var kind = el.getAttribute("data-wheel-kind");
      if (kind) {
        // 优先用元素自身回调（面板可复用/重建，避免全局 writer 指向旧面板）；
        // 全局注册表作为按 kind 的 fallback。
        var writer = el._wheelWriter || wheelSliderWriters[kind];
        if (!writer) return;
        var customStep = parseFloat(el.getAttribute("data-wheel-step")) || 1;
        var dir = e.deltaY < 0 ? 1 : -1;
        var moved = writer(dir * customStep);
        if (moved) {
          e.preventDefault();
          e.stopPropagation();
        }
        return;
      }
      var parsed = parseWheelValue(el.value);
      if (!parsed || !isFinite(parsed.value)) return;
      var stepRaw = el.getAttribute("step") || el.dataset.wheelStep || "1";
      var step = parseFloat(stepRaw);
      if (!isFinite(step) || step <= 0) step = 1;
      var minRaw = el.getAttribute("aria-valuemin");
      if (minRaw == null) minRaw = el.min;
      var maxRaw = el.getAttribute("aria-valuemax");
      if (maxRaw == null) maxRaw = el.max;
      var min = parseFloat(minRaw), max = parseFloat(maxRaw);
      // 归到滚动方向上的下一个网格点：用 step 为单位做整数索引，避免 ±step 后
      // 仍落在网格之间（10.5+1=11.5 这种非整数间隔值）。tiny 容差修掉 0.1 这类
      // 二进制浮点除法误差（2.35/0.1=23.499… 会被错误 floor 到 2.3）。
      var units = parsed.value / step;
      var tiny = 1e-6;
      var index = e.deltaY < 0
        ? Math.floor(units + tiny)
        : Math.ceil(units - tiny);
      var next = (index + (e.deltaY < 0 ? 1 : -1)) * step;
      if (isFinite(min)) next = Math.max(min, next);
      if (isFinite(max)) next = Math.min(max, next);
      // 用 toPrecision 去掉 toFixed(0.1) 一类二进制尾数，不按 step 小数位补零。
      el.value = Number(next.toPrecision(12)) + parsed.suffix;
      e.preventDefault();
      e.stopPropagation();
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
    }, { passive: false });
  }

  return {
    createItem: createItem, divider: divider, createColorPicker: createColorPicker,
    createColorSwatch: createColorSwatch, initColorSwatches: initColorSwatches,
    syncColorSwatches: syncColorSwatches,
    initSettingsLabelGuard: initSettingsLabelGuard, initWheelAdjust: initWheelAdjust,
    activeColorPicker: function () { return activeColorPicker; },
    rgbToHsv: rgbToHsv, hsvToRgb: hsvToRgb, parseColor: parseColor,
    formatColorLabel: formatColorLabel
  };
})();

