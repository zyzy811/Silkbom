import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

// pure.js is a browser global script; load it into a clean VM context so the
// Node tests exercise exactly the file injected into the delivered HTML.
const purePath = fileURLToPath(new URL("../../../assets/ibom/pure.js", import.meta.url));
const sandbox = {};
vm.createContext(sandbox);
vm.runInContext(readFileSync(purePath, "utf8"), sandbox, { filename: purePath });
const pure = sandbox.IBOM.pure;

// Values returned from the VM realm have a different prototype; normalise
// through JSON so deepStrictEqual compares shape, not realm identity.
const plain = (value) => JSON.parse(JSON.stringify(value));

test("parseCheckboxList keeps order, drops blanks and trims whitespace", () => {
  assert.deepEqual(plain(pure.parseCheckboxList("")), []);
  assert.deepEqual(plain(pure.parseCheckboxList("   ")), []);
  assert.deepEqual(plain(pure.parseCheckboxList(" 已焊接 , , 空贴 ")), ["已焊接", "空贴"]);
  assert.deepEqual(plain(pure.parseCheckboxList("Mark,Done,mark")), ["Mark", "Done", "mark"]);
});

test("parseLookupField resolves aliases and keeps unknown prefixes as keyword", () => {
  assert.deepEqual(plain(pure.parseLookupField("")), { field: null, keyword: "" });
  assert.deepEqual(plain(pure.parseLookupField("C181")), { field: null, keyword: "c181" });
  assert.deepEqual(plain(pure.parseLookupField("封装:SOT223")), {
    field: "Footprint", keyword: "sot223"
  });
  assert.deepEqual(plain(pure.parseLookupField("规格：1nF")), {
    field: "Value", keyword: "1nf"
  });
  assert.deepEqual(plain(pure.parseLookupField("位号 : C18")), {
    field: "References", keyword: "c18"
  });
  assert.deepEqual(plain(pure.parseLookupField("unknown:C18")), {
    field: null, keyword: "unknown:c18"
  });
});

function baseState() {
  return {
    bommode: "grouped",
    canvaslayout: "FB",
    bomlayout: "left-right",
    columnOrder: ["checkboxes", "References"],
    hiddenColumns: ["Value"],
    language: "zh-CN",
    highlightRowOnClick: true
  };
}

function baseView() {
  return {
    sortColumn: "References",
    sortOrder: "asc",
    reflookup: "c18",
    assemblyFilter: new Set(["SMT", "DIP"])
  };
}

test("bomStructureKey is deterministic and normalizes assembly filter order", () => {
  const a = pure.bomStructureKey(baseState(), baseView());
  const b = pure.bomStructureKey(baseState(), {
    ...baseView(), assemblyFilter: new Set(["DIP", "SMT"])
  });
  assert.equal(a, b);
  assert.equal(typeof a, "string");
  assert.ok(a.length > 0);
});

test("bomStructureKey changes only on structure fields", () => {
  const state = baseState();
  const view = baseView();
  const base = pure.bomStructureKey(state, view);

  const cases = [
    [{ ...state, bommode: "ungrouped" }, view],
    [{ ...state, canvaslayout: "F" }, view],
    [{ ...state, bomlayout: "bom-only" }, view],
    [{ ...state, columnOrder: ["References", "checkboxes"] }, view],
    [{ ...state, hiddenColumns: [] }, view],
    [{ ...state, language: "en" }, view],
    [state, { ...view, sortColumn: "Value" }],
    [state, { ...view, sortOrder: "desc" }],
    [state, { ...view, reflookup: "r1" }],
    [state, { ...view, assemblyFilter: new Set(["SMT"]) }]
  ];
  for (const [s, v] of cases) {
    assert.notEqual(pure.bomStructureKey(s, v), base);
  }

  // Row-event mode is intentionally not a structure field: events read the
  // live setting at dispatch time (tbody delegation).
  assert.equal(
    pure.bomStructureKey({ ...state, highlightRowOnClick: false }, view),
    base
  );
});

const newRefs = (csv) => vm.runInContext(`new Set(${JSON.stringify(csv ? csv.split(",").map(Number) : [])})`, sandbox);

test("applyCheckboxRefs adds/removes in place and serialises stably", () => {
  const refs = newRefs("1,3,5");
  assert.equal(pure.applyCheckboxRefs(refs, [2, 5], true), "1,3,5,2");
  assert.equal(pure.applyCheckboxRefs(refs, [3], false), "1,5,2");
  assert.equal(pure.applyCheckboxRefs(refs, [2, 3], false), "1,5");
});

test("applyCheckboxRefs is idempotent for repeated same-state writes", () => {
  const refs = newRefs("");
  assert.equal(pure.applyCheckboxRefs(refs, [7, 9], true), "7,9");
  assert.equal(pure.applyCheckboxRefs(refs, [7, 9], true), "7,9");
  assert.equal(pure.applyCheckboxRefs(refs, [7], false), "9");
  assert.equal(pure.applyCheckboxRefs(refs, [7], false), "9");
  assert.equal(pure.applyCheckboxRefs(refs, [9], false), "");
});

test("applyCheckboxRefs keeps insertion order and ignores duplicates", () => {
  const refs = newRefs("10,20");
  assert.equal(pure.applyCheckboxRefs(refs, [20, 30, 30], true), "10,20,30");
  assert.equal(Array.from(refs).join(","), "10,20,30");
});

test("escapeHtml escapes every HTML-sensitive character", () => {
  assert.equal(pure.escapeHtml('a&b<c>d"e\'f'), "a&amp;b&lt;c&gt;d&quot;e&#39;f");
  assert.equal(pure.escapeHtml(123), "123");
});

test("highlightKeyword escapes text and marks every case-insensitive hit", () => {
  assert.equal(pure.highlightKeyword("<C181>", ""), "&lt;C181&gt;");
  assert.equal(pure.highlightKeyword("c181,C181", "C18"),
    '<mark class="highlight">c18</mark>1,<mark class="highlight">C18</mark>1');
  assert.equal(pure.highlightKeyword("SOT-23", "missing"), "SOT-23");
});

test("matchesRef covers exact, fuzzy, field-prefixed and hidden-field modes", () => {
  // fieldValues mirrors pcbdata.bom.fields: { footprintIndex: [Value, Footprint] }.
  // ref index must be > 0 here so a swapped row/column lookup cannot pass.
  const base = {
    exactRefMode: false, keyword: "opa", field: null,
    referencesVisible: true, fields: ["Value", "Footprint"], hiddenColumns: [],
    fieldValues: { 0: ["CON3", "2EDGR_5R08_3P"], 533: ["OPA388", "SSOP-8_6R00"] }
  };
  assert.equal(pure.matchesRef(["U16", 533], base), true);
  assert.equal(pure.matchesRef(["U16", 533], { ...base, keyword: "ssop" }), true);
  assert.equal(pure.matchesRef(["U16", 533], { ...base, keyword: "nomatch" }), false);
  assert.equal(pure.matchesRef(["J1", 0], { ...base, keyword: "con3" }), true);

  const exact = { ...base, exactRefMode: true, keyword: "u16" };
  assert.equal(pure.matchesRef(["U16", 533], exact), true);
  assert.equal(pure.matchesRef(["U1", 533], exact), false);
  assert.equal(pure.matchesRef(["OTHER", 533], exact), false);

  const byValue = { ...base, keyword: "opa", field: "Value" };
  assert.equal(pure.matchesRef(["U16", 533], byValue), true);
  const byFootprint = { ...base, keyword: "ssop", field: "Footprint" };
  assert.equal(pure.matchesRef(["U16", 533], byFootprint), true);
  assert.equal(pure.matchesRef(["U16", 533], { ...byFootprint, keyword: "opa" }), false);

  const hidden = {
    ...base, keyword: "opa", referencesVisible: false,
    hiddenColumns: ["References", "Value"]
  };
  assert.equal(pure.matchesRef(["U16", 533], hidden), false);
  // Field-prefixed lookup ignores hiddenColumns, so the same Value still matches.
  assert.equal(pure.matchesRef(["U16", 533], { ...hidden, field: "Value" }), true);
});

test("checkboxState derives checked, unchecked, indeterminate and empty", () => {
  assert.equal(pure.checkboxState(new Set([1, 2]), [1, 2]), "checked");
  assert.equal(pure.checkboxState(new Set([]), [1, 2]), "unchecked");
  assert.equal(pure.checkboxState(new Set([1]), [1, 2]), "indeterminate");
  assert.equal(pure.checkboxState(new Set([]), []), "checked");
});

test("mountTypeForRefs prefers padmounts and recognises plated TH fallback", () => {
  const refs = [["U1", 0]];
  const plated = { ref: "U1", pads: [{ type: "th", size: [10, 10], drillsize: [5, 5] }] };
  const npth = { ref: "U1", pads: [{ type: "th", size: [5, 5], drillsize: [5, 5] }] };
  const smd = { ref: "U1", pads: [{ type: "smd", size: [8, 4] }] };

  assert.equal(pure.isPlatedThroughPad(plated.pads[0]), true);
  assert.equal(pure.isPlatedThroughPad(npth.pads[0]), false);
  assert.equal(pure.isPlatedThroughPad(smd.pads[0]), false);
  assert.equal(pure.mountTypeForRefs(refs, [plated], null), "DIP");
  // NPTH 不是 DIP；但仍是有 pad 的元件，沿用旧口径回落到 SMT。
  assert.equal(pure.mountTypeForRefs(refs, [npth], null), "SMT");
  assert.equal(pure.mountTypeForRefs(refs, [smd], null), "SMT");
  assert.equal(pure.mountTypeForRefs(refs, [{ ref: "U1", pads: [] }], null), "");
  assert.equal(pure.mountTypeForRefs(refs, [smd], { U1: "DIP" }), "DIP");
});

test("findPrefixIndex returns the first row ending after y", () => {
  const prefix = [0, 10, 25, 60];
  assert.equal(pure.findPrefixIndex(prefix, 0), 0);
  assert.equal(pure.findPrefixIndex(prefix, 10), 1);
  assert.equal(pure.findPrefixIndex(prefix, 25), 2);
  assert.equal(pure.findPrefixIndex(prefix, 60), 3);
  assert.equal(pure.findPrefixIndex(prefix, 100), 3);
});

test("computeVirtualWindow handles empty, normal and filtered sequences", () => {
  assert.deepEqual(plain(pure.computeVirtualWindow([0], 0, 20, 0, 0)),
    { start: 0, end: -1, top: 0, bottom: 0 });

  // 边界口径沿用旧 vbFindInPrefix：prefix[i+1] <= y 视为已越过第 i 行。
  assert.deepEqual(plain(pure.computeVirtualWindow([0, 10, 20, 30, 40], 0, 20, 0, 0)),
    { start: 0, end: 2, top: 0, bottom: 10 });

  assert.deepEqual(plain(pure.computeVirtualWindow([0, 5, 20, 30], 10, 10, 0, 0)),
    { start: 1, end: 2, top: 5, bottom: 0 });

  assert.deepEqual(plain(pure.computeVirtualWindow([0, 10, 20, 30, 40], 0, 20, 10, 1)),
    { start: 0, end: 3, top: 0, bottom: 0 });
});
