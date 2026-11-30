/* pcbdata 安全读取层：缺失字段返回空默认值而非抛错；返回值不深拷贝。
 * Rust 注入 font_data 供浏览器逐字绘制 BRD 文字；board_clip 为上游遗留字段、当前不注入。
 */
window.IBOM = window.IBOM || {};
window.IBOM.data = (function () {
  /* 顶层安全默认：pcbdata 可能整体缺失（极端情况）。 */
  function raw() {
    return (typeof pcbdata !== "undefined" && pcbdata) || {};
  }

  /* 数组/对象守卫：字段缺省返回空数组/空对象，避免 .length / for..of 崩溃。 */
  function arr(v) {
    return Array.isArray(v) ? v : [];
  }
  function obj(v) {
    return (v && typeof v === "object") ? v : {};
  }

  return {
    /* ---- 元数据 ---- */
    metadata: function () {
      return obj(raw().metadata);
    },
    title: function () {
      return this.metadata().title || "Silkbom";
    },
    revision: function () {
      return this.metadata().revision || "";
    },
    company: function () {
      return this.metadata().company || "";
    },
    date: function () {
      return this.metadata().date || "";
    },
    variant: function () {
      return this.metadata().variant || "";
    },
    ibomVersion: function () {
      return raw().ibom_version || "";
    },

    /* ---- 板框几何 ---- */
    edges: function () {
      return arr(raw().edges);
    },
    edgesBbox: function () {
      return raw().edges_bbox || null;
    },
    boardClip: function () {
      return raw().board_clip || null;
    },

    /* ---- 元件/封装 ---- */
    footprints: function () {
      return arr(raw().footprints);
    },
    footprint: function (i) {
      var f = this.footprints();
      return (i >= 0 && i < f.length && f[i]) ? f[i] : {};
    },

    /* ---- BOM ---- */
    bom: function () {
      return obj(raw().bom);
    },
    bomFields: function () {
      return obj(this.bom().fields);
    },
    bomGroup: function (face) {
      /* face: "F" | "B" | "both" */
      return arr(this.bom()[face]);
    },
    bomSkipped: function () {
      return arr(this.bom().skipped);
    },

    /* ---- 网络 ---- */
    nets: function () {
      return arr(raw().nets);
    },

    /* ---- 图形层（缺失字段安全默认，避免 for..of 崩溃） ---- */
    tracks: function () {
      return obj(raw().tracks);
    },
    tracksOn: function (layer) {
      return arr(this.tracks()[layer]);
    },
    zones: function () {
      return obj(raw().zones);
    },
    zonesOn: function (layer) {
      return arr(this.zones()[layer]);
    },
    drawings: function () {
      return obj(raw().drawings);
    },
    drawingsOn: function (group, layer) {
      /* group: "silkscreen" | "fabrication"; layer: "F" | "B" */
      var g = obj(this.drawings()[group]);
      return arr(g[layer]);
    },

    /* 字体表缺失时给空 glyph，避免 font_data[ch].w 崩溃。 */
    fontData: function () {
      return obj(raw().font_data);
    },
    glyph: function (ch) {
      var g = this.fontData()[ch];
      return g || { w: 0, l: [] };
    },
  };
})();
