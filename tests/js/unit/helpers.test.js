import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const purePath = fileURLToPath(new URL("../../../assets/ibom/pure.js", import.meta.url));
const sandbox = {};
vm.createContext(sandbox);
vm.runInContext(readFileSync(purePath, "utf8"), sandbox, { filename: purePath });
const pure = sandbox.IBOM.pure;
const plain = (value) => JSON.parse(JSON.stringify(value));

test("createUnits/parseValue cover RLC notation, prefixes and nulls", () => {
  const units = pure.createUnits();
  const cases = [
    ["4R7", "R1", { val: 4.7, unit: "r", extra: "" }],
    ["1k", "R1", { val: 1000, unit: "r", extra: "" }],
    ["10uF", "C1", { val: 1e-5, unit: "f", extra: "" }],
    ["2.2uH", "L1", { val: 2.2e-6, unit: "h", extra: "" }],
    ["1,000Ω", "R1", { val: 1000, unit: "r", extra: "" }],
    ["abc", "U1", null]
  ];
  for (const [text, ref, want] of cases) {
    const got = pure.parseValue(text, ref, units);
    if (want === null) {
      assert.equal(got, null, `${text}/${ref}`);
      continue;
    }
    assert.ok(Math.abs(got.val - want.val) <= Math.max(1e-12, Math.abs(want.val) * 1e-12),
      `${text}/${ref} val: ${got.val} != ${want.val}`);
    assert.equal(got.unit, want.unit, `${text}/${ref} unit`);
    assert.equal(got.extra || "", want.extra, `${text}/${ref} extra`);
  }
  assert.equal(pure.parseValue("10", "U1", units), null, "no inferable unit");
  // 残缺数值不能产出 NaN 对象，否则比较器失去反对称（cmp(x,x) === -1）。
  assert.equal(pure.parseValue(".", "R1", units), null, "incomplete number");
  assert.equal(pure.parseValue(".R", "R1", units), null, "incomplete alt number");
});

test("valueCompare orders null last then unit/val/extra", () => {
  const a = { val: 1, unit: "f", extra: "" };
  assert.equal(pure.valueCompare(null, null, "a", "b"), -1);
  assert.equal(pure.valueCompare(null, null, "b", "a"), 1);
  assert.equal(pure.valueCompare(a, null, "x", "x"), -1);
  assert.equal(pure.valueCompare(null, a, "x", "x"), 1);
  assert.equal(pure.valueCompare(a, { ...a, val: 2 }, "x", "x"), -1);
  assert.equal(pure.valueCompare(a, { ...a, extra: "x" }, "x", "x"), -1);
  assert.equal(pure.valueCompare(a, a, "x", "x"), 0);
});

test("color helpers round-trip literals and format alpha labels", () => {
  const white = pure.parseColorLiteral("#fff");
  assert.equal(pure.colorToCss({ ...white.hsv, a: white.a }), "#ffffff");
  assert.equal(pure.colorToCss({ h: 0, s: 1, b: 1, a: 0.5 }), "#ff000080");
  assert.equal(pure.formatColorLabel("#1677FFB5"), "#1677FF,71%");
  assert.equal(pure.formatColorLabel("rgb(22,119,255)"), "#1677FF");
  assert.equal(pure.parseColorLiteral("var(--x)"), null);
  assert.deepEqual(plain(pure.rgbToHsv(255, 0, 0)), { h: 0, s: 1, b: 1 });
});

test("geometry predicates handle degenerate segments and wrapped arcs", () => {
  assert.equal(pure.pointWithinDistanceToSegment(1, 0, 0, 0, 0, 0, 1.1), true);
  assert.equal(pure.pointWithinDistanceToSegment(2, 0, 0, 0, 0, 0, 1), false);
  assert.equal(pure.pointWithinDistanceToSegment(5, 6, 0, 0, 10, 10, 0.5), false);
  // 350°→10° 跨 0°，点 (1,0) 必须命中。
  assert.equal(pure.pointWithinDistanceToArc(1, 0, 0, 0, 1, 350, 10, 0.01), true);
  assert.equal(pure.pointWithinDistanceToArc(0, 1, 0, 0, 1, 350, 10, 0.01), false);
});

test("footprint bbox bounds and point test agree under rotation", () => {
  const bbox = { pos: [10, 20], relpos: [-5, -2], size: [10, 4], angle: 90 };
  const bounds = pure.footprintBBoxBounds(bbox);
  assert.deepEqual(plain(bounds), {
    minx: 8, maxx: 12, miny: 15, maxy: 25
  });
  assert.equal(pure.pointWithinFootprintBbox(9, 16, bbox), true);
  assert.equal(pure.pointWithinFootprintBbox(13, 20, bbox), false);
});

test("column width helpers clamp minima and keep total", () => {
  const widths = pure.preferredColumnWidths(
    ["num", "checkbox", "references", "value"], 400);
  assert.equal(widths[0], 44);
  assert.equal(widths[1], 26);
  assert.equal(widths[2], 140);
  const clamped = pure.clampColumnWidths([10, 10, 900, 10], [44, 46, 44, 44], 400);
  assert.equal(clamped.reduce((a, b) => a + b, 0), 400);
  assert.ok(clamped.every((w, i) => w >= [44, 46, 44, 44][i] - 1e-6));
  assert.deepEqual(plain(pure.clampColumnWidths([], [], 0)), []);
});

test("fallbackHash is stable and handles empty/unicode seeds", () => {
  assert.equal(pure.fallbackHash(""), "811c9dc50100");
  assert.equal(pure.fallbackHash("board-A"), pure.fallbackHash("board-A"));
  assert.notEqual(pure.fallbackHash("board-A"), pure.fallbackHash("board-B"));
  assert.equal(pure.fallbackHash("板A").length, 12);
});

test("parseCheckboxCsv accepts numeric indices and legacy ref names", () => {
  const byName = (name) => ({ U1: 0, C2: 3 })[name] ?? -1;
  assert.deepEqual(plain(pure.parseCheckboxCsv("1, C2, 99, U1, 1", byName)), [1, 3, 99, 0]);
  assert.deepEqual(plain(pure.parseCheckboxCsv("", byName)), []);
});

test("moveRowIndex is pure and rejects out-of-range moves", () => {
  const rows = [{ id: "a" }, { id: "b" }, { id: "c" }];
  assert.deepEqual(plain(pure.moveRowIndex(rows, "a", 2)).map(r => r.id), ["c", "b", "a"]);
  assert.equal(pure.moveRowIndex(rows, "a", -1), rows);
  assert.equal(pure.moveRowIndex(rows, "missing", 1), rows);
  assert.deepEqual(rows.map(r => r.id), ["a", "b", "c"]);
});

test("largestFittingPrefix binary-searches a monotonic height", () => {
  const height = (n) => n * 10;
  assert.equal(pure.largestFittingPrefix(6, height, 35), 3);
  assert.equal(pure.largestFittingPrefix(6, height, 100), 6);
  assert.equal(pure.largestFittingPrefix(6, height, 0), 1);
  assert.equal(pure.largestFittingPrefix(0, height, 100), 0);
});

test("nearestPadNumber picks the closest entry and tolerates empty input", () => {
  const entries = [["1", 0, 0], ["2", 3, 4]];
  assert.equal(pure.nearestPadNumber(entries, [3.1, 4]), "2");
  assert.equal(pure.nearestPadNumber(null, [0, 0]), "");
  assert.equal(pure.nearestPadNumber(entries, null), "");
});
