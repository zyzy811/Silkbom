/* window.IBOM.render：PCB Canvas 绘制与命中；对外 API 在尾部 return，其余闭包私有。 */
window.IBOM.render = (function () {

var emptyContext2d = document.createElement("canvas").getContext("2d");

// pad 三分类的伪网络键：有效网络名 / 无网络但有铜 / 无铜孔（null）。
// 用唯一字符串而非空串，避免与真实网络名或 falsy 值混淆。
var NO_NET_COPPER = "__NO_NET_COPPER__";
// 铜环 vs 钻孔包络的相对容差：只有"明显大于"才算有铜，微小浮点差按无铜孔处理。
var COPPER_EPS_REL = 1e-6;

// 字形路径缓存：仅 tilt=0 且等比缩放时可复用单位字形路径；斜体/非等比退回
// 逐点绘制。每段独立 Path2D 以保持逐段 stroke 的 join 行为。
var glyphPathCache = new Map();

// 100px 参考字号下的文字宽度比：BOM 中心标签每次高亮/整面重绘都要量
// 全部 footprint 的位号与规格，按 (字体, 文本) 缓存可省掉重复 measureText。
var textWidthRatioCache = new Map();

function getCachedGlyphPaths(ch) {
  var cached = glyphPathCache.get(ch);
  if (cached !== undefined) return cached;
  var glyph = IBOM.data.glyph(ch);
  var paths = [];
  for (var line of glyph.l) {
    var path = new Path2D();
    path.moveTo(line[0][0], line[0][1]);
    for (var k = 1; k < line.length; k++) {
      path.lineTo(line[k][0], line[k][1]);
    }
    paths.push(path);
  }
  glyphPathCache.set(ch, paths);
  return paths;
}

function deg2rad(deg) {
  return IBOM.pure.deg2rad(deg);
}

function calcFontPoint(linepoint, text, offsetx, offsety, tilt) {
  var point = [
    linepoint[0] * text.width + offsetx,
    linepoint[1] * text.height + offsety
  ];
  // This approximates pcbnew behavior with how text tilts depending on horizontal justification
  point[0] -= (linepoint[1] + 0.5 * (1 + text.justify[0])) * text.height * tilt;
  return point;
}

function drawText(ctx, text, color) {
  // 丝印/装配图元由各自的层开关控制；"位号"开关改控 BOM 中心标签，
  // 不再拦截 drawing 里的 ref 文字（真实板上印字）。val 图元沿用旧开关。
  if ("val" in text && !IBOM.state.settings.renderValues) return;
  ctx.save();
  ctx.fillStyle = color;
  ctx.strokeStyle = color;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  if ("svgpath" in text) {
    // svgpath 与 polygons 共用 getPolygonsPath 的 path2d 缓存；每帧重建
    // Path2D 会反复解析字符串（官方丝印文字、BRD 弧都走这里）。
    if ("thickness" in text) {
      ctx.lineWidth = text.thickness;
      ctx.stroke(getPolygonsPath(text));
    } else if ("fillrule" in text) {
      ctx.fill(getPolygonsPath(text), text.fillrule);
    }
    ctx.restore();
    return;
  }
  ctx.lineWidth = text.thickness;
  if ("polygons" in text) {
    ctx.fill(getPolygonsPath(text));
    ctx.restore();
    return;
  }
  ctx.translate(...text.pos);
  ctx.translate(text.thickness * 0.5, 0);
  var angle = -text.angle;
  if (text.attr.includes("mirrored")) {
    ctx.scale(-1, 1);
    angle = -angle;
  }
  var tilt = 0;
  if (text.attr.includes("italic")) {
    tilt = 0.125;
  }
  var interline = text.height * 1.5 + text.thickness;
  var txt = text.text.split("\n");
  // 上划线首字符斜体补偿状态：逐次 drawText 独立，避免跨文字/跨调用泄漏
  // （全局化会让渲染依赖上一个文字的结尾状态，破坏幂等）。
  var lastHadOverbar = false;
  // KiCad ignores last empty line.
  if (txt[txt.length - 1] == '') txt.pop();
  ctx.rotate(deg2rad(angle));
  var offsety = (1 - text.justify[1]) / 2 * text.height; // One line offset
  offsety -= (txt.length - 1) * (text.justify[1] + 1) / 2 * interline; // Multiline offset
  for (var i in txt) {
    var lineWidth = text.thickness + interline / 2 * tilt;
    for (var j = 0; j < txt[i].length; j++) {
      if (txt[i][j] == '\t') {
        var fourSpaces = 4 * IBOM.data.glyph(' ').w * text.width;
        lineWidth += fourSpaces - lineWidth % fourSpaces;
      } else {
        if (txt[i][j] == '~') {
          j++;
          if (j == txt[i].length)
            break;
        }
        lineWidth += IBOM.data.glyph(txt[i][j]).w * text.width;
      }
    }
    var offsetx = -lineWidth * (text.justify[0] + 1) / 2;
    var inOverbar = false;
    for (var j = 0; j < txt[i].length; j++) {
      if (config.kicad_text_formatting) {
        if (txt[i][j] == '\t') {
          var fourSpaces = 4 * IBOM.data.glyph(' ').w * text.width;
          offsetx += fourSpaces - offsetx % fourSpaces;
          continue;
        } else if (txt[i][j] == '~') {
          j++;
          if (j == txt[i].length)
            break;
          if (txt[i][j] != '~') {
            inOverbar = !inOverbar;
          }
        }
      }
      var glyph = IBOM.data.glyph(txt[i][j]);
      if (inOverbar) {
        var overbarStart = [offsetx, -text.height * 1.4 + offsety];
        var overbarEnd = [offsetx + text.width * glyph.w, overbarStart[1]];

        if (!lastHadOverbar) {
          overbarStart[0] += text.height * 1.4 * tilt;
          lastHadOverbar = true;
        }
        ctx.beginPath();
        ctx.moveTo(...overbarStart);
        ctx.lineTo(...overbarEnd);
        ctx.stroke();
      } else {
        lastHadOverbar = false;
      }
      // tilt=0 且等比时走缓存路径；scale 会缩放 lineWidth，stroke 前除以
      // 缩放系数补偿。斜体/非等比无法单值补偿，退回逐点绘制。
      if (tilt === 0 && text.width === text.height) {
        ctx.translate(offsetx, offsety);
        ctx.scale(text.width, text.height);
        ctx.lineWidth = text.thickness / text.width;
        var cachedPaths = getCachedGlyphPaths(txt[i][j]);
        for (var cp of cachedPaths) {
          ctx.stroke(cp);
        }
        ctx.lineWidth = text.thickness;
        ctx.scale(1 / text.width, 1 / text.height);
        ctx.translate(-offsetx, -offsety);
      } else {
        for (var line of glyph.l) {
          ctx.beginPath();
          ctx.moveTo(...calcFontPoint(line[0], text, offsetx, offsety, tilt));
          for (var k = 1; k < line.length; k++) {
            ctx.lineTo(...calcFontPoint(line[k], text, offsetx, offsety, tilt));
          }
          ctx.stroke();
        }
      }
      offsetx += glyph.w * text.width;
    }
    offsety += interline;
  }
  ctx.restore();
}

function drawedge(ctx, scalefactor, edge, color) {
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  // BRD x01 弧序列化为 type:"svgpath" + thickness（不是 width）；
  // 官方文字 svgpath 走 drawText，不会到这里。lineWidth 必须是有效数。
  var width = edge.width !== undefined ? edge.width : edge.thickness;
  ctx.lineWidth = Math.max(1 / scalefactor, width);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  if ("svgpath" in edge) {
    ctx.stroke(getPolygonsPath(edge));
  } else {
    ctx.beginPath();
    if (edge.type == "segment") {
      ctx.moveTo(...edge.start);
      ctx.lineTo(...edge.end);
    }
    if (edge.type == "rect") {
      ctx.moveTo(...edge.start);
      ctx.lineTo(edge.start[0], edge.end[1]);
      ctx.lineTo(...edge.end);
      ctx.lineTo(edge.end[0], edge.start[1]);
      ctx.lineTo(...edge.start);
    }
    if (edge.type == "arc") {
      ctx.arc(
        ...edge.start,
        edge.radius,
        deg2rad(edge.startangle),
        deg2rad(edge.endangle));
    }
    if (edge.type == "circle") {
      ctx.arc(
        ...edge.start,
        edge.radius,
        0, 2 * Math.PI);
      ctx.closePath();
    }
    if (edge.type == "curve") {
      ctx.moveTo(...edge.start);
      ctx.bezierCurveTo(...edge.cpa, ...edge.cpb, ...edge.end);
    }
    if("filled" in edge && edge.filled)
      ctx.fill();
    else
      ctx.stroke();
  }
}

function getChamferedRectPath(size, radius, chamfpos, chamfratio) {
  // chamfpos is a bitmask, left = 1, right = 2, bottom left = 4, bottom right = 8
  var path = new Path2D();
  var width = size[0];
  var height = size[1];
  var x = width * -0.5;
  var y = height * -0.5;
  var chamfOffset = Math.min(width, height) * chamfratio;
  path.moveTo(x, 0);
  if (chamfpos & 4) {
    path.lineTo(x, y + height - chamfOffset);
    path.lineTo(x + chamfOffset, y + height);
    path.lineTo(0, y + height);
  } else {
    path.arcTo(x, y + height, x + width, y + height, radius);
  }
  if (chamfpos & 8) {
    path.lineTo(x + width - chamfOffset, y + height);
    path.lineTo(x + width, y + height - chamfOffset);
    path.lineTo(x + width, 0);
  } else {
    path.arcTo(x + width, y + height, x + width, y, radius);
  }
  if (chamfpos & 2) {
    path.lineTo(x + width, y + chamfOffset);
    path.lineTo(x + width - chamfOffset, y);
    path.lineTo(0, y);
  } else {
    path.arcTo(x + width, y, x, y, radius);
  }
  if (chamfpos & 1) {
    path.lineTo(x + chamfOffset, y);
    path.lineTo(x, y + chamfOffset);
    path.lineTo(x, 0);
  } else {
    path.arcTo(x, y, x, y + height, radius);
  }
  path.closePath();
  return path;
}

function getOblongPath(size) {
  return getChamferedRectPath(size, Math.min(size[0], size[1]) / 2, 0, 0);
}

function getPolygonsPath(shape) {
  if (shape.path2d) {
    return shape.path2d;
  }
  if ("svgpath" in shape) {
    shape.path2d = new Path2D(shape.svgpath);
  } else if (Array.isArray(shape.polygons)) {
    var path = new Path2D();
    for (var polygon of shape.polygons) {
      path.moveTo(...polygon[0]);
      for (var i = 1; i < polygon.length; i++) {
        path.lineTo(...polygon[i]);
      }
      path.closePath();
    }
    shape.path2d = path;
  } else {
    // Defensive: a "custom" shape with neither svgpath nor polygons (e.g. an
    // unrecovered BRD FLASH outline) has nothing to draw. Return an empty
    // path instead of iterating undefined, which aborts the whole page.
    shape.path2d = new Path2D();
  }
  return shape.path2d;
}

function drawPolygonShape(ctx, scalefactor, shape, color) {
  ctx.save();
  if (!("svgpath" in shape)) {
    ctx.translate(...shape.pos);
    ctx.rotate(deg2rad(-shape.angle));
  }
  if("filled" in shape && !shape.filled) {
    ctx.strokeStyle = color;
    ctx.lineWidth = Math.max(1 / scalefactor, shape.width);
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.stroke(getPolygonsPath(shape));
  } else {
    ctx.fillStyle = color;
    ctx.fill(getPolygonsPath(shape));
  }
  ctx.restore();
}

// 图元分类：edge/polygon 归图形，BRD text 与无 type 的 svgpath 归文字；供各层开关过滤。
function isTextDrawing(drawing) {
  return !["segment", "arc", "circle", "curve", "rect", "svgpath", "polygon"].includes(drawing.type);
}
function isPolygonDrawing(drawing) { return drawing.type === "polygon"; }
function isEdgeDrawing(drawing) { return !isTextDrawing(drawing) && !isPolygonDrawing(drawing); }

// 统一的图元分发：segment/arc/circle/curve/rect/svgpath→drawedge（edgeColor），
// polygon→drawPolygonShape（polygonColor），其余（含官方无 type 的文字 svgpath）
// →drawText（textColor）。BRD x01 弧在 mapper 里输出为 type:"svgpath"，
// 必须走 edgeColor，否则会被误当文字画成 textColor（"弧蓝、直线黄"）。
function drawDrawingWithColors(ctx, scalefactor, drawing, edgeColor, polygonColor, textColor) {
  if (["segment", "arc", "circle", "curve", "rect", "svgpath"].includes(drawing.type)) {
    drawedge(ctx, scalefactor, drawing, edgeColor);
  } else if (drawing.type == "polygon") {
    drawPolygonShape(ctx, scalefactor, drawing, polygonColor);
  } else {
    drawText(ctx, drawing, textColor);
  }
}

function drawDrawing(ctx, scalefactor, drawing, color) {
  drawDrawingWithColors(ctx, scalefactor, drawing, color, color, color);
}

function getCirclePath(radius) {
  var path = new Path2D();
  path.arc(0, 0, radius, 0, 2 * Math.PI);
  path.closePath();
  return path;
}

function getCachedPadPath(pad) {
  if (!pad.path2d) {
    if (pad.shape == "rect") {
      pad.path2d = new Path2D();
      pad.path2d.rect(...pad.size.map(c => -c * 0.5), ...pad.size);
    } else if (pad.shape == "oval") {
      pad.path2d = getOblongPath(pad.size);
    } else if (pad.shape == "circle") {
      pad.path2d = getCirclePath(pad.size[0] / 2);
    } else if (pad.shape == "roundrect") {
      pad.path2d = getChamferedRectPath(pad.size, pad.radius, 0, 0);
    } else if (pad.shape == "chamfrect") {
      pad.path2d = getChamferedRectPath(pad.size, pad.radius, pad.chamfpos, pad.chamfratio)
    } else if (pad.shape == "custom") {
      pad.path2d = getPolygonsPath(pad);
    }
  }
  return pad.path2d;
}

function drawPad(ctx, pad, color, outline) {
  ctx.save();
  ctx.translate(...pad.pos);
  ctx.rotate(-deg2rad(pad.angle));
  if (pad.offset) {
    ctx.translate(...pad.offset);
  }
  ctx.fillStyle = color;
  ctx.strokeStyle = color;
  var path = getCachedPadPath(pad);
  if (outline) {
    ctx.stroke(path);
  } else {
    ctx.fill(path);
  }
  ctx.restore();
}

function drawPadHole(ctx, pad, padHoleColor, edgeColor, edgeWidth) {
  if (pad.type != "th") return;
  ctx.save();
  ctx.translate(...pad.pos);
  ctx.rotate(-deg2rad(pad.angle));
  ctx.fillStyle = padHoleColor;
  // Hole outlines are fixed per pad (drillsize never changes at runtime);
  // cache the Path2D like `pad.path2d` so redraws don't rebuild hundreds of
  // circle/oblong paths every frame.
  if (!pad.holePath2d) {
    if (pad.drillshape == "oblong") {
      pad.holePath2d = getOblongPath(pad.drillsize);
    } else if (pad.drillshape == "rect") {
      pad.holePath2d = getChamferedRectPath(pad.drillsize, 0, 0, 0);
    } else {
      pad.holePath2d = getCirclePath(pad.drillsize[0] / 2);
    }
  }
  ctx.fill(pad.holePath2d);
  // 机械孔落在画布背景上时，单靠填充色与背景对比太弱；描一圈 1px 细边。
  // 填充保持不变，孔在焊盘内的对比不受影响。
  if (edgeColor && edgeWidth > 0) {
    ctx.strokeStyle = edgeColor;
    ctx.lineWidth = edgeWidth;
    ctx.stroke(pad.holePath2d);
  }
  ctx.restore();
}

function clipBoard(ctx) {
  var bc = IBOM.data.boardClip();
  if (bc) {
    ctx.clip(getPolygonsPath(bc), "evenodd");
  }
}

function drawFootprint(ctx, layer, scalefactor, footprint, colors, highlight, outline, state) {
  if (highlight && footprint.layer == layer && state) {
    // 状态编码用形状冗余，不只靠颜色：选中=淡填充+粗轮廓+四角柄；
    // 勾选=绿色淡填充+虚线；叠加=两者通道并存但去紫。
    // 勾选角标在缩小视图里会糊成一片绿色碎块，已移除，靠绿色填充即可辨识。
    var isSelected = state === "selected" || state === "both";
    var isMarked = state === "marked" || state === "both";
    var ink = isSelected ? colors.pad : colors.marked;
    var bb = footprint.bbox;
    var w = bb.size[0];
    var h = bb.size[1];
    ctx.save();
    ctx.translate(...bb.pos);
    ctx.rotate(deg2rad(-bb.angle));
    ctx.translate(...bb.relpos);
    ctx.globalAlpha = isSelected ? 0.12 : 0.10;
    ctx.fillStyle = ink;
    ctx.fillRect(0, 0, w, h);
    ctx.globalAlpha = 1;
    ctx.strokeStyle = ink;
    ctx.lineWidth = (isSelected ? 5 : 3) / scalefactor;
    if (isMarked) ctx.setLineDash([6 / scalefactor, 4 / scalefactor]);
    ctx.strokeRect(0, 0, w, h);
    ctx.setLineDash([]);
    if (isSelected) {
      var s = 9 / scalefactor;
      ctx.fillStyle = ink;
      ctx.fillRect(-s / 2, -s / 2, s, s);
      ctx.fillRect(w - s / 2, -s / 2, s, s);
      ctx.fillRect(-s / 2, h - s / 2, s, s);
      ctx.fillRect(w - s / 2, h - s / 2, s, s);
    }
    ctx.restore();
  }
  ctx.save();
  clipBoard(ctx);
  // DNP 元件用独立令牌：默认跟随焊盘色，但可在显示层单独调色。
  var inkColor = outline ? colors.dnpOutline : colors.pad;
  for (var drawing of footprint.drawings) {
    if (drawing.layer == layer) {
      drawDrawing(ctx, scalefactor, drawing.drawing, inkColor);
    }
  }
  ctx.lineWidth = (outline ? 1 : 3) / scalefactor;
  if (IBOM.state.settings.renderPads) {
    for (var pad of footprint.pads) {
      if (pad.layers.includes(layer)) {
        var padColor = outline ? colors.dnpOutline
          : (highlight ? colors.pad : IBOM.state.settings.netColors[pad.net] || colors.pad);
        drawPad(ctx, pad, padColor, outline);
        if (pad.pin1 &&
          (IBOM.state.settings.highlightpin1 == "all" ||
            IBOM.state.settings.highlightpin1 == "selected" && highlight)) {
          drawPad(ctx, pad, colors.outline, true);
        }
      }
    }
    for (var pad of footprint.pads) {
      drawPadHole(ctx, pad, colors.padHole, colors.padHoleEdge, 1 / scalefactor);
    }
  }
  ctx.restore();
}

/* BOM 中心标签：位号/规格取自 BOM，不属丝印；锚在热区中心、始终水平。
 * 按热区 fit 后在设备像素坐标写字，字号=h*scale，避免小字号被浏览器判 0。
 */
var BOM_LABEL_LINE_GAP = 1.05;

function drawBomLabel(ctx, footprint, colors, fontFamily) {
  if (!footprint.ref && !footprint.value) return;
  var showRef = IBOM.state.settings.renderReferences;
  var showValue = IBOM.state.settings.renderValues;
  if (!showRef && !showValue) return;
  var lines = [];
  var settings = IBOM.state.settings;
  if (showRef && footprint.ref) lines.push([footprint.ref, colors.ref, settings.labelRatioRef]);
  if (showValue && footprint.value) lines.push([footprint.value, colors.value, settings.labelRatioValue]);
  if (!lines.length) return;
  drawFittedLines(ctx, footprint, lines, fontFamily, IBOM.state.settings.textStroke !== false);
}

// 在元件热区内按可用宽高自适应绘制 1~2 行文字。BOM 中心标签与
// “装配位号”回退共用同一排版，避免两条链路出现不同字号/旋转行为。
function drawFittedLines(ctx, footprint, lines, fontFamily, haloEnabled) {
  var bb = footprint.bbox;
  if (!bb || !bb.size || bb.size[0] <= 0 || bb.size[1] <= 0) return;
  var half = [bb.relpos[0] + bb.size[0] / 2, bb.relpos[1] + bb.size[1] / 2];
  var centerOffset = rotateVector(half, -bb.angle);

  ctx.save();
  ctx.translate(bb.pos[0] + centerOffset[0], bb.pos[1] + centerOffset[1]);
  // 读回变换矩阵：模长 = 设备像素 / 板单位，e/f = 锚点设备坐标。
  // 用它直接构造纯缩放矩阵，一次抵消板旋转、器件旋转和背面镜像，
  // 文字因此始终水平正向；热区宽高取屏幕旋转后的轴对齐包围盒。
  var m = ctx.getTransform();
  var scale = Math.hypot(m.a, m.b);
  if (!(scale > 0)) { ctx.restore(); return; }
  var rad = deg2rad(bb.angle + IBOM.state.settings.boardRotation);
  var availW = Math.abs(bb.size[0] * Math.cos(rad)) + Math.abs(bb.size[1] * Math.sin(rad));
  var availH = Math.abs(bb.size[0] * Math.sin(rad)) + Math.abs(bb.size[1] * Math.cos(rad));

  // Canvas 对极小 font-size 会量化（实测 0.01~0.019px 宽度恒定），
  // 因此在 100px 参考字号下量一次宽高比，再线性缩放到热区尺寸。
  ctx.font = "100px " + fontFamily;
  var lineFactor = 1 + (lines.length - 1) * BOM_LABEL_LINE_GAP;
  var prepared = [];
  for (var i = 0; i < lines.length; i++) {
    var maxRatio = lines[i][2];
    var textKey = fontFamily + "\0" + lines[i][0];
    var ratio = textWidthRatioCache.get(textKey);
    if (ratio === undefined) {
      ratio = ctx.measureText(lines[i][0]).width / 100;
      textWidthRatioCache.set(textKey, ratio);
    }
    if (!(ratio > 0)) continue;
    var hi = Math.min(availH * maxRatio / lineFactor, availW * 0.35);
    if (hi * ratio > availW * maxRatio) hi = availW * maxRatio / ratio;
    prepared.push({ text: lines[i][0], color: lines[i][1], h: hi });
  }
  if (!prepared.length) { ctx.restore(); return; }
  var maxH = 0, minH = Infinity;
  for (var k = 0; k < prepared.length; k++) {
    maxH = Math.max(maxH, prepared[k].h);
    minH = Math.min(minH, prepared[k].h);
  }
  // 行距以较小字号为基准，并保证两行字形框不重叠。
  var slot = Math.max(minH * BOM_LABEL_LINE_GAP,
    (maxH + minH) / 2 + minH * (BOM_LABEL_LINE_GAP - 1));

  // Chromium 在变换前把 <0.01px 字号判为 0，故直接在设备像素坐标写字
  // （字号 = h*scale，行偏移同样乘 scale）。
  ctx.setTransform(1, 0, 0, 1, m.e, m.f);
  // 透明度并入颜色值（CSS 可含 alpha），不另设全局透明度。
  ctx.globalAlpha = 1;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  // halo 描边：位号常叠在铜皮/走线上，直接用文字色对比只有 1.0~1.2:1。
  // 用画布底色先描一圈再把铜色「挖空」，任意背景下都能读。EDA 通用做法。
  // 仅 BOM 文字标签（位号/规格）由开关传入；装配位号与引脚号不描边。
  var strokeText = haloEnabled !== false;
  if (strokeText) {
    ctx.strokeStyle = themeColor('--pcb-surface') || '#eef2f1';
    ctx.lineJoin = "round";
    ctx.lineWidth = 2.5;
  }
  for (var j = 0; j < prepared.length; j++) {
    var line = prepared[j];
    var y = (j - (prepared.length - 1) / 2) * slot * scale;
    ctx.font = (line.h * scale) + "px " + fontFamily;
    if (strokeText) ctx.strokeText(line.text, 0, y);
    ctx.fillStyle = line.color;
    ctx.fillText(line.text, 0, y);
  }
  ctx.restore();
}

function drawBomLabels(canvas, layer) {
  var settings = IBOM.state.settings;
  if (!settings.renderReferences && !settings.renderValues) return;
  var colors = {
    ref: themeColor('--pcb-ref') || '#2b5d8a',
    value: themeColor('--pcb-value') || '#9a5b12'
  };
  var fontFamily = themeColor('--font-ui') || 'sans-serif';
  var ctx = canvas.getContext("2d");
  for (var i = 0; i < pcbdata.footprints.length; i++) {
    var fp = pcbdata.footprints[i];
    if (fp.layer && fp.layer !== layer) continue;
    drawBomLabel(ctx, fp, colors, fontFamily);
  }
}

// official exportJson 链路不投影 ASSEMBLY 文字，只有 BRD 直通链路有真实
// 装配位号图元。这里在该链路缺文字时，用 footprint.ref 在元件热区内补画，
// 让“装配位号”开关在两条数据链路上都真正可用；已有文字图元时不重复绘制。
function drawFabricationRefs(canvas, layer) {
  var settings = IBOM.state.settings;
  if (!settings.renderFabricationText) return;
  var drawings = IBOM.data.drawingsOn("fabrication", layer);
  for (var d of drawings) {
    if (isTextDrawing(d)) return;
  }
  var color = themeColor('--pcb-fab-text') || '#907651';
  var fontFamily = themeColor('--font-ui') || 'sans-serif';
  var ctx = canvas.getContext("2d");
  for (var i = 0; i < pcbdata.footprints.length; i++) {
    var fp = pcbdata.footprints[i];
    if (fp.layer && fp.layer !== layer) continue;
    if (!fp.ref) continue;
    // 装配位号是工艺图元，不套用 BOM 文字标签的 halo。
    drawFittedLines(ctx, fp, [[fp.ref, color, settings.labelRatioRef]], fontFamily, false);
  }
}

/**
 * BRD-only 旁路数据：焊盘中心引脚编号。`padnumbers` 由模板占位符注入，
 * official render 链为 null —— 不往 PcbData 加键，保持上游 schema 严格。
 * 画在封装/网络高亮之后、BOM 标签之下；位置用 board→device 变换手算，文字始终水平正向。
 */
// 每个 footprint 的标签布局只算一次，缓存在对象上（与 pad.path2d / 字形
// 缓存同一思路）：重绘时只做矩阵乘法与 fillText，不重复索引焊盘、不重复
// 解析坐标字符串。按 layer 分桶，避免正反面的焊盘集合相互污染。
function padNumberLayout(fp, layer) {
  if (!padnumbers || !fp.ref) return null;
  if (!fp._padNumberLayout) fp._padNumberLayout = Object.create(null);
  var key = layer || "";
  if (fp._padNumberLayout[key]) return fp._padNumberLayout[key];
  var entries = padnumbers[fp.ref];
  if (!entries || !entries.length) {
    fp._padNumberLayout[key] = [];
    return [];
  }
  // 按坐标索引本面焊盘，用短边定字号；通孔 F/B 两份同坐标、尺寸相同。
  var byPos = Object.create(null);
  for (var k = 0; k < fp.pads.length; k++) {
    var p = fp.pads[k];
    if (layer && p.layers && p.layers.indexOf(layer) === -1) continue;
    byPos[p.pos[0].toFixed(4) + "," + p.pos[1].toFixed(4)] = p;
  }
  // 本面没有焊盘（SMD 元件只在装配面有焊盘）→ 不画幽灵编号。
  // 通孔件 mapper 会展开成 F/B 两份同坐标焊盘，两面都拿到完整编号。
  if (!Object.keys(byPos).length) {
    fp._padNumberLayout[key] = [];
    return [];
  }
  var layout = [];
  for (var j = 0; j < entries.length; j++) {
    var e = entries[j];
    var pad = byPos[e[1].toFixed(4) + "," + e[2].toFixed(4)];
    // 逐条核对坐标：只有本层确有同坐标焊盘才画。另一面的 SMD 焊盘、
    // NPTH 孔等在本层无焊盘的条目直接跳过，不再用 0.9 兜底制造幽灵编号。
    if (!pad || !pad.size || !(pad.size[0] > 0) || !(pad.size[1] > 0)) continue;
    layout.push({
      text: e[0],
      pos: [e[1], e[2]],
      h: Math.min(pad.size[0], pad.size[1]) * 0.42,
    });
  }
  fp._padNumberLayout[key] = layout;
  return layout;
}

function drawPadNumbers(canvas, layer) {
  var settings = IBOM.state.settings;
  if (!settings.renderPadNumbers || typeof padnumbers === "undefined" || !padnumbers) return;
  var color = themeColor("--pcb-pad-number") || "#2a1f45";
  var fontFamily = themeColor("--font-ui") || "sans-serif";
  var ctx = canvas.getContext("2d");
  var m = ctx.getTransform();
  var scale = Math.hypot(m.a, m.b);
  if (!(scale > 0)) return;
  // 引脚号基准字号为 0.42×焊盘短边；缓存只存基准，滑块比例无需失效缓存。
  var padRatioFactor = (settings.labelRatioPad || 0.4) / 0.4;
  // 只画 BOM 中的元件（排除 DNP/skipped），与 BOM 中心标签口径一致。
  var skipped = pcbdata.bom && pcbdata.bom._skippedSet;
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, m.e, m.f);
  ctx.globalAlpha = 1;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillStyle = color;
  for (var i = 0; i < pcbdata.footprints.length; i++) {
    if (skipped && skipped.has(i)) continue;
    var fp = pcbdata.footprints[i];
    // 不按 fp.layer 过滤：引脚编号跟着焊盘走。通孔件在 F/B 两面都有焊盘，
    // 两面都要显示（DIP 的 J2 底面也必须看到引脚号）；SMD 只在本面有焊盘，
    // 由 padNumberLayout 的本面焊盘检查自然排除，不会在背面画幽灵编号。
    var layout = padNumberLayout(fp, layer);
    if (!layout || !layout.length) continue;
    for (var j = 0; j < layout.length; j++) {
      var item = layout[j];
      ctx.font = (item.h * padRatioFactor * scale) + "px " + fontFamily;
      // ctx 原点已平移到 (m.e,m.f)，这里只传旋转缩放后的相对偏移。
      ctx.fillText(item.text,
        m.a * item.pos[0] + m.c * item.pos[1],
        m.b * item.pos[0] + m.d * item.pos[1]);
    }
  }
  ctx.restore();
}

function drawEdgeCuts(canvas, scalefactor) {
  var ctx = canvas.getContext("2d");
  var edgecolor = themeColor('--pcb-edge');
  ctx.save();
  var bc = IBOM.data.boardClip();
  if (bc) {
    // 有 board_clip 时描剪裁轮廓；线宽取最细 Edge.Cuts 并保底 1px，
    // 因为老板用粗边表示铺铜间距。
    var width = IBOM.data.edges().reduce((width, edge) =>
      ["segment", "arc", "circle", "curve", "rect", "polygon"].includes(edge.type)
        ? Math.min(width, edge.width || 0) : width, Infinity);
    ctx.lineWidth = Math.max(Number.isFinite(width) ? width : 0, 1 / scalefactor);
    ctx.strokeStyle = edgecolor;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.stroke(getPolygonsPath(bc));
    ctx.restore();
    return;
  }
  for (var edge of IBOM.data.edges()) {
    drawDrawing(ctx, scalefactor, edge, edgecolor);
  }
  ctx.restore();
}

function drawFootprints(canvas, layer, scalefactor, highlight) {
  var ctx = canvas.getContext("2d");
  ctx.lineWidth = 3 / scalefactor;
  // 基础色每帧取一次；每个封装按状态派生独立色组，避免旧实现里共享对象
  // 在遍历中被前一个封装的状态污染（选中后勾选的元件会串成选中色）。
  var base = {
    pad: themeColor('--pcb-pad'),
    padHole: themeColor('--pcb-hole'),
    padHoleEdge: themeColor('--pcb-hole-edge'),
    dnpOutline: themeColor('--pcb-dnp'),
    outline: themeColor('--pcb-pin1'),
    marked: themeColor('--pcb-marked'),
  };

  for (var i = 0; i < pcbdata.footprints.length; i++) {
    var fp = pcbdata.footprints[i];
    var outline = IBOM.state.settings.renderDnpOutline && pcbdata.bom._skippedSet.has(i);
    var h = IBOM.state.highlightedFootprints.has(i);
    var d = IBOM.state.markedFootprints.has(i);
    var colors = base;
    var state = null;
    if (highlight && h) {
      // 选中=珊瑚；勾选叠加时轮廓改中性虚线，不再叠出紫色。
      state = d ? "both" : "selected";
      colors = Object.assign({}, base, {
        pad: themeColor('--pcb-selected'),
        outline: themeColor('--pcb-pin1'),
      });
    } else if (highlight && d) {
      state = "marked";
      colors = Object.assign({}, base, {pad: base.marked, outline: base.marked});
    }
    if (h || d || !highlight) {
      drawFootprint(ctx, layer, scalefactor, fp, colors, highlight, outline, state);
    }
  }
}

// 丝印用 skipText/skipGraphics 两个总开关；装配层再把图形拆成线条/实心两类，
// 与抽屉里「装配线条」「装配实心图形」的显隐开关一一对应。
function drawBgLayer(layername, canvas, layer, scalefactor, edgeColor, polygonColor, textColor,
                     skipText, skipGraphics, skipEdges, skipPolygons) {
  var ctx = canvas.getContext("2d");
  ctx.save();
  if (layername === "silkscreen") {
    clipBoard(ctx);
  }
  for (var d of IBOM.data.drawingsOn(layername, layer)) {
    if (skipText && isTextDrawing(d)) continue;
    if (skipGraphics && !isTextDrawing(d)) continue;
    if (skipEdges && isEdgeDrawing(d)) continue;
    if (skipPolygons && isPolygonDrawing(d)) continue;
    drawDrawingWithColors(ctx, scalefactor, d, edgeColor, polygonColor, textColor);
  }
  ctx.restore();
}

function drawTracks(canvas, layer, defaultColor, highlight) {
  var ctx = canvas.getContext("2d");
  ctx.lineCap = "round";

  var hasHole = (track) => (
    'drillsize' in track &&
    track.start[0] == track.end[0] &&
    track.start[1] == track.end[1]);

  // 单遍扫描：普通走线/盖油过孔立即画，未盖油过孔留到同层最后画，
  // 保持原有绘制层级；hasHole 只算一次，tracksOn(layer) 不再被扫两遍。
  var vias = [];
  for (var track of IBOM.data.tracksOn(layer)) {
    if (highlight && IBOM.state.highlightedNet != track.net) continue;
    if (hasHole(track)) { vias.push(track); continue; }
    ctx.strokeStyle = highlight ? defaultColor : IBOM.state.settings.netColors[track.net] || defaultColor;
    ctx.lineWidth = track.width;
    ctx.beginPath();
    if ('radius' in track) {
      ctx.arc(...track.center, track.radius,
        deg2rad(track.startangle), deg2rad(track.endangle));
    } else if (track.start[0] == track.end[0] && track.start[1] == track.end[1]) {
      ctx.fillStyle = ctx.strokeStyle;
      ctx.arc(track.start[0], track.start[1], track.width / 2, 0, 2 * Math.PI);
      ctx.fill();
      continue;
    } else {
      ctx.moveTo(...track.start);
      ctx.lineTo(...track.end);
    }
    ctx.stroke();
  }
  var holeColor = themeColor('--pcb-via-hole');
  for (var via of vias) {
    ctx.fillStyle = highlight ? defaultColor : IBOM.state.settings.netColors[via.net] || defaultColor;
    ctx.beginPath();
    ctx.arc(via.start[0], via.start[1], via.width / 2, 0, 2 * Math.PI);
    ctx.fill();
    ctx.fillStyle = holeColor;
    ctx.beginPath();
    ctx.arc(via.start[0], via.start[1], via.drillsize / 2, 0, 2 * Math.PI);
    ctx.fill();
  }
}

function drawZones(canvas, layer, defaultColor, outlineColor, highlight) {
  var ctx = canvas.getContext("2d");
  ctx.lineJoin = "round";
  for (var zone of IBOM.data.zonesOn(layer)) {
    if (highlight && IBOM.state.highlightedNet != zone.net) continue;
    var netColor = IBOM.state.settings.netColors[zone.net];
    // 填充是低 alpha 的铜皮令牌，描边是实色铜/高亮色；两者不能共用同一值，
    // 否则半透明填充会把边界一起淡掉，密集铜皮区看不出轮廓。
    ctx.fillStyle = highlight || !netColor ? defaultColor : netColor;
    ctx.strokeStyle = highlight || !netColor ? outlineColor : netColor;
    if (!zone.path2d) {
      zone.path2d = getPolygonsPath(zone);
    }
    ctx.fill(zone.path2d, zone.fillrule || "nonzero");
    if (zone.width > 0) {
      ctx.lineWidth = zone.width;
      ctx.stroke(zone.path2d);
    }
  }
}

function clearCanvas(canvas, color = null) {
  var ctx = canvas.getContext("2d");
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  if (color) {
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  } else {
    if (!window.matchMedia("print").matches)
      ctx.clearRect(0, 0, canvas.width, canvas.height);
  }
  ctx.restore();
}

function drawNets(canvas, layer, highlight, scalefactor) {
  var ctx = canvas.getContext("2d");
  ctx.save();
  clipBoard(ctx);
  var net = IBOM.state.highlightedNet;
  var noNetCopper = (net === NO_NET_COPPER);
  // 伪网络组只代表"无网络铜焊盘"，没有走线/铜皮可高亮；真实网络保持原样。
  if (!highlight || !noNetCopper) {
    if (IBOM.state.settings.renderZones) {
      var zoneColor = themeColor(highlight ? '--pcb-zone-hi' : '--pcb-zone');
      var zoneOutline = themeColor(highlight ? '--pcb-track-hi' : '--pcb-copper');
      drawZones(canvas, layer, zoneColor, zoneOutline, highlight);
    }
    if (IBOM.state.settings.renderTracks) {
      var trackColor = themeColor(highlight ? '--pcb-track-hi' : '--pcb-copper');
      drawTracks(canvas, layer, trackColor, highlight);
    }
  }
  if (highlight && IBOM.state.settings.renderPads) {
    var padColor = themeColor('--pcb-pad-hi');
    var padHoleColor = themeColor('--pcb-hole');
    var padHoleEdge = themeColor('--pcb-hole-edge');
    for (var footprint of pcbdata.footprints) {
      // draw pads：用三分类键匹配，NPTH（null）永不进入高亮 pad 集合。
      var padDrawn = false;
      for (var pad of footprint.pads) {
        if (netKeyForPad(pad) !== net) continue;
        if (pad.layers.includes(layer)) {
          drawPad(ctx, pad, padColor, false);
          padDrawn = true;
        }
      }
      if (padDrawn) {
        // redraw all pad holes because some pads may overlap
        for (var pad of footprint.pads) {
          drawPadHole(ctx, pad, padHoleColor, padHoleEdge, 1 / scalefactor);
        }
      }
    }
  }
  ctx.restore();
}

function drawHighlightsOnLayer(canvasdict, clear = true) {
  if (clear) {
    clearCanvas(canvasdict.highlight);
  }
  if (IBOM.state.markedFootprints.size > 0 || IBOM.state.highlightedFootprints.size > 0) {
    drawFootprints(canvasdict.highlight, canvasdict.layer,
      canvasdict.transform.s * canvasdict.transform.zoom, true);
  }
  if (isHighlightGroup(IBOM.state.highlightedNet)) {
    drawNets(canvasdict.highlight, canvasdict.layer, true,
      canvasdict.transform.s * canvasdict.transform.zoom);
  }
  // 引脚号画在高亮之后、BOM 文字之前：不会被封装框/网络高亮填充盖住，
  // 又仍位于位号/规格下方。不加 surface halo：对比目标始终是焊盘/钻孔。
  drawPadNumbers(canvasdict.highlight, canvasdict.layer);
  // BOM 标签画在最后的 highlight canvas 上，不被其他层遮挡；随高亮重绘刷新。
  drawBomLabels(canvasdict.highlight, canvasdict.layer);
}

// 画布堆叠（下→上）与上游 v2.12 一致：bg(铜/焊盘/板框) < fab < silk < highlight。
// 上游 HTML 显式 z-index 0/1/2/3；本地 fork 用 DOM 顺序 + position:absolute 达到
// 同一结果。焊盘留在最底是刻意选择：真实 PCB 的丝印油墨印在阻焊层之上，装配视图
// 也必须先看到位号/丝印框；选中/高亮的焊盘和网络另画在 highlight 顶层，仍会盖过
// 丝印，交互信息不会被埋。不要为了"焊盘压住丝印"改动 canvas 顺序。
function drawBackground(canvasdict, clear = true) {
  if (clear) {
    clearCanvas(canvasdict.bg);
    clearCanvas(canvasdict.fab);
    clearCanvas(canvasdict.silk);
  }

  drawNets(canvasdict.bg, canvasdict.layer, false,
    canvasdict.transform.s * canvasdict.transform.zoom);
  drawFootprints(canvasdict.bg, canvasdict.layer,
    canvasdict.transform.s * canvasdict.transform.zoom, false);

  drawEdgeCuts(canvasdict.bg, canvasdict.transform.s * canvasdict.transform.zoom);

  var edgeColor = themeColor('--pcb-silk-edge');
  var polygonColor = themeColor('--pcb-silk-polygon');
  var textColor = themeColor('--pcb-silk-text');
  if (IBOM.state.settings.renderSilkscreen) {
    drawBgLayer(
      "silkscreen", canvasdict.silk, canvasdict.layer,
      canvasdict.transform.s * canvasdict.transform.zoom,
      edgeColor, polygonColor, textColor,
      !IBOM.state.settings.renderSilkText,
      !IBOM.state.settings.renderSilkGraphics);
  }
  edgeColor = themeColor('--pcb-fab-edge');
  polygonColor = themeColor('--pcb-fab-polygon');
  textColor = themeColor('--pcb-fab-text');
  if (IBOM.state.settings.renderFabrication) {
    drawBgLayer(
      "fabrication", canvasdict.fab, canvasdict.layer,
      canvasdict.transform.s * canvasdict.transform.zoom,
      edgeColor, polygonColor, textColor,
      !IBOM.state.settings.renderFabricationText, false,
      !IBOM.state.settings.renderFabricationEdge,
      !IBOM.state.settings.renderFabricationGraphics);
    drawFabricationRefs(canvasdict.fab, canvasdict.layer);
  }
}

function prepareCanvas(canvas, flip, transform) {
  var ctx = canvas.getContext("2d");
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.scale(transform.zoom, transform.zoom);
  ctx.translate(transform.panx, transform.pany);
  if (flip) {
    ctx.scale(-1, 1);
  }
  ctx.translate(transform.x, transform.y);
  ctx.rotate(deg2rad(IBOM.state.settings.boardRotation + (flip && IBOM.state.settings.offsetBackRotation ? - 180 : 0)));
  ctx.scale(transform.s, transform.s);
}

function prepareLayer(canvasdict) {
  var flip = (canvasdict.layer === "B");
  for (var c of ["bg", "fab", "silk", "highlight"]) {
    prepareCanvas(canvasdict[c], flip, canvasdict.transform);
  }
}

function rotateVector(v, angle) {
  return IBOM.pure.rotateVector(v, angle);
}

function applyRotation(bbox, flip) {
  var corners = [
    [bbox.minx, bbox.miny],
    [bbox.minx, bbox.maxy],
    [bbox.maxx, bbox.miny],
    [bbox.maxx, bbox.maxy],
  ];
  corners = corners.map((v) => rotateVector(v, IBOM.state.settings.boardRotation + (flip && IBOM.state.settings.offsetBackRotation ? - 180 : 0)));
  return {
    minx: corners.reduce((a, v) => Math.min(a, v[0]), Infinity),
    miny: corners.reduce((a, v) => Math.min(a, v[1]), Infinity),
    maxx: corners.reduce((a, v) => Math.max(a, v[0]), -Infinity),
    maxy: corners.reduce((a, v) => Math.max(a, v[1]), -Infinity),
  }
}

function recalcLayerScale(layerdict, width, height) {
  var flip = (layerdict.layer === "B");
  var rawBbox = IBOM.data.edgesBbox();
  // edges_bbox 的 Y 轴可能反向，须先旋转成 min/max，否则正常板被误判为空板。
  var bbox = rawBbox ? applyRotation(rawBbox, flip) : null;
  var bw = bbox && bbox.maxx - bbox.minx;
  var bh = bbox && bbox.maxy - bbox.miny;
  // bbox 退化时回退画布尺寸，避免 0 除得 NaN transform 导致整页白屏。
  if (!(bw > 0) || !(bh > 0) || !isFinite(bw) || !isFinite(bh)) {
    bbox = applyRotation({ minx: 0, miny: 0, maxx: width, maxy: height }, flip);
  }
  var scalefactor = 0.98 * Math.min(
    width / (bbox.maxx - bbox.minx),
    height / (bbox.maxy - bbox.miny)
  );
  if (!isFinite(scalefactor) || scalefactor < 0.1) {
    scalefactor = 1;
  }
  layerdict.transform.s = scalefactor;
  if (flip) {
    layerdict.transform.x = -((bbox.maxx + bbox.minx) * scalefactor + width) * 0.5;
  } else {
    layerdict.transform.x = -((bbox.maxx + bbox.minx) * scalefactor - width) * 0.5;
  }
  layerdict.transform.y = -((bbox.maxy + bbox.miny) * scalefactor - height) * 0.5;
  for (var c of ["bg", "fab", "silk", "highlight"]) {
    var canvas = layerdict[c];
    // 赋值即使同值也会清空位图并重新分配缓冲；滑块拖动每帧都会走到这里。
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    canvas.style.width = (width / devicePixelRatio) + "px";
    canvas.style.height = (height / devicePixelRatio) + "px";
  }
}

// ---- 绘制原语：只负责画，不读写调度状态 ------------------------------------
// 绘制路径不得清 dirty：否则同帧已登记的 resize 会被单面全量抹掉，丢掉尺寸重算。
// dirty 只由 flushRender 统一清理。
function paintFull(layerdict) {
  prepareLayer(layerdict);
  drawBackground(layerdict);
  drawHighlightsOnLayer(layerdict);
}

function resizeCanvas(layerdict) {
  var canvasdivid = {
    "F": "frontcanvas",
    "B": "backcanvas"
  } [layerdict.layer];
  var container = document.getElementById(canvasdivid);
  var width = container.clientWidth * devicePixelRatio;
  var height = container.clientHeight * devicePixelRatio;
  // 单面视图对面容器宽高为 0：清空四层缓冲并返回，避免残留大缓冲占内存。
  if (width === 0 || height === 0) {
    for (var c of ["bg", "fab", "silk", "highlight"]) {
      layerdict[c].width = 0;
      layerdict[c].height = 0;
    }
    return;
  }
  recalcLayerScale(layerdict, width, height);
  paintFull(layerdict);
}

function resizeAllLayers() {
  // resize/print 可能在 pcbdata 就绪前触发；数据未就绪直接跳过，onload 后补布局。
  if (!pcbdata) return;
  resizeCanvas(IBOM.state.allcanvas.front);
  resizeCanvas(IBOM.state.allcanvas.back);
}

// ---- 单一渲染调度入口 ------------------------------------------------------
// 所有重绘请求只经两个入口登记 dirty，再由同一个 flushRender 引擎落地：
//   requestRender(scope, level) —— 连续输入（滚轮/拖动/滑块），同帧合帧一次；
//   renderNow(scope, level)     —— 离散交互，登记后立即落地，避免“点了没反应”。
// scope = "front" | "back" | "all"；level 优先级 highlight < full < size。
// 这是唯一的渲染调度 API：调用方不直接调绘制原语，也不各自清 dirty。
var _pendingRender = {};  // "front"/"back" → "highlight"/"full"/"size"
var _renderRaf = 0;
var RENDER_LEVEL = { highlight: 1, full: 2, size: 3 };

function _renderKey(layerdict) {
  return layerdict.layer === "F" ? "front" : "back";
}

function _markRender(scope, level) {
  var keys = scope === "all" ? ["front", "back"] : [scope];
  for (var i = 0; i < keys.length; i++) {
    var key = keys[i];
    var cur = _pendingRender[key];
    if (!cur || RENDER_LEVEL[level] > RENDER_LEVEL[cur]) {
      _pendingRender[key] = level;
    }
  }
}

function requestRender(scope, level) {
  _markRender(scope, level);
  if (!_renderRaf) _renderRaf = requestAnimationFrame(flushRender);
}

function renderNow(scope, level) {
  _markRender(scope, level);
  flushRender();
}

function flushRender() {
  _renderRaf = 0;
  var pending = _pendingRender;
  _pendingRender = {};
  var all = IBOM.state.allcanvas;
  if (!all || !pcbdata) return;
  var front = pending.front;
  var back = pending.back;
  // size 含重算尺寸 + 双面全量，高档优先；full 已含 highlight。
  if (front === "size" || back === "size") {
    resizeAllLayers();
    return;
  }
  if (front === "full") paintFull(all.front);
  if (back === "full") paintFull(all.back);
  if (front === "highlight") drawHighlightsOnLayer(all.front);
  if (back === "highlight") drawHighlightsOnLayer(all.back);
}

// 几何谓词统一走 pure.js；canvas 依赖关系（如 pointWithinPad）仍留在 render.js。
function pointWithinDistanceToSegment(x, y, x1, y1, x2, y2, d) {
  return IBOM.pure.pointWithinDistanceToSegment(x, y, x1, y1, x2, y2, d);
}

function modulo(n, mod) {
  return IBOM.pure.modulo(n, mod);
}

function pointWithinDistanceToArc(x, y, xc, yc, radius, startangle, endangle, d) {
  return IBOM.pure.pointWithinDistanceToArc(x, y, xc, yc, radius, startangle, endangle, d);
}

// ---- 高亮分组键三态（非焊盘类型）：有效网络 / 无网络 / 无铜机械孔 ----
// 焊盘本身只有一类，网络是它的可选属性（有网络名 / 无网络）；机械孔（无铜）
// 才是另一种对象。netKeyForPad 只为「批量高亮分组」返回键，不代表焊盘种类。
// 判定顺序：先 copper 形态，再 net。只有"无 net 且有铜环"才进伪网络组；
// 无铜孔一律 null，不进任何网络组（坑 #100：th 铜环 <= drill 包络即 NPTH）。
function isValidNet(net) {
  return net !== null && net !== undefined && net !== "" && net !== NO_NET_COPPER;
}

function isHighlightGroup(net) {
  return net === NO_NET_COPPER || isValidNet(net);
}

// size 任一维 <=0 / 缺失 → 无铜；SMD 或非 th 无孔 pad → 有铜。
// th pad：[d,0] 的第二维按 d 处理；铜环任一维明显大于钻孔包络 → 有铜，
// size<=drill（含相等）→ 无铜孔。
function padHasCopper(pad) {
  if (!pad || !pad.size || pad.size.length < 2) return false;
  var sx = pad.size[0], sy = pad.size[1];
  if (!(sx > 0) || !(sy > 0)) return false;
  var drill = pad.drillsize;
  if (pad.type !== "th" || !drill || !(drill[0] > 0)) return true;
  var dx = drill[0], dy = drill[1] > 0 ? drill[1] : drill[0];
  var eps = COPPER_EPS_REL * Math.max(sx, sy, dx, dy, 1);
  return sx > dx + eps || sy > dy + eps;
}

// netKeyForPad：有效 net 原样；无 net 但有铜 → 伪网络组；无铜孔 → null。
function netKeyForPad(pad) {
  if (pad && pad.net !== null && pad.net !== undefined && pad.net !== "") {
    return pad.net;
  }
  return padHasCopper(pad) ? NO_NET_COPPER : null;
}

function pointWithinPad(x, y, pad) {
  var v = [x - pad.pos[0], y - pad.pos[1]];
  v = rotateVector(v, pad.angle);
  if (pad.offset) {
    v[0] -= pad.offset[0];
    v[1] -= pad.offset[1];
  }
  return emptyContext2d.isPointInPath(getCachedPadPath(pad), ...v);
}

// ---- 命中扫描索引 ----
// 旧实现把「走线 / 焊盘 / 封装 bbox」各扫一遍，悬停每帧重复两次。
// 这里按层建均匀网格，候选集按原始序号排序后复用，精确判定口径不变。
var HIT_GRID_LAYERS = ["F", "B"];
var hitIndex = null;
var hitIndexEnabled = true;
var boardClipPathCache = null;

function hitCellKey(cx, cy) { return cx + ":" + cy; }

function forEachHitCell(bounds, cell, visit) {
  var x0 = Math.floor(bounds.minx / cell), x1 = Math.floor(bounds.maxx / cell);
  var y0 = Math.floor(bounds.miny / cell), y1 = Math.floor(bounds.maxy / cell);
  for (var cx = x0; cx <= x1; cx++) {
    for (var cy = y0; cy <= y1; cy++) visit(hitCellKey(cx, cy));
  }
}

function hitTrackBounds(track) {
  if ('radius' in track) {
    var r = track.radius + track.width / 2;
    return { minx: track.center[0] - r, maxx: track.center[0] + r,
             miny: track.center[1] - r, maxy: track.center[1] + r };
  }
  return {
    minx: Math.min(track.start[0], track.end[0]) - track.width / 2,
    maxx: Math.max(track.start[0], track.end[0]) + track.width / 2,
    miny: Math.min(track.start[1], track.end[1]) - track.width / 2,
    maxy: Math.max(track.start[1], track.end[1]) + track.width / 2
  };
}

function hitPadBounds(pad) {
  var size = pad.size || [0, 0];
  var off = pad.offset || [0, 0];
  var offLen = Math.hypot(off[0], off[1]);
  var r = Math.hypot(size[0] / 2, size[1] / 2) + offLen;
  var drill = pad.drillsize;
  if (drill && drill[0] > 0) {
    r = Math.max(r, Math.max(drill[0], drill[1] > 0 ? drill[1] : drill[0]) / 2 + offLen);
  }
  return { minx: pad.pos[0] - r, maxx: pad.pos[0] + r,
           miny: pad.pos[1] - r, maxy: pad.pos[1] + r };
}

function buildHitIndex() {
  var bb = IBOM.data.edgesBbox();
  var span = bb ? Math.max(bb.maxx - bb.minx, bb.maxy - bb.miny) : 0;
  var cell = span > 0 ? Math.max(0.1, span / 64) : 100;
  var idx = { cell: cell, tracks: new Map(), pads: new Map(), footprints: new Map() };

  function layerMap(kind, layer) {
    if (!idx[kind].has(layer)) idx[kind].set(layer, new Map());
    return idx[kind].get(layer);
  }
  function insert(map, key, entry) {
    var bucket = map.get(key);
    if (!bucket) { bucket = []; map.set(key, bucket); }
    bucket.push(entry);
  }

  for (var layer of HIT_GRID_LAYERS) {
    var tracks = IBOM.data.tracksOn(layer);
    for (var i = 0; i < tracks.length; i++) {
      var layerTracks = layerMap("tracks", layer);
      forEachHitCell(hitTrackBounds(tracks[i]), cell, function (key) {
        insert(layerTracks, key, { i: i, item: tracks[i] });
      });
    }
  }

  for (var fi = 0; fi < pcbdata.footprints.length; fi++) {
    var fp = pcbdata.footprints[fi];
    if (fp.bbox) {
      var bounds = IBOM.pure.footprintBBoxBounds(fp.bbox);
      if (bounds) {
        var fpMap = layerMap("footprints", fp.layer);
        forEachHitCell(bounds, cell, function (key) {
          insert(fpMap, key, { i: fi, item: fp });
        });
      }
    }
    for (var pi = 0; pi < fp.pads.length; pi++) {
      var pad = fp.pads[pi];
      if (!pad.layers || !pad.pos) continue;
      var padBounds = hitPadBounds(pad);
      var padLayers = Array.isArray(pad.layers) ? pad.layers : [pad.layers];
      for (var pl of padLayers) {
        var padMap = layerMap("pads", pl);
        forEachHitCell(padBounds, cell, function (key) {
          insert(padMap, key, { i: fi, j: pi, item: pad, fp: fp });
        });
      }
    }
  }
  return idx;
}

function ensureHitIndex() {
  if (!hitIndex) hitIndex = buildHitIndex();
  return hitIndex;
}

function invalidateHitIndex() {
  hitIndex = null;
  boardClipPathCache = null;
}

function hitCandidateKey(entry) { return entry.i + ":" + (entry.j || 0); }

function collectHitCandidates(layer, x, y, kind, idx) {
  if (!hitIndexEnabled || !idx) {
    // 供回归对照使用的原始全量顺序；正常路径已被网格替代。
    var out = [];
    if (kind === "tracks") {
      var tracks = IBOM.data.tracksOn(layer);
      for (var i = 0; i < tracks.length; i++) out.push({ i: i, item: tracks[i] });
    } else if (kind === "pads") {
      for (var fi = 0; fi < pcbdata.footprints.length; fi++) {
        var fp = pcbdata.footprints[fi];
        for (var pi = 0; pi < fp.pads.length; pi++) {
          var padLayers = Array.isArray(fp.pads[pi].layers)
            ? fp.pads[pi].layers : [fp.pads[pi].layers];
          if (padLayers.includes(layer)) {
            out.push({ i: fi, j: pi, item: fp.pads[pi], fp: fp });
          }
        }
      }
    } else {
      for (var k = 0; k < pcbdata.footprints.length; k++) {
        out.push({ i: k, item: pcbdata.footprints[k] });
      }
    }
    return out;
  }
  var layerMap = idx[kind].get(layer);
  if (!layerMap) return [];
  var bucket = layerMap.get(hitCellKey(Math.floor(x / idx.cell), Math.floor(y / idx.cell)));
  if (!bucket) return [];
  var seen = new Set(), result = [];
  for (var entry of bucket) {
    var key = hitCandidateKey(entry);
    if (seen.has(key)) continue;
    seen.add(key);
    result.push(entry);
  }
  result.sort(function (a, b) { return a.i - b.i || (a.j || 0) - (b.j || 0); });
  return result;
}

// 一次取候选、一次算三类命中；click / hover / 右键菜单共用。
function scanPointer(layer, x, y, opts) {
  var o = opts || {};
  var wantNet = o.net !== false;
  var wantHole = o.hole !== false;
  var wantFootprints = o.footprints !== false;
  var result = { net: null, hole: null, footprints: [] };
  var idx = hitIndexEnabled ? ensureHitIndex() : null;

  var tracks = wantNet && IBOM.state.settings.renderTracks
    ? collectHitCandidates(layer, x, y, "tracks", idx) : [];
  var needPads = IBOM.state.settings.renderPads && (wantNet || wantHole);
  var pads = needPads ? collectHitCandidates(layer, x, y, "pads", idx) : [];
  var footprints = wantFootprints ? collectHitCandidates(layer, x, y, "footprints", idx) : [];

  if (wantNet) {
    var bc = IBOM.data.boardClip();
    var inBoard = !(bc && !emptyContext2d.isPointInPath(
      boardClipPath(), x, y, "evenodd"));
    if (inBoard) {
      for (var t of tracks) {
        var track = t.item;
        if ('radius' in track) {
          if (pointWithinDistanceToArc(x, y, ...track.center, track.radius,
              track.startangle, track.endangle, track.width / 2)) {
            result.net = isValidNet(track.net) ? track.net : null;
            break;
          }
        } else if (pointWithinDistanceToSegment(x, y, ...track.start, ...track.end, track.width / 2)) {
          result.net = isValidNet(track.net) ? track.net : null;
          break;
        }
      }
      if (result.net === null) {
        for (var p of pads) {
          if (pointWithinPad(x, y, p.item)) {
            result.net = netKeyForPad(p.item);
            break;
          }
        }
      }
    }
  }

  if (wantHole && IBOM.state.settings.renderPads) {
    for (var h of pads) {
      var pad = h.item;
      if (netKeyForPad(pad) !== null) continue;
      if (!pointWithinPad(x, y, pad) && !pointWithinDrill(x, y, pad)) continue;
      result.hole = { x: pad.pos[0], y: pad.pos[1], ref: h.fp.ref,
        number: padNumberAt(h.fp, pad) };
      break;
    }
  }

  if (wantFootprints) {
    for (var f of footprints) {
      if (f.item.layer === layer && pointWithinFootprintBbox(x, y, f.item.bbox)) {
        result.footprints.push(f.i);
      }
    }
  }
  return result;
}

function boardClipPath() {
  if (!boardClipPathCache) boardClipPathCache = getPolygonsPath(IBOM.data.boardClip());
  return boardClipPathCache;
}

function netHitScan(layer, x, y) {
  return scanPointer(layer, x, y, { net: true, hole: false, footprints: false }).net;
}

// NPTH（无铜孔）命中：返回 {x, y, ref, number}，number 取 BRD 旁路 padnumbers。
// 用钻孔包络兜底命中：部分机械孔 size=0×0，pad 路径为空，只能靠 drill 定位。
function pointWithinDrill(x, y, pad) {
  var drill = pad.drillsize;
  if (!drill || !(drill[0] > 0)) return false;
  var d0 = drill[0], d1 = drill[1] > 0 ? drill[1] : drill[0];
  var v = [x - pad.pos[0], y - pad.pos[1]];
  v = rotateVector(v, pad.angle);
  if (pad.offset) { v[0] -= pad.offset[0]; v[1] -= pad.offset[1]; }
  if (pad.drillshape === "oblong" || pad.drillshape === "rect") {
    return Math.abs(v[0]) <= d0 / 2 && Math.abs(v[1]) <= d1 / 2;
  }
  return Math.hypot(v[0], v[1]) <= Math.max(d0, d1) / 2;
}

function padNumberAt(footprint, pad) {
  var entries = (typeof padnumbers !== "undefined" && padnumbers) ? padnumbers[footprint.ref] : null;
  return IBOM.pure.nearestPadNumber(entries, pad.pos);
}

function holeHitScan(layer, x, y) {
  return scanPointer(layer, x, y, { net: false, hole: true, footprints: false }).hole;
}

function pointWithinFootprintBbox(x, y, bbox) {
  return IBOM.pure.pointWithinFootprintBbox(x, y, bbox);
}

function bboxHitScan(layer, x, y) {
  return scanPointer(layer, x, y, { net: false, hole: false, footprints: true }).footprints;
}

// 右键命中按「已选优先→包围盒最小→中心最近」消歧，避免大封装盖住小器件；
// 左键/悬停仍用原始 bboxHitScan。
function resolveHitIndexes(indexes, boardPos) {
  if (!indexes || indexes.length <= 1) return indexes || [];
  // 1) 命中项里有当前已选中的 → 只保留选中的（尊重用户显式选择，可能整组同 ref）。
  var selected = indexes.filter(function (i) {
    return IBOM.state.highlightedFootprints.has(i);
  });
  if (selected.length) return selected;
  // 2) 否则取包围盒最小者；面积相等时用中心到光标距离破平。
  var best = indexes[0], bestArea = Infinity, bestDist = Infinity;
  for (var i of indexes) {
    var bbox = pcbdata.footprints[i] && pcbdata.footprints[i].bbox;
    if (!bbox) continue;
    var area = Math.abs(bbox.size[0] * bbox.size[1]);
    var dx = bbox.pos[0] - boardPos[0], dy = bbox.pos[1] - boardPos[1];
    var dist = dx * dx + dy * dy;
    if (area < bestArea - 1e-9 ||
        (Math.abs(area - bestArea) <= 1e-9 && dist < bestDist)) {
      best = i; bestArea = area; bestDist = dist;
    }
  }
  return [best];
}

// 用 getBoundingClientRect 算容器内 CSS 坐标并 clamp；原生 offsetX 随
// e.target 变化且移出画布会跳变，PEP 下也缺失。
function fixPointerOffset(e, layerdict) {
  var container = document.getElementById(layerdict.layer === "B" ? "backcanvas" : "frontcanvas");
  var rect = container.getBoundingClientRect();
  var x = e.clientX - rect.left;
  var y = e.clientY - rect.top;
  // clamp 到画布可视范围内，框选矩形不越界到 BOM / 相邻画布。
  e.offsetX = Math.max(0, Math.min(rect.width, x));
  e.offsetY = Math.max(0, Math.min(rect.height, y));
}

function handlePointerDown(e, layerdict) {
  if (e.button != 0 && e.button != 1 && e.button != 2) {
    return;
  }
  e.preventDefault();
  e.stopPropagation();

  // 按手势类型切换鼠标光标（现代简约：平移=抓手，框选=十字）。
  // 左键/中键=平移 → grabbing；仅 Shift+左键=框选 → crosshair。
  // 中键平移遵循 KiCad/Eagle/AutoCAD 的 EDA 肌肉记忆（见 docs §6）。
  var isMarquee = e.button === 0 && e.shiftKey;
  e.currentTarget.style.cursor = isMarquee ? "crosshair" : "grabbing";

  // 捕获指针：拖动/框选过程中指针移出画布（如移到 BOM 或相邻画布）仍能
  // 收到 move/up 事件，矩形/平移不会中断。offsetX 由 fixPointerOffset clamp。
  try { e.currentTarget.setPointerCapture(e.pointerId); } catch (err) {}

  fixPointerOffset(e, layerdict);

  layerdict.pointerStates[e.pointerId] = {
    button: e.button,
    shiftKey: !!e.shiftKey,
    distanceTravelled: 0,
    lastX: e.offsetX,
    lastY: e.offsetY,
    startX: e.offsetX,
    startY: e.offsetY,
    downTime: Date.now(),
  };
}

// 屏幕 CSS 像素坐标 → 板图坐标（点击命中与悬停光标共用）。
function screenToBoard(x, y, layerdict) {
  var t = layerdict.transform;
  var flip = layerdict.layer === "B";
  if (flip) {
    x = (devicePixelRatio * x / t.zoom - t.panx + t.x) / -t.s;
  } else {
    x = (devicePixelRatio * x / t.zoom - t.panx - t.x) / t.s;
  }
  y = (devicePixelRatio * y / t.zoom - t.y - t.pany) / t.s;
  return rotateVector([x, y], -IBOM.state.settings.boardRotation + (flip && IBOM.state.settings.offsetBackRotation ? - 180 : 0));
}

// 智能悬停光标：走线/焊盘（可点击高亮网络）或元件 bbox → pointer；
// 空白处 → grab（提示可拖动平移）。与 handleMouseClick 的命中语义保持一致。
// 用 rAF 节流，每帧最多一次命中扫描。
function updateHoverCursor(e, layerdict) {
  fixPointerOffset(e, layerdict);
  var x = e.offsetX, y = e.offsetY, target = e.currentTarget;
  if (layerdict._hoverRaf) return;
  layerdict._hoverRaf = requestAnimationFrame(function () {
    layerdict._hoverRaf = 0;
    if (Object.keys(layerdict.pointerStates).length > 0) return; // 拖动中不覆盖 grabbing
    var v = screenToBoard(x, y, layerdict);
    // 网络与 bbox 共用一次网格候选查询，避免悬停每帧扫两遍全量对象。
    var scan = scanPointer(layerdict.layer, v[0], v[1], {
      net: "nets" in pcbdata, hole: false, footprints: true
    });
    var hit = isHighlightGroup(scan.net) ||
      (IBOM.state.highlightedNet === null && scan.footprints.length > 0);
    target.style.cursor = hit ? "pointer" : "grab";
  });
}

function handleMouseClick(e, layerdict) {
  fixPointerOffset(e, layerdict);
  var v = screenToBoard(e.offsetX, e.offsetY, layerdict);
  var scan = scanPointer(layerdict.layer, v[0], v[1], {
    net: "nets" in pcbdata, hole: false, footprints: true
  });
  var net = scan.net;
  if (!isHighlightGroup(net)) net = null;
  if (net !== null) {
    // 真实网络 / 无网络铜组：原样发 netClick；同网高亮与批量高亮各走其道。
    if (net !== IBOM.state.highlightedNet) IBOM.events.emit("netClick", net);
  } else if (null !== IBOM.state.highlightedNet) {
    // 无网络（含 NPTH 机械孔与空白）：共走 netClick(null) 清高亮。NPTH 的
    // netKeyForPad 为 null，天然不进任何分组，不会连带高亮其他无网络焊盘。
    IBOM.events.emit("netClick", null);
  }
  // NPTH 机械孔按元件热点处理：不建网络分组、不高亮自身，但左键选中所属元件。
  // 机械孔自身信息只在右键菜单显示。
  if (IBOM.state.highlightedNet === null) {
    var footprints = scan.footprints;
    if (footprints.length > 0) {
      IBOM.events.emit("footprintClick", footprints);
    } else if (IBOM.state.highlightedFootprints.size > 0) {
      // 渲染图层左键单击空白：取消当前器件选中（BOM 行勾选由 markedFootprints 管理，不受影响）。
      IBOM.events.emit("clearSelection");
    }
  }
}

// pointercancel 与 pointerleave 语义不同：取消时即使持有 pointer capture 也必须
// 无条件清理，否则框选/平移状态残留，后续 move 会被误判为拖拽。
function handlePointerCancel(e, layerdict) {
  e.preventDefault();
  e.stopPropagation();
  delete layerdict.pointerStates[e.pointerId];
  hideMarquee(layerdict);
  e.currentTarget.style.cursor = "";
  if (!IBOM.state.settings.redrawOnDrag) {
    renderNow(_renderKey(layerdict), "full");
  }
}

function handlePointerLeave(e, layerdict) {
  e.preventDefault();
  e.stopPropagation();

  // 有指针捕获（拖动/框选进行中）时，指针移出画布不应终止交互，
  // 否则框选/平移移到 BOM 上会中断。capture 下 move/up 仍会派发回来。
  var ptr = layerdict.pointerStates[e.pointerId];
  if (ptr && e.currentTarget.hasPointerCapture && e.currentTarget.hasPointerCapture(e.pointerId)) {
    return;
  }

  // 指针离开且无捕获：恢复默认抓手光标。
  e.currentTarget.style.cursor = "";

  if (!IBOM.state.settings.redrawOnDrag) {
    renderNow(_renderKey(layerdict), "full");
  }

  delete layerdict.pointerStates[e.pointerId];
}

function resetTransform(layerdict) {
  layerdict.transform.panx = 0;
  layerdict.transform.pany = 0;
  layerdict.transform.zoom = 1;
  renderNow(_renderKey(layerdict), "full");
}

// 适应窗口须先清零 zoom/pan；recalcLayerScale 只重算基础 scale。
function fitWindow(layerdict) {
  layerdict.transform.zoom = 1;
  layerdict.transform.panx = 0;
  layerdict.transform.pany = 0;
  resizeCanvas(layerdict);
}

// 表格行定位：把目标移到画布中心。元件行用封装 bbox，网络行用焊盘/走线/铜皮并集。
// 只改 transform，由调用方决定重绘级别：定位成功要 full（背景层也要跟着移动）。
var AUTO_LOCATE_FILL = 0.6;
var AUTO_LOCATE_MIN_ZOOM = 1;
var AUTO_LOCATE_MAX_ZOOM = 4;
var _netBoundsCache = Object.create(null);

function unionBounds(a, b) {
  if (!b) return a;
  if (!a) return { minx: b.minx, miny: b.miny, maxx: b.maxx, maxy: b.maxy };
  return {
    minx: Math.min(a.minx, b.minx), miny: Math.min(a.miny, b.miny),
    maxx: Math.max(a.maxx, b.maxx), maxy: Math.max(a.maxy, b.maxy)
  };
}

function pointBounds(x, y) {
  return { minx: x, miny: y, maxx: x, maxy: y };
}

function boundsOfRefs(refs) {
  if (!refs || !refs.length) return null;
  var bounds = null;
  for (var r of refs) {
    var fp = pcbdata.footprints[r && r[1]];
    var b = fp && fp.bbox;
    if (!b || !b.size || !(b.size[0] > 0) || !(b.size[1] > 0)) continue;
    var bb = IBOM.pure.footprintBBoxBounds(b);
    if (bb) bounds = unionBounds(bounds, bb);
  }
  return bounds;
}

function boundsOfPad(pad) {
  if (!pad || !pad.pos) return null;
  var sx = pad.size && pad.size[0];
  var sy = pad.size && pad.size[1];
  if (!(sx > 0) || !(sy > 0)) return null;
  // drawPad 的变换是 T(pos)→R(-angle)→T(offset)；bbox 必须与之一致。
  var a = deg2rad(-(pad.angle || 0));
  var c = Math.cos(a), s = Math.sin(a);
  var ox = pad.offset ? pad.offset[0] : 0;
  var oy = pad.offset ? pad.offset[1] : 0;
  var xs = [], ys = [];
  for (var dx of [-sx / 2, sx / 2]) {
    for (var dy of [-sy / 2, sy / 2]) {
      xs.push(pad.pos[0] + (ox + dx * c - dy * s));
      ys.push(pad.pos[1] + (oy + dx * s + dy * c));
    }
  }
  return {
    minx: Math.min.apply(null, xs), maxx: Math.max.apply(null, xs),
    miny: Math.min.apply(null, ys), maxy: Math.max.apply(null, ys)
  };
}

function boundsOfTrack(track) {
  if (!track) return null;
  var half = (track.width || 0) / 2;
  if ("radius" in track && track.center) {
    var r = Math.abs(track.radius) + half;
    return {
      minx: track.center[0] - r, maxx: track.center[0] + r,
      miny: track.center[1] - r, maxy: track.center[1] + r
    };
  }
  if (!track.start || !track.end) return null;
  return {
    minx: Math.min(track.start[0], track.end[0]) - half,
    maxx: Math.max(track.start[0], track.end[0]) + half,
    miny: Math.min(track.start[1], track.end[1]) - half,
    maxy: Math.max(track.start[1], track.end[1]) + half
  };
}

// 铜皮 svgpath 只做保守包络：M/L 取端点，A 用 rx+ry 扩张，解析不了就跳过。
// 高精度路径包围盒不是定位的前提；焊盘和走线通常已经覆盖了同一网络的主体。
function boundsOfZone(zone) {
  if (!zone) return null;
  if (Array.isArray(zone.polygons)) {
    var pb = null;
    for (var poly of zone.polygons) {
      for (var pt of poly) pb = unionBounds(pb, pointBounds(pt[0], pt[1]));
    }
    return pb;
  }
  if (typeof zone.svgpath !== "string") return null;
  var tokens = zone.svgpath.match(/[A-Za-z]|-?\d+(?:\.\d+)?(?:[eE][-+]?\d+)?/g) || [];
  var b = null, cmd = null, i = 0;
  var startx = 0, starty = 0, x = 0, y = 0;
  function nextNumber() { var v = parseFloat(tokens[i]); i++; return v; }
  function addPoint(px, py) {
    if (isFinite(px) && isFinite(py)) b = unionBounds(b, pointBounds(px, py));
  }
  while (i < tokens.length) {
    var tok = tokens[i];
    if (/^[A-Za-z]$/.test(tok)) {
      i++;
      // 相对命令不做坐标推断；只接受官方导出实际使用的绝对命令。
      cmd = tok === tok.toUpperCase() ? tok : null;
      continue;
    }
    if (cmd === "M" || cmd === "L") {
      x = nextNumber(); y = nextNumber();
      addPoint(x, y);
      if (cmd === "M") { startx = x; starty = y; cmd = "L"; }
    } else if (cmd === "A") {
      var rx = nextNumber(), ry = nextNumber();
      nextNumber(); nextNumber(); nextNumber();  // rotation / large-arc / sweep
      x = nextNumber(); y = nextNumber();
      addPoint(startx, starty);
      addPoint(x, y);
      var pad = Math.max(Math.abs(rx), Math.abs(ry));
      if (isFinite(pad)) {
        b = unionBounds(b, {
          minx: x - pad, maxx: x + pad, miny: y - pad, maxy: y + pad
        });
      }
    } else if (cmd === "Z") {
      addPoint(startx, starty);
    } else {
      i++;
    }
  }
  return b;
}

function boundsOfNet(net) {
  if (net == null) return null;
  var key = String(net);
  if (key in _netBoundsCache) return _netBoundsCache[key];
  var pseudo = net === NO_NET_COPPER;
  var b = null;
  for (var fp of pcbdata.footprints) {
    for (var pad of fp.pads) {
      var match = pseudo ? netKeyForPad(pad) === net : pad.net === net;
      if (match) b = unionBounds(b, boundsOfPad(pad));
    }
  }
  if (!pseudo) {
    for (var layer of ["F", "B"]) {
      for (var track of IBOM.data.tracksOn(layer)) {
        if (track.net === net) b = unionBounds(b, boundsOfTrack(track));
      }
      for (var zone of IBOM.data.zonesOn(layer)) {
        if (zone.net === net) b = unionBounds(b, boundsOfZone(zone));
      }
    }
  }
  // 几何数据静态；颜色/显隐变化不影响 bounds，缓存可安全复用。
  _netBoundsCache[key] = b;
  return b;
}

function centerOnBounds(bounds) {
  var all = IBOM.state.allcanvas;
  if (!all || !bounds) return false;
  var changed = false;
  for (var key of ["front", "back"]) {
    var ld = all[key];
    var canvas = ld && ld.bg;
    if (!canvas || !canvas.width || !canvas.height) continue;  // 单面视图的隐藏面
    var t = ld.transform;
    if (!(t.s > 0)) continue;
    var flip = ld.layer === "B";
    // 目标 bbox 先按板旋转（含背面补偿）转成屏幕轴向 AABB，再乘基础 scale。
    var rotBounds = applyRotation(bounds, flip);
    var tw = rotBounds.maxx - rotBounds.minx;
    var th = rotBounds.maxy - rotBounds.miny;
    if (!(tw > 0) || !(th > 0)) continue;
    var vw = canvas.width, vh = canvas.height;
    // 长宽同时约束（contain fit）：只看短边会让长条目标越出画布。
    var want = AUTO_LOCATE_FILL * Math.min(vw / tw, vh / th) / t.s;
    if (!isFinite(want) || want <= 0) want = AUTO_LOCATE_MIN_ZOOM;
    var zoom = Math.max(AUTO_LOCATE_MIN_ZOOM, Math.min(AUTO_LOCATE_MAX_ZOOM, want));
    // prepareCanvas 链：R(rot)→T(x,y)→flipX→T(pan)→S(zoom)。
    // 令旋转后中心落在设备中心 (W/2, H/2)，反解 panx/pany。
    var rx = (rotBounds.minx + rotBounds.maxx) * 0.5 * t.s;
    var ry = (rotBounds.miny + rotBounds.maxy) * 0.5 * t.s;
    var flipSign = flip ? -1 : 1;
    var panx = vw / (2 * zoom) - flipSign * (t.x + rx);
    var pany = vh / (2 * zoom) - (t.y + ry);
    // 同一行重复点击且视图未动过时不算定位成功，避免无意义整幅重绘。
    if (t.zoom !== zoom || t.panx !== panx || t.pany !== pany) {
      t.zoom = zoom;
      t.panx = panx;
      t.pany = pany;
      changed = true;
    }
  }
  return changed;
}

function centerOnFootprints(refs) {
  return centerOnBounds(boundsOfRefs(refs));
}

function centerOnNet(net) {
  return centerOnBounds(boundsOfNet(net));
}

function handlePointerUp(e, layerdict) {
  fixPointerOffset(e, layerdict);

  e.preventDefault();
  e.stopPropagation();

  var ptr = layerdict.pointerStates[e.pointerId];
  if (!ptr) {
    // 右键菜单由 contextmenu 事件驱动，pointerup 里不再复位视图。
    delete layerdict.pointerStates[e.pointerId];
    return;
  }

  // 中键单击=适应窗口，拖动=平移，按 distanceTravelled 区分。
  if (ptr.button === 1) {
    ptr.distanceTravelled += Math.abs(e.offsetX - ptr.lastX) + Math.abs(e.offsetY - ptr.lastY);
    if (ptr.distanceTravelled < 10 && Date.now() - ptr.downTime <= 500) {
      fitWindow(layerdict);
    } else if (!IBOM.state.settings.redrawOnDrag) {
      renderNow(_renderKey(layerdict), "full");
    }
    delete layerdict.pointerStates[e.pointerId];
    if (e.pointerType !== "touch") updateHoverCursor(e, layerdict);
    return;
  }

  // Shift+左键：单击=适应窗口，拖动=框选适应。
  var isMarquee = ptr.button === 0 && ptr.shiftKey;
  if (isMarquee) {
    ptr.distanceTravelled += Math.abs(e.offsetX - ptr.lastX) + Math.abs(e.offsetY - ptr.lastY);
    if (ptr.distanceTravelled < 10 && Date.now() - ptr.downTime <= 500) {
      // 单击 = 适应窗口（按整板重新适配，非仅归零 pan/zoom）
      fitWindow(layerdict);
    } else {
      // 拖动 = 框选适应
      finishMarquee(layerdict, ptr.startX, ptr.startY, e.offsetX, e.offsetY);
    }
    hideMarquee(layerdict);
    layerdict.anotherPointerTapped = false;
    delete layerdict.pointerStates[e.pointerId];
    if (e.pointerType !== "touch") updateHoverCursor(e, layerdict);
    return;
  }

  // We haven't necessarily had a pointermove event since the interaction started, so make sure we update this now
  ptr.distanceTravelled += Math.abs(e.offsetX - ptr.lastX) + Math.abs(e.offsetY - ptr.lastY);

  if (e.button == 0 && ptr.distanceTravelled < 10 && Date.now() - ptr.downTime <= 500) {
    if (Object.keys(layerdict.pointerStates).length == 1) {
      if (layerdict.anotherPointerTapped) {
        // This is the second pointer coming off of a two-finger tap
        resetTransform(layerdict);
      } else {
        // This is just a regular tap
        handleMouseClick(e, layerdict);
      }
      layerdict.anotherPointerTapped = false;
    } else {
      // This is the first finger coming off of what could become a two-finger tap
      layerdict.anotherPointerTapped = true;
    }
  } else {
    if (!IBOM.state.settings.redrawOnDrag) {
      renderNow(_renderKey(layerdict), "full");
    }
    layerdict.anotherPointerTapped = false;
  }

  delete layerdict.pointerStates[e.pointerId];
  if (e.pointerType !== "touch") updateHoverCursor(e, layerdict);
}

function handlePointerMove(e, layerdict) {
  if (!layerdict.pointerStates.hasOwnProperty(e.pointerId)) {
    // 未按键：智能悬停光标（元件上 pointer / 空白 grab）。
    if (e.pointerType !== "touch") updateHoverCursor(e, layerdict);
    return;
  }
  e.preventDefault();
  e.stopPropagation();

  fixPointerOffset(e, layerdict);

  var thisPtr = layerdict.pointerStates[e.pointerId];

  var dx = e.offsetX - thisPtr.lastX;
  var dy = e.offsetY - thisPtr.lastY;

  // If this number is low on pointer up, we count the action as a click
  thisPtr.distanceTravelled += Math.abs(dx) + Math.abs(dy);

  // 仅 Shift+左键 = 框选（拖动时画矩形，不平移）；中键走通用平移分支。
  var isMarquee = thisPtr.button === 0 && thisPtr.shiftKey;
  if (isMarquee) {
    updateMarquee(layerdict, thisPtr.startX, thisPtr.startY, e.offsetX, e.offsetY);
    thisPtr.lastX = e.offsetX;
    thisPtr.lastY = e.offsetY;
    return;
  }

  if (Object.keys(layerdict.pointerStates).length == 1) {
    // This is a simple drag
    layerdict.transform.panx += devicePixelRatio * dx / layerdict.transform.zoom;
    layerdict.transform.pany += devicePixelRatio * dy / layerdict.transform.zoom;
  } else if (Object.keys(layerdict.pointerStates).length == 2) {
    var otherPtr = Object.values(layerdict.pointerStates).filter((ptr) => ptr != thisPtr)[0];

    var oldDist = Math.sqrt(Math.pow(thisPtr.lastX - otherPtr.lastX, 2) + Math.pow(thisPtr.lastY - otherPtr.lastY, 2));
    // 两指同点时 oldDist≈0，scaleFactor 会变成 NaN/Infinity 污染 transform。
    if (oldDist > 0) {
      var newDist = Math.sqrt(Math.pow(e.offsetX - otherPtr.lastX, 2) + Math.pow(e.offsetY - otherPtr.lastY, 2));
      var scaleFactor = Math.min(2, Math.max(0.5, newDist / oldDist));

      if (isFinite(scaleFactor)) {
        layerdict.transform.zoom *= scaleFactor;

        var zoomd = (1 - scaleFactor) / layerdict.transform.zoom;
        layerdict.transform.panx += devicePixelRatio * otherPtr.lastX * zoomd;
        layerdict.transform.pany += devicePixelRatio * otherPtr.lastY * zoomd;
      }
    }
  }

  thisPtr.lastX = e.offsetX;
  thisPtr.lastY = e.offsetY;

  if (IBOM.state.settings.redrawOnDrag) {
    requestRender(_renderKey(layerdict), "full");  // 实时拖动：同帧只画最后一次
  }
}

// ---- Shift+左键框选与右键菜单 ----

// 框选矩形覆盖层（每层一个，CSS 像素坐标；作为 canvas 之后的最后子节点，
// 同层绝对定位元素按 DOM 顺序绘制，无需 z-index）。
// append 到画布容器内层的 position:relative div（canvas 的直接父级），
// 使 marquee 的 left/top 与 canvas 坐标完全对齐，且随画布裁剪不越界。
function getMarqueeEl(layerdict) {
  if (!layerdict.marquee) {
    var container = document.getElementById(layerdict.layer === "B" ? "backcanvas" : "frontcanvas");
    var host = container.firstElementChild; // 内层 position:relative div
    var el = document.createElement("div");
    el.style.cssText = "position:absolute;left:0;top:0;width:0;height:0;"
      + "border:1px solid var(--ui-accent);background:rgba(22,119,255,0.12);"
      + "pointer-events:none;display:none;box-sizing:border-box;";
    (host || container).appendChild(el);
    layerdict.marquee = el;
  }
  return layerdict.marquee;
}

function updateMarquee(layerdict, x0, y0, x1, y1) {
  var el = getMarqueeEl(layerdict);
  var x = Math.min(x0, x1), y = Math.min(y0, y1);
  var w = Math.abs(x1 - x0), h = Math.abs(y1 - y0);
  el.style.left = x + "px";
  el.style.top = y + "px";
  el.style.width = w + "px";
  el.style.height = h + "px";
  el.style.display = "block";
}

function hideMarquee(layerdict) {
  if (layerdict.marquee) layerdict.marquee.style.display = "none";
}

// 屏幕(CSS px)矩形反算为板图 bbox，再按 recalcLayerScale 的算法适应窗口。
// 复用 handleMouseClick 里的 flip/rotation 反算（devicePixelRatio/zoom/pan）。
function finishMarquee(layerdict, x0, y0, x1, y1) {
  // 与点击命中共用反算：boardRotation/背面偏移必须一起反解，否则旋转后框选瞄错区域。
  var p0 = screenToBoard(Math.min(x0, x1), Math.min(y0, y1), layerdict);
  var p1 = screenToBoard(Math.max(x0, x1), Math.max(y0, y1), layerdict);
  var bbox = {
    minx: Math.min(p0[0], p1[0]), maxx: Math.max(p0[0], p1[0]),
    miny: Math.min(p0[1], p1[1]), maxy: Math.max(p0[1], p1[1]),
  };
  // 板图 bbox 可能已受旋转/镜像影响，直接用屏幕反算的轴对齐 bbox 适应。
  fitBboxToView(layerdict, bbox);
}

// 给定板图轴对齐 bbox，把视图缩放/平移到填满画布（保留 20% 边距，即框选区域约占画布 80%），
// 不改变 rotate/zoom 语义之外的状态；zoom 归一到 1，缩放全部落到 s。
function fitBboxToView(layerdict, bbox) {
  var flip = layerdict.layer === "B";
  var container = document.getElementById(flip ? "backcanvas" : "frontcanvas");
  var width = container.clientWidth * devicePixelRatio;
  var height = container.clientHeight * devicePixelRatio;
  var bw = bbox.maxx - bbox.minx, bh = bbox.maxy - bbox.miny;
  if (bw <= 0 || bh <= 0) return;
  var scalefactor = 0.8 * Math.min(width / bw, height / bh);
  if (scalefactor < 0.1) scalefactor = 1;
  var t = layerdict.transform;
  t.s = scalefactor;
  t.zoom = 1;
  t.panx = 0;
  t.pany = 0;
  if (flip) {
    t.x = -((bbox.maxx + bbox.minx) * scalefactor + width) * 0.5;
  } else {
    t.x = -((bbox.maxx + bbox.minx) * scalefactor - width) * 0.5;
  }
  t.y = -((bbox.maxy + bbox.miny) * scalefactor - height) * 0.5;
  renderNow(_renderKey(layerdict), "full");
}

// 右键自定义菜单（动态创建，全局单例）。按光标命中对象分三态：
// 网络（焊盘/走线）/ 元件（bbox）/ 空白。挂到 #topmostdiv 而非 body：
// 深色令牌定义在 .dark.topmostdiv 作用域，挂 body 会取不到主题变量。
var ctxMenuFocusIndex = -1;
// 右键菜单里所有 checkbox 项的刷新闭包：勾选后原地更新三态，保持菜单打开。
var ctxCheckRefreshers = [];

function openContextMenu(e, layerdict) {
  e.preventDefault();
  hideContextMenu();
  if (IBOM.bom.closeFloatLayers) IBOM.bom.closeFloatLayers();

  // 命中判定：与 handleMouseClick 完全同一套 screenToBoard + 扫描函数。
  fixPointerOffset(e, layerdict);
  var v = screenToBoard(e.offsetX, e.offsetY, layerdict);
  var layer = layerdict.layer;
  var scan = scanPointer(layer, v[0], v[1], {
    net: "nets" in pcbdata, hole: true, footprints: true
  });
  var key = scan.net;
  if (!isHighlightGroup(key)) key = null;
  // 无分组键时再判：NPTH（hole）/ 元件 bbox / 空白，三者互不相同。
  var hole = (key === null) ? scan.hole : null;
  var indexes = (key === null) ? resolveHitIndexes(scan.footprints, v) : [];
  var kind = key === NO_NET_COPPER ? "noNetCopper"
    : key !== null ? "net" : hole ? "hole" : (indexes.length ? "footprints" : "blank");
  showContextMenu({ kind: kind, net: key, hole: hole, indexes: indexes, layer: layer,
    boardPos: v }, e.clientX, e.clientY, layerdict);
}

// 由命中结果构建并显示菜单。与命中判定分离，便于直接测试三态内容。
function showContextMenu(target, clientX, clientY, layerdict) {
  hideContextMenu();
  ctxCheckRefreshers = [];
  var host = document.getElementById("topmostdiv") || document.body;
  var menu = document.createElement("div");
  menu.id = "canvas-context-menu";
  menu.className = "ant-dropdown canvas-context-menu";
  menu.setAttribute("role", "menu");

  if (target.kind === "net") buildNetMenu(menu, target.net, target.layer, target.boardPos, layerdict);
  else if (target.kind === "noNetCopper") buildNoNetCopperMenu(menu, target.net, target.layer, target.boardPos);
  else if (target.kind === "hole") buildHoleMenu(menu, target.hole, target.layer);
  else if (target.kind === "footprints") buildFootprintsMenu(menu, target.indexes, layerdict, host);
  // 空白态只有视图区。

  appendContextViewItems(menu, layerdict);

  host.appendChild(menu);
  // 先挂载再量尺寸做边界避让：菜单始终完整落在视口内。
  placeContextMenu(menu, clientX, clientY);
  document.addEventListener("pointerdown", onDocPointerDownForMenu, true);
  document.addEventListener("keydown", onContextMenuKeydown, true);
}

// 网络态：信息头（网络名 + 焊盘/走线/层，命中 pad 附元件·引脚）+ 改色动作。
function buildNetMenu(menu, net, layer, boardPos, layerdict) {
  var info = IBOM.bom.netStats(net, layer);
  var ident = IBOM.bom.padIdentityAt(net, layer, boardPos[0], boardPos[1]);
  var title = IBOM.i18n.text("menu.ctxNet") + " " + (net || IBOM.i18n.text("menu.ctxNoNet"));
  var lines = [];
  var detail = IBOM.i18n.text("menu.ctxPads") + " " + info.pads + " · " +
    IBOM.i18n.text("menu.ctxTracks") + " " + info.tracks + " · " + (info.layer || "-");
  lines.push(detail);
  if (ident) {
    lines.push((ident.ref || "?") + (ident.number ? "-" + ident.number : "") +
      " · " + IBOM.i18n.text("menu.ctxPadHit"));
  }
  appendContextHeader(menu, title, lines);

  // 颜色触发器：点开 Ant 风格精简选择器（SV + hue/alpha + RGB/HSB）。
  // 原生 input[type=color] 已移除：它不支持 alpha，且无法与 netlist 色块共用面板。
  var colorRow = document.createElement("div");
  colorRow.className = "ant-dropdown-menu-item ctx-color-row ctx-color-trigger";
  colorRow.setAttribute("role", "menuitem");
  colorRow.tabIndex = -1;
  var colorLabel = document.createElement("span");
  colorLabel.textContent = IBOM.i18n.text("menu.ctxChangeColor");
  var trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = "ant-color-picker-trigger";
  trigger.innerHTML = '<span class="ant-color-picker-color-block">' +
    '<span class="ant-color-picker-color-block-inner"></span></span>' +
    '<span class="ant-color-picker-trigger-text"></span>';
  var picker = IBOM.ui.createColorPicker({
    value: IBOM.state.settings.netColors[net] || IBOM.bom.getDefaultNetColor(),
    // 取消/Esc 回滚草稿；只有确定按钮才写 netColors 与触发器。
    onCommit: function (color) { IBOM.bom.setNetColor(net, color); syncTrigger(color); }
  });
  // 标记归属：菜单销毁时一并移除面板与它的文档级监听，避免每次右键都残留一个。
  picker.el.classList.add("ctx-color-picker");
  function syncTrigger(color) {
    var block = trigger.querySelector(".ant-color-picker-color-block-inner");
    if (block) block.style.background = color;
    trigger.querySelector(".ant-color-picker-trigger-text").textContent =
      IBOM.ui.formatColorLabel(color);
  }
  syncTrigger(picker.getColor());
  colorRow.appendChild(colorLabel);
  colorRow.appendChild(trigger);
  menu.appendChild(colorRow);
  trigger.addEventListener("click", function (ev) {
    ev.stopPropagation();
    picker.open(trigger);
  });
  colorRow.addEventListener("click", function (ev) {
    ev.stopPropagation();
    picker.open(trigger);
  });

  if (IBOM.state.settings.netColors[net]) {
    menu.appendChild(contextAction(IBOM.i18n.text("menu.ctxResetColor"), function () {
      IBOM.bom.setNetColor(net, null);
      hideContextMenu();
    }));
  }
  menu.appendChild(contextAction(IBOM.i18n.text("menu.ctxCopyNet"), function () {
    copyContextText(net || "");
    hideContextMenu();
  }));
}

// 无网络组态：焊盘就是焊盘，与有网络焊盘同一类对象，只是没有连接网络。
// 因此信息行复用真实网络的 ctxPads/ctxPadHit，标题用 ctxNoNetTitle（「无网络」），
// 不另造一套「铜焊盘」类型名。唯一差异是该组无可改色/复制的网络名，故不挂那两个动作。
function buildNoNetCopperMenu(menu, net, layer, boardPos) {
  var info = IBOM.bom.netStats(net, layer);
  var ident = IBOM.bom.padIdentityAt(net, layer, boardPos[0], boardPos[1]);
  var lines = [IBOM.i18n.text("menu.ctxPads") + " " + info.pads +
    " · " + (info.layer || "-")];
  if (ident) {
    lines.push((ident.ref || "?") + (ident.number ? "-" + ident.number : "") +
      " · " + IBOM.i18n.text("menu.ctxPadHit"));
  }
  appendContextHeader(menu, IBOM.i18n.text("menu.ctxNoNetTitle"), lines);
}

// 机械孔态：无电气网络。文案不出现「焊盘」二字，动作只留视图区。
function buildHoleMenu(menu, hole, layer) {
  if (!hole) return;
  var lines = [];
  if (hole.ref) lines.push(IBOM.i18n.text("menu.ctxRef") + " " + hole.ref);
  if (hole.number) lines.push("#" + hole.number);
  for (var fp of pcbdata.footprints) {
    if (fp.ref !== hole.ref) continue;
    for (var p of fp.pads) {
      if (netKeyForPad(p) !== null) continue;
      if (Math.abs(p.pos[0] - hole.x) >= 1e-6 || Math.abs(p.pos[1] - hole.y) >= 1e-6) continue;
      var d = p.drillsize && p.drillsize[0];
      if (d > 0) lines.push(IBOM.i18n.text("menu.ctxNpthDrill") + " " + Number(d.toFixed(4)));
      break;
    }
    if (lines.length) break;
  }
  lines.push(IBOM.i18n.text("menu.ctxNoElectricalNet"));
  appendContextHeader(menu, IBOM.i18n.text("menu.ctxNpthTitle"), lines);
}

// 元件态：合并→元件组（规格/封装/数量），展开→位号/规格/封装。
function buildFootprintsMenu(menu, indexes, layerdict, host) {
  var allRefs = null;
  var seen = new Set();
  for (var i of indexes) {
    var refs = IBOM.bom.refsForFootprintIndex(i);
    for (var r of refs) {
      if (!seen.has(r[1])) { seen.add(r[1]); (allRefs || (allRefs = [])).push(r); }
    }
  }
  var info = IBOM.bom.describeRefs(allRefs);
  if (!info) return;
  var grouped = IBOM.state.settings.bommode === "grouped";
  var title = grouped
    ? IBOM.i18n.text("menu.ctxGroup") + " ×" + info.quantity
    : IBOM.i18n.text("menu.ctxRef") + " " + info.labels.join(", ");
  var lines = [];
  if (grouped) lines.push(IBOM.i18n.text("menu.ctxRefs") + " " + info.labels.slice(0, 5).join(", ") +
    (info.labels.length > 5 ? "…" : ""));
  if (info.value) lines.push(IBOM.i18n.text("menu.ctxValue") + " " + info.value);
  if (info.footprint) lines.push(IBOM.i18n.text("menu.ctxFootprint") + " " + info.footprint);
  if (grouped) lines.push(IBOM.i18n.text("menu.ctxQuantity") + " " + info.quantity);
  // 显示只列前 5 个位号，复制必须给全量；两数组逐行对应。
  var copyLines = lines.slice();
  if (grouped) copyLines[0] = IBOM.i18n.text("menu.ctxRefs") + " " + info.labels.join(", ");
  appendContextHeader(menu, title, lines, copyLines);

  // 勾选列：一级常显「配置前两项 + 已勾/部分勾的列」，按配置顺序去重；
  // 其余列从「更多…」进入。一级/二级共用 buildCheckMenuItem（真三态 checkbox）。
  if (IBOM.state.settings.checkboxes.length) {
    var boxes = IBOM.state.settings.checkboxes;
    var primary = IBOM.state.settings.markWhenChecked;
    var shown = [];
    boxes.forEach(function (n, i) {
      if (i < 2 || IBOM.bom.getCheckboxState(n, info.refs) !== "unchecked") shown.push(n);
    });
    shown.forEach(function (name) {
      menu.appendChild(buildCheckMenuItem(
        function () {
          return { state: IBOM.bom.getCheckboxState(name, info.refs),
            label: name, isPrimary: name === primary };
        },
        function () {
          var st = IBOM.bom.getCheckboxState(name, info.refs);
          IBOM.bom.setRefsCheckboxState(name, info.refs, st !== "checked");
          refreshContextChecks(); // 保持菜单打开，连续勾选
        }));
    });
    menu.appendChild(buildCheckboxSubmenu(info.refs, host));
  }
}

// 视图区：所有态共有。框选适应由顶栏/Shift 拖拽触发，右键无已存矩形，不放。
// 空白态没有其它内容，分隔线会变成多余的顶线——有内容时才分隔。
function appendContextViewItems(menu, layerdict) {
  if (menu.children.length) menu.appendChild(contextDivider());
  menu.appendChild(contextAction(IBOM.i18n.text("menu.fitWindow"), function () {
    hideContextMenu();
    fitWindow(layerdict);
  }));
}

// 复制图标：Ant 风格线性图标（两页叠放），与项目其它 inline svg 一致。
function contextCopyIcon() {
  var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  var back = document.createElementNS("http://www.w3.org/2000/svg", "rect");
  back.setAttribute("x", "5"); back.setAttribute("y", "5");
  back.setAttribute("width", "9"); back.setAttribute("height", "9");
  back.setAttribute("rx", "1.5");
  var front = document.createElementNS("http://www.w3.org/2000/svg", "path");
  front.setAttribute("d", "M11 3.5H4.5A1.5 1.5 0 0 0 3 5v6.5");
  svg.appendChild(back);
  svg.appendChild(front);
  return svg;
}

// 一行可复制信息：hover 出复制按钮，点击整行/按钮都复制该行文本。
// stopPropagation 防止 pointerdown 触发菜单外部关闭、或行点击冒泡成菜单动作。
function contextCopyRow(text, textClass, fullTextGetter) {
  var row = document.createElement("div");
  row.className = "ctx-copy-row";
  var body = document.createElement("div");
  body.className = "ctx-copy-row-text " + textClass;
  body.textContent = text;
  var btn = document.createElement("button");
  btn.type = "button";
  btn.className = "ctx-copy-btn";
  btn.setAttribute("aria-label", IBOM.i18n.text("menu.ctxCopyInfo"));
  btn.setAttribute("data-ant-tip", IBOM.i18n.text("menu.ctxCopyInfo"));
  btn.appendChild(contextCopyIcon());
  function doCopy(e) {
    e.stopPropagation();
    copyContextText(fullTextGetter ? fullTextGetter() : text);
  }
  btn.addEventListener("click", doCopy);
  row.addEventListener("click", doCopy);
  row.appendChild(body);
  row.appendChild(btn);
  return row;
}

function appendContextHeader(menu, title, lines, copyLines) {
  var header = document.createElement("div");
  header.className = "ctx-header";
  var src = copyLines || lines;
  // 标题点击复制全部信息；每行点击复制该行（复制源与显示源可不同）。
  var fullText = [title].concat(src).join("\n");
  header.appendChild(contextCopyRow(title, "ctx-header-title", function () { return fullText; }));
  for (var i = 0; i < lines.length; i++) {
    (function (full) {
      header.appendChild(contextCopyRow(lines[i], "ctx-header-line", function () { return full; }));
    })(src[i]);
  }
  menu.appendChild(header);
  menu.appendChild(contextDivider());
}

function contextDivider() {
  return IBOM.ui.divider("ctx-divider");
}

function contextAction(label, onClick, selected) {
  var item = document.createElement("div");
  item.className = "ant-dropdown-menu-item" + (selected ? " ant-dropdown-menu-itemSelected" : "");
  item.setAttribute("role", "menuitem");
  if (selected) item.setAttribute("aria-selected", "true");
  item.tabIndex = -1;
  item.textContent = label;
  item.addEventListener("click", function (e) { e.stopPropagation(); onClick(); });
  return item;
}

// 公共菜单勾选项 = IBOM.ui.createItem 的右键宿主适配：
// getView() 仍返回 {state, label, isPrimary}，转成公共层的 {state,label,hint}；
// 宿主差异只有 Ant Menu 的整行类名与「点击后原地刷新、不关菜单」。
function buildCheckMenuItem(getView, onClick) {
  var inst = IBOM.ui.createItem(function () {
    var v = getView();
    return {
      state: v.state,
      label: v.label,
      hint: v.isPrimary ? IBOM.i18n.text("menu.ctxPrimary") : ""
    };
  }, function (e) {
    e.stopPropagation();
    onClick();
  }, {
    className: "ant-dropdown-menu-item ctx-check-item",
    wrapperClass: "ctx-checkbox-wrapper",
    inputClass: "ctx-check-input",
    labelClass: "ctx-check-label"
  });
  ctxCheckRefreshers.push(inst.apply);
  return inst.el;
}

// 勾选后原地刷新所有 checkbox 项（含二级的「全选」文案与三态），不重建、不关闭菜单，
// 保留二级展开态、菜单位置与焦点——连续勾选多个列时不会闪退。
function refreshContextChecks() {
  for (var fn of ctxCheckRefreshers) fn();
}

// 全部勾选列的聚合三态，用于「更多…」首项的全选/取消全选。
function aggregateCheckboxState(refs) {
  var boxes = IBOM.state.settings.checkboxes;
  var hasChecked = false, hasUnchecked = false;
  boxes.forEach(function (n) {
    var s = IBOM.bom.getCheckboxState(n, refs);
    if (s === "checked") hasChecked = true;
    else if (s === "unchecked") hasUnchecked = true;
    // indeterminate 同时算作「有勾有未勾」，落入 mixed。
    else { hasChecked = true; hasUnchecked = true; }
  });
  if (hasChecked && hasUnchecked) return "indeterminate";
  if (hasChecked) return "checked";
  return "unchecked";
}

// 动态勾选列二级菜单：hover/键盘展开；markWhenChecked（标记列）置顶并加文字标注。
// 子层不嵌在主菜单里——主菜单 overflow-y:auto 会裁剪绝对定位浮层；挂到
// #topmostdiv 与项目其它浮层一致，fixed + JS 坐标，避免被裁切。
function buildCheckboxSubmenu(refs, host) {
  var trigger = document.createElement("div");
  trigger.className = "ant-dropdown-menu-item ctx-submenu-trigger";
  trigger.setAttribute("role", "menuitem");
  trigger.setAttribute("aria-haspopup", "menu");
  trigger.setAttribute("aria-expanded", "false");
  var label = document.createElement("span");
  label.textContent = IBOM.i18n.text("menu.ctxCheckTo");
  var arrow = document.createElement("span");
  arrow.className = "ctx-submenu-arrow";
  arrow.textContent = "\u203A";
  trigger.appendChild(label);
  trigger.appendChild(arrow);

  var sub = document.createElement("div");
  sub.className = "ctx-submenu ant-dropdown";
  sub.id = "canvas-context-submenu";
  sub.setAttribute("role", "menu");

  // 首项：全选/取消全选。文案随聚合三态切换，点击取反（全选↔取消全选）。
  sub.appendChild(buildCheckMenuItem(function () {
    var s = aggregateCheckboxState(refs);
    return {
      state: s,
      label: s === "checked" ? IBOM.i18n.text("menu.ctxUnselectAll") : IBOM.i18n.text("menu.ctxSelectAll"),
      isPrimary: false
    };
  }, function () {
    IBOM.bom.setRefsAllCheckboxes(refs, aggregateCheckboxState(refs) !== "checked");
    refreshContextChecks();
  }));
  sub.appendChild(contextDivider());

  var names = IBOM.state.settings.checkboxes.slice();
  var primary = IBOM.state.settings.markWhenChecked;
  if (primary) names = [primary].concat(names.filter(function (n) { return n !== primary; }));
  for (var name of names) {
    sub.appendChild(buildCheckMenuItem(
      function (n) {
        return function () {
          return {
            state: IBOM.bom.getCheckboxState(n, refs),
            label: n, isPrimary: n === primary
          };
        };
      }(name),
      function (n) {
        return function () {
          var st = IBOM.bom.getCheckboxState(n, refs);
          IBOM.bom.setRefsCheckboxState(n, refs, st !== "checked");
          refreshContextChecks(); // 保持菜单打开，连续勾选
        };
      }(name)));
  }
  host.appendChild(sub);

  var closeTimer = null;
  function open() {
    clearTimeout(closeTimer);
    sub.classList.add("open");
    trigger.setAttribute("aria-expanded", "true");
    placeContextSubmenu(trigger, sub);
  }
  function closeNow() {
    clearTimeout(closeTimer);
    sub.classList.remove("open");
    trigger.setAttribute("aria-expanded", "false");
  }
  function closeSoon() {
    clearTimeout(closeTimer);
    closeTimer = setTimeout(closeNow, 150);
  }
  trigger.addEventListener("mouseenter", open);
  trigger.addEventListener("mouseleave", closeSoon);
  trigger.addEventListener("focus", open);
  trigger.addEventListener("blur", function (e) {
    if (sub.contains(e.relatedTarget)) { clearTimeout(closeTimer); return; }
    closeSoon();
  });
  sub.addEventListener("mouseenter", function () { clearTimeout(closeTimer); });
  sub.addEventListener("mouseleave", closeNow);
  // 主菜单滚动时同步子层坐标（fixed 相对视口，不随滚动自动移动）。
  var parentMenu = trigger.closest(".canvas-context-menu");
  if (parentMenu) parentMenu.addEventListener("scroll", function () {
    if (sub.classList.contains("open")) placeContextSubmenu(trigger, sub);
  });
  return trigger;
}

// 二级菜单固定坐标：右侧空间不足则向左翻转，再夹到视口内。
function placeContextSubmenu(trigger, sub) {
  var r = trigger.getBoundingClientRect();
  var w = sub.offsetWidth || 168;
  var h = sub.offsetHeight || 120;
  var vw = window.innerWidth, vh = window.innerHeight;
  var left = r.right + 4;
  if (left + w + 4 > vw) left = r.left - w - 4;
  left = Math.max(4, Math.min(left, vw - w - 4));
  var top = Math.max(4, Math.min(r.top - 4, vh - h - 4));
  sub.style.left = left + "px";
  sub.style.top = top + "px";
}

// 复用公共剪贴板入口：file:// 下 Clipboard API 不可用时回退 execCommand。
function copyContextText(text) {
  IBOM.util.copyText(text);
}

// 视口避让：先量后放；溢出右/下边界时反向翻转，仍越界则夹到视口内。
function placeContextMenu(menu, x, y) {
  var w = menu.offsetWidth, h = menu.offsetHeight;
  var vw = window.innerWidth, vh = window.innerHeight;
  var left = x + w + 4 <= vw ? x + 2 : Math.max(4, x - w - 2);
  var top = y + h + 4 <= vh ? y + 2 : Math.max(4, Math.min(y, vh - h - 4));
  menu.style.left = left + "px";
  menu.style.top = top + "px";
}

function ctxFocusables() {
  var menu = document.getElementById("canvas-context-menu");
  if (!menu) return [];
  var sel = '.ant-dropdown-menu-item[role="menuitem"], ' +
    '.ant-dropdown-menu-item[role="menuitemcheckbox"]';
  var nodes = Array.prototype.slice.call(menu.querySelectorAll(sel));
  // 二级层与主菜单同级；仅在展开时把它的项并入键盘顺序（trigger 之后）。
  var sub = document.getElementById("canvas-context-submenu");
  if (sub && sub.classList.contains("open")) {
    nodes = nodes.concat(Array.prototype.slice.call(sub.querySelectorAll(sel)));
  }
  return nodes.filter(function (el) { return el.getClientRects().length > 0; });
}

function setCtxFocus(index) {
  var items = ctxFocusables();
  if (!items.length) return;
  ctxMenuFocusIndex = (index + items.length) % items.length;
  items[ctxMenuFocusIndex].focus();
}

function onContextMenuKeydown(e) {
  var menu = document.getElementById("canvas-context-menu");
  if (!menu) return;
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    // 颜色面板先于菜单关闭；面板自身的文档级 handler 被此处 stopPropagation 拦住。
    var cp = IBOM.ui.activeColorPicker && IBOM.ui.activeColorPicker();
    if (cp && cp.el.classList.contains("open")) { cp.close(); return; }
    hideContextMenu();
    return;
  }
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    e.stopPropagation();
    setCtxFocus(ctxMenuFocusIndex + (e.key === "ArrowDown" ? 1 : -1));
  } else if (e.key === "Enter" && ctxMenuFocusIndex >= 0) {
    var items = ctxFocusables();
    if (items[ctxMenuFocusIndex]) {
      e.preventDefault();
      e.stopPropagation();
      items[ctxMenuFocusIndex].click();
    }
  }
}

function onDocPointerDownForMenu(e) {
  var menu = document.getElementById("canvas-context-menu");
  var sub = document.getElementById("canvas-context-submenu");
  var cp = IBOM.ui.activeColorPicker && IBOM.ui.activeColorPicker();
  if (menu && !menu.contains(e.target) && !(sub && sub.contains(e.target)) &&
      !(cp && cp.el.contains(e.target))) {
    hideContextMenu();
  }
}

function hideContextMenu() {
  var menu = document.getElementById("canvas-context-menu");
  if (menu) menu.remove();
  var sub = document.getElementById("canvas-context-submenu");
  if (sub) sub.remove();
  // 右键面板属于本次菜单实例：先 close 摘掉文档监听，再从 DOM 移除。
  var cp = IBOM.ui.activeColorPicker && IBOM.ui.activeColorPicker();
  if (cp && cp.el.classList.contains("ctx-color-picker")) cp.close();
  document.querySelectorAll(".ant-color-picker-float.ctx-color-picker").forEach(function (el) {
    el.remove();
  });
  ctxMenuFocusIndex = -1;
  document.removeEventListener("pointerdown", onDocPointerDownForMenu, true);
  document.removeEventListener("keydown", onContextMenuKeydown, true);
}

function handleMouseWheel(e, layerdict) {
  e.preventDefault();
  e.stopPropagation();
  fixPointerOffset(e, layerdict);
  var t = layerdict.transform;
  var wheeldelta = e.deltaY;
  if (e.deltaMode == 1) {
    // FF only, scroll by lines
    wheeldelta *= 30;
  } else if (e.deltaMode == 2) {
    wheeldelta *= 300;
  }
  var m = Math.pow(1.1, -wheeldelta / 40);
  // Limit amount of zoom per tick.
  if (m > 2) {
    m = 2;
  } else if (m < 0.5) {
    m = 0.5;
  }
  t.zoom *= m;
  var zoomd = (1 - m) / t.zoom;
  t.panx += devicePixelRatio * e.offsetX * zoomd;
  t.pany += devicePixelRatio * e.offsetY * zoomd;
  requestRender(_renderKey(layerdict), "full");  // 连续滚轮：同帧只画最后一次
}

function addMouseHandlers(div, layerdict) {
  div.addEventListener("pointerdown", function(e) {
    handlePointerDown(e, layerdict);
  });
  div.addEventListener("pointermove", function(e) {
    handlePointerMove(e, layerdict);
  });
  div.addEventListener("pointerup", function(e) {
    handlePointerUp(e, layerdict);
  });
  var pointerleave = function(e) {
    handlePointerLeave(e, layerdict);
  }
  div.addEventListener("pointercancel", function (e) {
    handlePointerCancel(e, layerdict);
  });
  div.addEventListener("pointerleave", pointerleave);
  div.addEventListener("pointerout", pointerleave);

  div.onwheel = function(e) {
    handleMouseWheel(e, layerdict);
  }
  for (var element of [div, layerdict.bg, layerdict.fab, layerdict.silk, layerdict.highlight]) {
    element.addEventListener("contextmenu", function(e) {
      openContextMenu(e, layerdict);
    }, false);
  }
}

function setRedrawOnDrag(value) {
  IBOM.state.settings.redrawOnDrag = value;
  IBOM.storage.write("redrawOnDrag", value);
}

// Ant Slider 填充段进度：把原生 range 的 value 映射为 0..100%，
// 写入该 input 的 --ant-slider-progress，供 CSS ::after 渲染主色填充段。
function syncSliderProgress(input) {
  if (!input) return;
  var min = parseFloat(input.min) || 0;
  var max = parseFloat(input.max) || 100;
  var v = parseFloat(input.value);
  if (!isFinite(v)) v = min;
  var pct = max === min ? 0 : ((v - min) / (max - min)) * 100;
  input.style.setProperty("--ant-slider-progress", pct.toFixed(2) + "%");
}

function setBoardRotation(value) {
  IBOM.state.settings.boardRotation = value * 5;
  IBOM.storage.write("boardRotation", IBOM.state.settings.boardRotation);
  document.getElementById("rotationDegree").textContent = IBOM.state.settings.boardRotation;
  syncSliderProgress(document.getElementById("boardRotation"));
  requestRender("all", "size");
}

// 每项文字标签独立的字号比例。
function setLabelRatio(which, value) {
  var key = "labelRatio" + which;
  if (!(key in IBOM.state.settings)) return;
  var v = parseFloat(value);
  if (!isFinite(v)) v = 0.4;
  v = Math.max(0.05, Math.min(0.8, v));
  IBOM.state.settings[key] = v;
  IBOM.storage.write(key, v);
  var el = document.getElementById("labelRatio" + which + "Value");
  if (el) el.textContent = Math.round(v * 100);
  syncSliderProgress(document.getElementById("labelRatio" + which));
  if (IBOM.state.allcanvas) requestRender("all", "size");
}

// ---- 用户自定义画布颜色 ----------------------------------------------------
// customColors 按主题分两桶：{light:{--var:color}, dark:{...}}。
// 全部板图令牌都有浅/深两套 CSS 值，用户色按主题分桶独立保存。
// 参考 MDN「CSS 自定义属性继承/var() 回退」与 light-dark() 的双值思路：
// 这里用 class + JS 分桶而非 light-dark()，因为项目已有主题切换类与
// storage 持久化，且色值要能被颜色面板读写。
var THEME_COLOR_VARS = {
  "--pcb-surface": 1, "--pcb-edge": 1, "--pcb-copper": 1,
  "--pcb-zone": 1, "--pcb-zone-hi": 1, "--pcb-pad": 1, "--pcb-hole": 1,
  "--pcb-hole-edge": 1, "--pcb-via-hole": 1, "--pcb-dnp": 1,
  "--pcb-silk-edge": 1, "--pcb-silk-polygon": 1, "--pcb-silk-text": 1,
  "--pcb-fab-edge": 1, "--pcb-fab-polygon": 1, "--pcb-fab-text": 1,
  "--pcb-ref": 1, "--pcb-value": 1, "--pcb-pad-number": 1,
  "--pcb-pin1": 1, "--pcb-selected": 1, "--pcb-track-hi": 1,
  "--pcb-pad-hi": 1, "--pcb-marked": 1
};
function isThemeColorVar(name) { return !!THEME_COLOR_VARS[name]; }
function currentColorTheme() {
  var root = document.getElementById("topmostdiv");
  return root && root.classList.contains("dark") ? "dark" : "light";
}
function colorBuckets() {
  var all = IBOM.state.settings.customColors;
  if (!all.light) all.light = {};
  if (!all.dark) all.dark = {};
  return all;
}

// 主题色在初始化时一次性快照为 JS 值。运行中再读 CSS 变量会在 root 换
// class / 写 inline 色后强制整页样式重算（大板 1.5 万节点可达 0.6s），
// 绘制与色块同步一律走这里的缓存；用户覆盖由 colorBuckets 即时叠加。
var _themeColorDefaults = null;
function readThemeVars(root) {
  var cs = getComputedStyle(root);
  var out = {};
  for (var i = 0; i < cs.length; i++) {
    var name = cs[i];
    if (name && name.charAt(0) === "-" && name.charAt(1) === "-") {
      out[name] = cs.getPropertyValue(name).trim();
    }
  }
  return out;
}
function initThemeColorCache() {
  if (_themeColorDefaults) return;
  var root = document.getElementById("topmostdiv");
  if (!root) return;
  // initRender 早于 applyCustomColors；仍防御性摘掉旧 inline 覆盖，确保快照是 CSS 默认值。
  var saved = {};
  for (var i = 0; i < root.style.length; i++) {
    var n = root.style[i];
    if (n && n.charAt(0) === "-" && n.charAt(1) === "-") saved[n] = root.style.getPropertyValue(n);
  }
  for (var n in saved) root.style.removeProperty(n);
  var wasDark = root.classList.contains("dark");
  root.classList.remove("dark");
  var light = readThemeVars(root);
  root.classList.add("dark");
  var dark = readThemeVars(root);
  if (!wasDark) root.classList.remove("dark");
  for (var n in saved) root.style.setProperty(n, saved[n]);
  _themeColorDefaults = {light: light, dark: dark};
}
function themeColor(name) {
  var theme = currentColorTheme();
  var custom = colorBuckets()[theme][name];
  if (custom) return String(custom).trim();
  var defaults = _themeColorDefaults && _themeColorDefaults[theme];
  return defaults && defaults[name] ? defaults[name] : "";
}

// 清掉 inline 覆盖，让 themeColor 回落到当前主题的 CSS 快照。
function removeInlineColors(root, keys) {
  if (!root) return;
  for (var key of keys) root.style.removeProperty(key);
}

function applyCustomColors() {
  var root = document.getElementById("topmostdiv");
  if (!root) return;
  var all = colorBuckets();
  var theme = currentColorTheme();
  var enabled = IBOM.state.settings.colorEnabled || {};
  var names = {};
  for (var n in all.light) names[n] = 1;
  for (var m in all.dark) names[m] = 1;
  for (var name in names) {
    root.style.removeProperty(name);
    var color = all[theme][name];
    if (color && enabled[name] !== false) root.style.setProperty(name, color);
  }
  // netlist 表格的「未覆盖网络」色块以 --pcb-copper 为默认色。
  // 改色/切主题后原地同步这些色块；netColors 里的显式覆盖保持不变。
  if (IBOM.bom && IBOM.bom.syncDefaultNetColors) IBOM.bom.syncDefaultNetColors();
}

/** 设置自定义颜色：每项颜色独立，没有父项联动。
 *  右键恢复默认（color=null）清掉两桶覆盖，回落到当前主题令牌色。 */
function setCustomColor(vars, color) {
  var list = Array.isArray(vars) ? vars : [vars];
  var all = colorBuckets();
  var theme = currentColorTheme();
  var targets = {};
  for (var name of list) {
    targets[name] = isThemeColorVar(name) ? [theme] : ["light", "dark"];
  }
  for (var key of list) {
    for (var bucket of targets[key]) {
      if (color == null || color === "") delete all[bucket][key];
      else all[bucket][key] = color;
    }
  }
  IBOM.storage.write("customColors", JSON.stringify(all));
  // 从两桶删除后 applyCustomColors 的 union 不再包含它，
  // 这里必须直接清掉可能残留的 inline 覆盖。
  if (color == null || color === "") {
    removeInlineColors(document.getElementById("topmostdiv"), list);
  }
  applyCustomColors();
  syncColorSwatches();
  if (IBOM.state.allcanvas) requestRender("all", "size");
}

/** 颜色行开关：控制该颜色覆盖是否生效；关闭时回落到主题/父令牌色，
 *  但保留用户已选的色值，重新打开立即恢复。深浅共用同一开关状态。 */
function setColorEnabled(vars, value) {
  var list = Array.isArray(vars) ? vars : (String(vars || "").split(",").filter(Boolean));
  var enabled = IBOM.state.settings.colorEnabled || (IBOM.state.settings.colorEnabled = {});
  var on = value === true || value === "true" || value === "on";
  for (var name of list) enabled[name] = on;
  IBOM.storage.write("colorEnabled", JSON.stringify(enabled));
  if (!on) removeInlineColors(document.getElementById("topmostdiv"), list);
  applyCustomColors();
  syncColorSwatches();
  if (IBOM.state.allcanvas) requestRender("all", "size");
}

// 色块 UI 与 state 同步的唯一入口；util.js 注册 swatch 刷新函数后即可单向调用。
var colorSwatchSync = null;
function registerColorSwatchSync(fn) { colorSwatchSync = fn; }
function syncColorSwatches() { if (colorSwatchSync) colorSwatchSync(); }

function setOffsetBackRotation(value) {
  IBOM.state.settings.offsetBackRotation = value;
  IBOM.storage.write("offsetBackRotation", value);
  renderNow("all", "size");
}

function initRender() {
  initThemeColorCache();
  IBOM.state.allcanvas = {
    front: {
      transform: {
        x: 0,
        y: 0,
        s: 1,
        panx: 0,
        pany: 0,
        zoom: 1,
      },
      pointerStates: {},
      anotherPointerTapped: false,
      bg: document.getElementById("F_bg"),
      fab: document.getElementById("F_fab"),
      silk: document.getElementById("F_slk"),
      highlight: document.getElementById("F_hl"),
      layer: "F",
    },
    back: {
      transform: {
        x: 0,
        y: 0,
        s: 1,
        panx: 0,
        pany: 0,
        zoom: 1,
      },
      pointerStates: {},
      anotherPointerTapped: false,
      bg: document.getElementById("B_bg"),
      fab: document.getElementById("B_fab"),
      silk: document.getElementById("B_slk"),
      highlight: document.getElementById("B_hl"),
      layer: "B",
    }
  };
  addMouseHandlers(document.getElementById("frontcanvas"), IBOM.state.allcanvas.front);
  addMouseHandlers(document.getElementById("backcanvas"), IBOM.state.allcanvas.back);
}

  // 对外 API：ibom.js / util.js / ibom.html 经 IBOM.render.* 调用。
  return {
    initRender: initRender,
    // 两个统一入口：连续输入用 requestRender 合帧，离散交互用 renderNow 落地。
    requestRender: requestRender,
    renderNow: renderNow,
    drawFootprints: drawFootprints,
    setBoardRotation: setBoardRotation,
    setLabelRatio: setLabelRatio,
    applyCustomColors: applyCustomColors,
    themeColor: themeColor,
    setCustomColor: setCustomColor,
    setColorEnabled: setColorEnabled,
    isThemeColorVar: isThemeColorVar,
    registerColorSwatchSync: registerColorSwatchSync,
    syncColorSwatches: syncColorSwatches,
    syncSliderProgress: syncSliderProgress,
    setRedrawOnDrag: setRedrawOnDrag,
    setOffsetBackRotation: setOffsetBackRotation,
    fitWindow: fitWindow,
    centerOnFootprints: centerOnFootprints,
    centerOnNet: centerOnNet,
    // 只读快照：供回归测试确认同帧 dirty 合并未被降级（size 不得被 full 覆盖）。
    pendingRenderStates: function () { return Object.assign({}, _pendingRender); },
    recalcLayerScale: recalcLayerScale,
    prepareLayer: prepareLayer,
    clearCanvas: clearCanvas,
    drawBackground: drawBackground,
    drawHighlightsOnLayer: drawHighlightsOnLayer,
    drawPadNumbers: drawPadNumbers,
    padNumberLayout: padNumberLayout,
    pointWithinPad: pointWithinPad,
    screenToBoard: screenToBoard,
    NO_NET_COPPER: NO_NET_COPPER,
    padHasCopper: padHasCopper,
    netKeyForPad: netKeyForPad,
    isHighlightGroup: isHighlightGroup,
    isValidNet: isValidNet,
    holeHitScan: holeHitScan,
    netHitScan: netHitScan,
    bboxHitScan: bboxHitScan,
    scanPointer: scanPointer,
    invalidateHitIndex: invalidateHitIndex,
    setHitScanMode: function (enabled) { hitIndexEnabled = !!enabled; },
    resolveHitIndexes: resolveHitIndexes,
    refreshContextChecks: refreshContextChecks,
    openContextMenu: openContextMenu,
    showContextMenu: showContextMenu,
    hideContextMenu: hideContextMenu,
  };
})();
