/* Pure helpers shared by the runtime and Node unit tests.
 * No DOM, no storage, no logging: only deterministic state transforms.
 * Loaded before ibom.js so the runtime wrappers can delegate to IBOM.pure.
 */
(function (root) {
  'use strict';

  // BOM 结构签名：只有这些字段变化才需要重建行 DOM。勾选/高亮/标记属于
  // 行内状态，走同步路径或显式 force，不在此签名内。
  function bomStructureKey(state, view) {
    var s = state || {};
    var v = view || {};
    return [
      s.bommode, s.canvaslayout, s.bomlayout,
      (s.columnOrder || []).join(","),
      (s.hiddenColumns || []).join(","),
      v.sortColumn || "", v.sortOrder || "",
      v.reflookup || "",
      Array.from(v.assemblyFilter || []).sort().join(","),
      s.language || ""
    ].join("|");
  }

  // 勾选列名输入：逗号分隔，去空白，丢弃空项；保留顺序与大小写。
  function parseCheckboxList(value) {
    if (!value) return [];
    return String(value).split(",").map(function (e) {
      return e.trim();
    }).filter(function (e) {
      return e.length > 0;
    });
  }

  // 查找串前缀：封装/规格/位号三类中英文别名；半角与全角冒号均识别。
  // 未识别前缀时整串按小写关键词处理，不丢字符。
  var FOOTPRINT_PREFIXES = ["封装", "footprint", "package", "封装类型"];
  var VALUE_PREFIXES = ["规格", "value", "val", "参数", "参数值"];
  var REFERENCE_PREFIXES = ["位号", "ref", "reference", "references", "编号"];

  function parseLookupField(raw) {
    if (!raw) return { field: null, keyword: "" };
    var m = raw.match(/^([^:：]+)[:：][\s　]*(.+)$/);
    if (!m) return { field: null, keyword: raw.toLowerCase() };
    var prefix = m[1].trim().toLowerCase();
    var keyword = m[2].trim().toLowerCase();
    var field = null;
    if (FOOTPRINT_PREFIXES.includes(prefix)) field = "Footprint";
    else if (VALUE_PREFIXES.includes(prefix)) field = "Value";
    else if (REFERENCE_PREFIXES.includes(prefix)) field = "References";
    else return { field: null, keyword: raw.toLowerCase() };
    return { field: field, keyword: keyword };
  }

  // 勾选列存储集合的单一真相变换：在既有 refsSet 上增删索引并返回 csv。
  // Set 由各路径持有（行内路径含旧字符串位号的 convert 兼容），纯函数只负责
  // 增删语义与稳定序列化，与运行时 `[...refsSet].join(",")` 完全一致。
  // 原地修改 refsSet 是刻意的：调用方后续仍读取同一集合做三态/统计。
  function applyCheckboxRefs(refsSet, indices, checked) {
    for (var i = 0; i < indices.length; i++) {
      if (checked) refsSet.add(indices[i]); else refsSet.delete(indices[i]);
    }
    return Array.from(refsSet).join(",");
  }

  // 把文本转成可安全塞进 innerHTML 的实体（& < > " '）。
  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }

  // 大小写无关高亮：只对关键词本身加 <mark>，非命中部分一律转义。
  // keyword 由调用方按查找串解析一次后传入，避免每行每格重复 parseLookupField。
  function highlightKeyword(s, keyword) {
    var text = String(s);
    if (!keyword) return escapeHtml(text);
    var lower = text.toLowerCase();
    var kw = String(keyword).toLowerCase();
    // 某些字符（如 İ）小写后长度变化，按 kw 长度切原文会错位；跳过高亮。
    if (lower.length !== text.length) return escapeHtml(text);
    var parts = lower.split(kw);
    if (parts.length === 1) return escapeHtml(text);
    var r = "";
    var pos = 0;
    for (var i = 0; i < parts.length; i++) {
      if (i > 0) {
        r += '<mark class="highlight">' + escapeHtml(text.substring(pos, pos + kw.length)) + '</mark>';
        pos += kw.length;
      }
      r += escapeHtml(text.substring(pos, pos + parts[i].length));
      pos += parts[i].length;
    }
    return r;
  }

  // 单个位号是否命中查找串。opts 由运行时按“一次查找”构建：
  // { exactRefMode, keyword, field, referencesVisible, fields, hiddenColumns, fieldValues }
  // exactRefMode 下只做完整位号相等，不查字段；模糊模式沿用前缀限定/可见字段口径。
  function matchesRef(ref, opts) {
    var o = opts || {};
    var name = String(ref[0]).toLowerCase();
    var kw = o.keyword || "";
    if (!kw) return false;
    if (o.exactRefMode) return name === kw;
    var ok = false;
    if (o.field === null || o.field === "References") {
      if (o.referencesVisible && name.indexOf(kw) >= 0) ok = true;
    }
    if (!ok && o.field !== "References") {
      var fields = o.fields || [];
      var hidden = o.hiddenColumns || [];
      var values = o.fieldValues || [];
      for (var i = 0; i < fields.length; i++) {
        var f = fields[i];
        // 前缀限定字段时只匹配该字段；无前缀时匹配所有可见字段。
        if (o.field !== null && o.field !== f) continue;
        if (o.field === null && hidden.indexOf(f) >= 0) continue;
        // values 是 { footprint索引 → [字段值...] }，字段列顺序与 fields 一致。
        // 行索引取 ref[1]、列索引取 i；不要写反，否则只有 index 0/1 意外命中。
        var row = values[ref[1]] || [];
        if (row[i] == null) continue;  // 缺字段不参与匹配，别把 "undefined" 当值
        if (String(row[i]).toLowerCase().indexOf(kw) >= 0) {
          ok = true;
          break;
        }
      }
    }
    return ok;
  }

  // 勾选三态：storedSet 中缺少任一当前位号 => 非全选；空集合也算全选（保持旧口径）。
  function checkboxState(storedSet, refIndices) {
    var current = new Set(refIndices);
    var missing = 0;
    var it = current.values();
    for (var step = it.next(); !step.done; step = it.next()) {
      if (!storedSet || !storedSet.has(step.value)) missing++;
    }
    if (missing === 0) return "checked";
    if (missing === current.size) return "unchecked";
    return "indeterminate";
  }

  // 装配类型：BRD 直通路径用 padmounts（来自 x1C plated flag）作权威分类；
  // official render 路径没有该旁路，退回到焊盘几何：只有带明确铜环的 th 焊盘才算 DIP。
  // exportJson 也把 NPTH/孔-only 记录编码成 type=="th"，但其铜环尺寸不超过
  // drill 包络（round [d,0]、slot [w,h]），不能据此判成插件件。
  function isPlatedThroughPad(pad) {
    if (!pad || pad.type !== "th") return false;
    var size = pad.size, drill = pad.drillsize;
    if (!size || !drill || !(size[0] > 0) || !(size[1] > 0)) return false;
    var dw = drill[0], dh = drill[1] > 0 ? drill[1] : drill[0];
    if (!(dw > 0) || !(dh > 0)) return false;
    return size[0] > dw && size[1] > dh;
  }

  // SMT/DIP 判定：BRD 直通路径的 padmounts 优先；官方链回退到带铜环通孔，
  // 再退到“有 pad 即 SMT”。与旧 mountTypeOf 的三轮扫描顺序完全一致。
  function mountTypeForRefs(refs, footprints, padmounts) {
    var i, r, fp, authoritative;
    if (padmounts) {
      for (i = 0; i < refs.length; i++) {
        r = refs[i];
        fp = footprints[r[1]];
        authoritative = padmounts[fp && fp.ref ? fp.ref : r[0]];
        if (authoritative === "DIP" || authoritative === "SMT") return authoritative;
      }
    }
    for (i = 0; i < refs.length; i++) {
      fp = footprints[refs[i][1]];
      if (!fp || !fp.pads) continue;
      for (var j = 0; j < fp.pads.length; j++) {
        if (isPlatedThroughPad(fp.pads[j])) return "DIP";
      }
    }
    for (i = 0; i < refs.length; i++) {
      fp = footprints[refs[i][1]];
      if (fp && fp.pads && fp.pads.length > 0) return "SMT";
    }
    return "";
  }

  // (height) 前缀和二分：返回第一个「行尾 > y」的行下标。
  // 行为与旧 vbFindInPrefix 完全一致：prefix[i+1] <= y 视为已越过第 i 行。
  function findPrefixIndex(prefix, y) {
    var lo = 0, hi = prefix.length - 1;
    while (lo < hi) {
      var mid = (lo + hi) >> 1;
      if (prefix[mid + 1] <= y) lo = mid + 1; else hi = mid;
    }
    return lo;
  }

  // 由滚动位置/视口高度/overscan 计算行窗口与上下 spacer。
  // prefix 是「当前序列」的前缀和：普通模式用全量行，过滤模式用命中行。
  function computeVirtualWindow(prefix, scrollTop, viewportHeight, overscan, rowPad) {
    var n = prefix.length - 1;
    if (n <= 0) return { start: 0, end: -1, top: 0, bottom: 0 };
    var h = viewportHeight > 0 ? viewportHeight : 0;
    var topY = Math.max(0, scrollTop - overscan);
    var bottomY = Math.max(0, scrollTop + h + overscan);
    var s = Math.max(0, findPrefixIndex(prefix, topY) - rowPad);
    var e = Math.min(n - 1, findPrefixIndex(prefix, bottomY) + rowPad);
    return {
      start: s,
      end: e,
      top: prefix[s],
      bottom: prefix[n] - prefix[e + 1]
    };
  }

  // ---- 值解析：与 util.js 的旧口径逐字等价，但不再依赖 DOM/storage ----
  function createUnits() {
    var u = {
      prefixes: {
        giga: ["G", "g", "giga", "Giga", "GIGA"],
        mega: ["M", "mega", "Mega", "MEGA"],
        kilo: ["K", "k", "kilo", "Kilo", "KILO"],
        milli: ["m", "milli", "Milli", "MILLI"],
        micro: ["U", "u", "micro", "Micro", "MICRO", "μ", "µ"],
        nano: ["N", "n", "nano", "Nano", "NANO"],
        pico: ["P", "p", "pico", "Pico", "PICO"]
      },
      unitsShort: ["R", "r", "Ω", "ω", "F", "f", "H", "h"],
      unitsLong: [
        "OHM", "Ohm", "ohm", "ohms",
        "FARAD", "Farad", "farad",
        "HENRY", "Henry", "henry"
      ],
      valueRegex: null,
      valueAltRegex: null
    };
    u.getMultiplier = function (s) {
      if (this.prefixes.giga.includes(s)) return 1e9;
      if (this.prefixes.mega.includes(s)) return 1e6;
      if (this.prefixes.kilo.includes(s)) return 1e3;
      if (this.prefixes.milli.includes(s)) return 1e-3;
      if (this.prefixes.micro.includes(s)) return 1e-6;
      if (this.prefixes.nano.includes(s)) return 1e-9;
      if (this.prefixes.pico.includes(s)) return 1e-12;
      return 1;
    };
    prepareUnits(u);
    return u;
  }

  function prepareUnits(u) {
    var allPrefixes = u.prefixes.giga
      .concat(u.prefixes.mega)
      .concat(u.prefixes.kilo)
      .concat(u.prefixes.milli)
      .concat(u.prefixes.micro)
      .concat(u.prefixes.nano)
      .concat(u.prefixes.pico);
    var allUnits = u.unitsShort.concat(u.unitsLong);
    u.valueRegex = new RegExp("^([0-9\\.]+)" +
      "\\s*(" + allPrefixes.join("|") + ")?" +
      "(" + allUnits.join("|") + ")?" +
      "(\\b.*)?$", "");
    u.valueAltRegex = new RegExp("^([0-9]*)" +
      "(" + u.unitsShort.join("|") + ")?" +
      "([GgMmKkUuNnPp])?" +
      "([0-9]*)" +
      "(\\b.*)?$", "");
    return u;
  }

  function inferUnit(unit, ref) {
    if (unit) {
      if (unit === "Ω" || unit === "ω") unit = "r";
      unit = unit.toLowerCase();
      if (unit === "ohm" || unit === "ohms") unit = "r";
      return unit[0];
    }
    var resarr = /^([a-z]+)\d+$/i.exec(String(ref == null ? "" : ref));
    switch (Array.isArray(resarr) && resarr[1].toLowerCase()) {
      case "c": return "f";
      case "l": return "h";
      case "r":
      case "rv": return "r";
    }
    return null;
  }

  function parseValue(val, ref, units) {
    if (!units) units = createUnits();
    var text = String(val == null ? "" : val).replace(/,/g, "");
    var match = units.valueRegex.exec(text);
    if (Array.isArray(match)) {
      var unit = inferUnit(match[3], ref);
      var v = parseFloat(match[1]);
      if (!unit || !isFinite(v)) return null;  // "." 等残缺值不能进比较器（NaN 破坏反对称）
      if (match[2]) v = v * units.getMultiplier(match[2]);
      return { val: v, unit: unit, extra: match[4] };
    }
    match = units.valueAltRegex.exec(text);
    if (Array.isArray(match) && (match[1] || match[4])) {
      unit = inferUnit(match[2], ref);
      v = parseFloat(match[1] + "." + match[4]);
      if (!unit || !isFinite(v)) return null;
      if (match[3]) v = v * units.getMultiplier(match[3]);
      return { val: v, unit: unit, extra: match[5] };
    }
    return null;
  }

  function valueCompare(a, b, stra, strb) {
    // 保持旧口径：extra 可能缺失(undefined)或空串，用宽松比较视为相同。
    if (a === null && b === null) {
      if (stra != strb) return stra > strb ? 1 : -1;
      return 0;
    }
    if (a === null) return 1;
    if (b === null) return -1;
    if (a.unit != b.unit) return a.unit > b.unit ? 1 : -1;
    if (a.val != b.val) return a.val > b.val ? 1 : -1;
    if (a.extra != b.extra) return a.extra > b.extra ? 1 : -1;
    return 0;
  }

  // ---- 颜色：canvas 兜底留在 util.js，纯函数只处理字面量 ----
  function colorClamp(v, lo, hi) { return Math.max(lo, Math.min(hi, v)); }

  function rgbToHsv(r, g, b) {
    r /= 255; g /= 255; b /= 255;
    var max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min, h = 0;
    if (d > 0) {
      if (max === r) h = 60 * (((g - b) / d) % 6);
      else if (max === g) h = 60 * ((b - r) / d + 2);
      else h = 60 * ((r - g) / d + 4);
    }
    if (h < 0) h += 360;
    return { h: h, s: max ? d / max : 0, b: max };
  }

  function hsvToRgb(h, s, b) {
    var c = b * s, x = c * (1 - Math.abs(((h / 60) % 2) - 1)), m = b - c;
    var r = 0, g = 0, bl = 0;
    if (h < 60) { r = c; g = x; }
    else if (h < 120) { r = x; g = c; }
    else if (h < 180) { g = c; bl = x; }
    else if (h < 240) { g = x; bl = c; }
    else if (h < 300) { r = x; bl = c; }
    else { r = c; bl = x; }
    return {
      r: Math.round((r + m) * 255),
      g: Math.round((g + m) * 255),
      b: Math.round((bl + m) * 255)
    };
  }

  function hexByte(n) {
    return ("0" + colorClamp(Math.round(n), 0, 255).toString(16)).slice(-2);
  }

  function parseColorLiteral(value) {
    var s = String(value == null ? "" : value).trim(), m, h;
    if (!s) return null;
    if ((m = /^#([0-9a-f]{3,8})$/i.exec(s))) {
      h = m[1];
      if (h.length === 3 || h.length === 4) {
        h = h.split("").map(function (c) { return c + c; }).join("");
      }
      if (h.length !== 6 && h.length !== 8) return null;
      return {
        hsv: rgbToHsv(
          parseInt(h.slice(0, 2), 16),
          parseInt(h.slice(2, 4), 16),
          parseInt(h.slice(4, 6), 16)),
        a: h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1
      };
    }
    if ((m = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)\s*(?:,\s*([\d.]+)\s*)?\)$/i.exec(s))) {
      return { hsv: rgbToHsv(+m[1], +m[2], +m[3]), a: m[4] == null ? 1 : +m[4] };
    }
    return null;
  }

  function colorToCss(st) {
    var rgb = hsvToRgb(st.h, st.s, st.b);
    var hex = "#" + hexByte(rgb.r) + hexByte(rgb.g) + hexByte(rgb.b);
    return st.a >= 0.999 ? hex : hex + hexByte(st.a * 255);
  }

  function formatColorLabel(value) {
    var s = String(value == null ? "" : value).trim();
    var m = /^#([0-9a-f]{6})([0-9a-f]{2})$/i.exec(s);
    if (m) {
      var alpha = Math.round(parseInt(m[2], 16) / 255 * 100);
      return (alpha < 100 ? "#" + m[1] + "," + alpha + "%" : "#" + m[1]).toUpperCase();
    }
    var rgb = /^rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)$/i.exec(s);
    if (rgb) {
      var a = rgb[4] == null ? 100 : Math.round(colorClamp(+rgb[4], 0, 1) * 100);
      var h = "#" + hexByte(+rgb[1]) + hexByte(+rgb[2]) + hexByte(+rgb[3]);
      return (a < 100 ? h + "," + a + "%" : h).toUpperCase();
    }
    return s.toUpperCase();
  }

  // ---- 几何判定：canvas 相关的 pointWithinPad 仍留在 render.js ----
  function deg2rad(deg) { return deg * Math.PI / 180; }

  function rotateVector(v, angle) {
    var a = deg2rad(angle), c = Math.cos(a), s = Math.sin(a);
    return [v[0] * c - v[1] * s, v[0] * s + v[1] * c];
  }

  function modulo(n, mod) { return ((n % mod) + mod) % mod; }

  function pointWithinDistanceToSegment(x, y, x1, y1, x2, y2, d) {
    var A = x - x1, B = y - y1, C = x2 - x1, D = y2 - y1;
    var dot = A * C + B * D, lenSq = C * C + D * D, dx, dy;
    if (lenSq === 0) {
      dx = x - x1; dy = y - y1;
    } else {
      var param = dot / lenSq;
      var xx = param < 0 ? x1 : (param > 1 ? x2 : x1 + param * C);
      var yy = param < 0 ? y1 : (param > 1 ? y2 : y1 + param * D);
      dx = x - xx; dy = y - yy;
    }
    return dx * dx + dy * dy <= d * d;
  }

  function pointWithinDistanceToArc(x, y, xc, yc, radius, startangle, endangle, d) {
    var dx = x - xc, dy = y - yc, rSq = dx * dx + dy * dy;
    var rmin = Math.max(0, radius - d), rmax = radius + d;
    if (rSq < rmin * rmin || rSq > rmax * rmax) return false;
    var angle1 = modulo(deg2rad(startangle), 2 * Math.PI);
    var d1x = xc + radius * Math.cos(angle1) - x;
    var d1y = yc + radius * Math.sin(angle1) - y;
    if (d1x * d1x + d1y * d1y <= d * d) return true;
    var angle2 = modulo(deg2rad(endangle), 2 * Math.PI);
    var d2x = xc + radius * Math.cos(angle2) - x;
    var d2y = yc + radius * Math.sin(angle2) - y;
    if (d2x * d2x + d2y * d2y <= d * d) return true;
    var angle = modulo(Math.atan2(dy, dx), 2 * Math.PI);
    return angle1 > angle2 ? (angle >= angle1 || angle <= angle2)
      : (angle >= angle1 && angle <= angle2);
  }

  function pointWithinFootprintBbox(x, y, bbox) {
    if (!bbox) return false;
    var v = rotateVector([x - bbox.pos[0], y - bbox.pos[1]], bbox.angle);
    return bbox.relpos[0] <= v[0] && v[0] <= bbox.relpos[0] + bbox.size[0] &&
      bbox.relpos[1] <= v[1] && v[1] <= bbox.relpos[1] + bbox.size[1];
  }

  // bbox 旋转后的轴对齐外包围盒：网格索引用它做候选粗筛，精确判定仍走
  // pointWithinFootprintBbox，避免把粗筛误差带进点击语义。
  function footprintBBoxBounds(bbox) {
    if (!bbox) return null;
    var corners = [];
    for (var i = 0; i < 2; i++) {
      for (var j = 0; j < 2; j++) {
        corners.push(rotateVector([
          bbox.relpos[0] + bbox.size[0] * i,
          bbox.relpos[1] + bbox.size[1] * j
        ], -bbox.angle));
      }
    }
    return {
      minx: bbox.pos[0] + Math.min.apply(null, corners.map(function (c) { return c[0]; })),
      maxx: bbox.pos[0] + Math.max.apply(null, corners.map(function (c) { return c[0]; })),
      miny: bbox.pos[1] + Math.min.apply(null, corners.map(function (c) { return c[1]; })),
      maxy: bbox.pos[1] + Math.max.apply(null, corners.map(function (c) { return c[1]; }))
    };
  }

  // ---- 表列宽：DOM 只负责识别列类型，夹取/分配都是纯数值变换 ----
  function clampColumnWidths(widths, mins, total) {
    var w = widths.slice();
    if (!w.length) return w;
    var sum = w.reduce(function (a, b) { return a + b; }, 0);
    if (sum > 0 && total > 0 && sum !== total) {
      w = w.map(function (x) { return x * total / sum; });
    }
    for (var pass = 0; pass < 4; pass++) {
      var deficit = 0;
      for (var i = 0; i < w.length; i++) {
        if (w[i] < mins[i]) { deficit += mins[i] - w[i]; w[i] = mins[i]; }
      }
      if (deficit <= 0) break;
      var donors = [];
      for (var k = 0; k < w.length; k++) {
        var spare = w[k] - mins[k];
        if (spare > 0) donors.push({ i: k, spare: spare });
      }
      donors.sort(function (a, b) { return b.spare - a.spare; });
      for (var d of donors) {
        var give = Math.min(d.spare, deficit);
        w[d.i] -= give;
        deficit -= give;
        if (deficit <= 0) break;
      }
      if (deficit <= 0) break;
    }
    return w;
  }

  function preferredColumnWidths(kinds, total) {
    var n = kinds.length || 1;
    return kinds.map(function (kind) {
      if (kind === "num") return 44;
      if (kind === "checkbox") return 26;
      if (kind === "assembly") return 64;
      if (kind === "quantity") return 72;
      if (kind === "references") return total * 0.35;
      if (kind === "value") return total * 0.16;
      if (kind === "footprint") return total * 0.28;
      return total * (0.3 / n);
    });
  }

  // 其他纯工具：稳定哈希、勾选 CSV、行重排、单调高度二分、最近引脚号。
  function fallbackHash(seed) {
    var text = String(seed == null ? "" : seed);
    var h1 = 0x811c9dc5, h2 = 0x01000193;
    for (var i = 0; i < text.length; i++) {
      var c = text.charCodeAt(i);
      h1 = Math.imul(h1 ^ c, 0x01000193);
      h2 = Math.imul(h2 ^ c, 0x85ebca6b);
    }
    return hex32(h1) + hex32(h2).slice(0, 4);
  }

  function hex32(v) { return ("00000000" + (v >>> 0).toString(16)).slice(-8); }

  function parseCheckboxCsv(csv, refToIndex) {
    var out = [];
    if (!csv) return out;
    var parts = String(csv).split(",");
    for (var p of parts) {
      var token = String(p).trim();
      if (!token) continue;
      var idx = parseInt(token, 10);
      if (isNaN(idx)) idx = refToIndex(token);
      if (idx >= 0 && out.indexOf(idx) === -1) out.push(idx);
    }
    return out;
  }

  function moveRowIndex(rows, id, delta) {
    var i = rows.findIndex(function (r) { return r.id === id; });
    var j = i + delta;
    if (i < 0 || j < 0 || j >= rows.length) return rows;
    var next = rows.slice();
    var tmp = next[i];
    next[i] = next[j];
    next[j] = tmp;
    return next;
  }

  // heightAt(n) 单调不减；返回能放进 maxHeight 的最大前缀长度（至少 1）。
  function largestFittingPrefix(count, heightAt, maxHeight) {
    if (!(count > 0)) return 0;
    var lo = 1, hi = count, best = 1;
    while (lo <= hi) {
      var mid = (lo + hi) >> 1;
      if (heightAt(mid) <= maxHeight) { best = mid; lo = mid + 1; }
      else hi = mid - 1;
    }
    return best;
  }

  function nearestPadNumber(entries, pos) {
    if (!entries || !pos) return "";
    var best = Infinity, num = "";
    for (var e of entries) {
      var d = Math.hypot(e[1] - pos[0], e[2] - pos[1]);
      if (d < best) { best = d; num = e[0]; }
    }
    return num;
  }

  root.IBOM = root.IBOM || {};
  root.IBOM.pure = {
    bomStructureKey: bomStructureKey,
    parseCheckboxList: parseCheckboxList,
    parseLookupField: parseLookupField,
    applyCheckboxRefs: applyCheckboxRefs,
    escapeHtml: escapeHtml,
    highlightKeyword: highlightKeyword,
    matchesRef: matchesRef,
    checkboxState: checkboxState,
    isPlatedThroughPad: isPlatedThroughPad,
    mountTypeForRefs: mountTypeForRefs,
    findPrefixIndex: findPrefixIndex,
    computeVirtualWindow: computeVirtualWindow,
    createUnits: createUnits,
    prepareUnits: prepareUnits,
    inferUnit: inferUnit,
    parseValue: parseValue,
    valueCompare: valueCompare,
    rgbToHsv: rgbToHsv,
    hsvToRgb: hsvToRgb,
    hexByte: hexByte,
    colorClamp: colorClamp,
    parseColorLiteral: parseColorLiteral,
    colorToCss: colorToCss,
    formatColorLabel: formatColorLabel,
    deg2rad: deg2rad,
    rotateVector: rotateVector,
    modulo: modulo,
    pointWithinDistanceToSegment: pointWithinDistanceToSegment,
    pointWithinDistanceToArc: pointWithinDistanceToArc,
    pointWithinFootprintBbox: pointWithinFootprintBbox,
    footprintBBoxBounds: footprintBBoxBounds,
    clampColumnWidths: clampColumnWidths,
    preferredColumnWidths: preferredColumnWidths,
    fallbackHash: fallbackHash,
    parseCheckboxCsv: parseCheckboxCsv,
    moveRowIndex: moveRowIndex,
    largestFittingPrefix: largestFittingPrefix,
    nearestPadNumber: nearestPadNumber
  };
})(typeof globalThis !== "undefined" ? globalThis : this);
