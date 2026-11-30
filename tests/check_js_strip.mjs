// 校验 build.rs 的 JS 注释剥离与 acorn AST 口径一致：
// 除注释外不得改动任何字节（字符串、正则、模板、许可证头原样保留）。
// 用法: node tests/check_js_strip.mjs <OUT_DIR/ibom_min> <assets/ibom>
import fs from 'node:fs';
import path from 'node:path';
import * as acorn from '../node_modules/acorn/dist/acorn.mjs';

const [strippedDir, srcDir] = process.argv.slice(2);
if (!strippedDir || !srcDir) {
  console.error('usage: check_js_strip.mjs <OUT_DIR/ibom_min> <assets/ibom>');
  process.exit(2);
}

const read = (f) => fs.readFileSync(path.join(srcDir, f), 'utf8');
const PARTS = ['ibom-state.js', 'ibom-core.js', 'ibom-ui.js', 'ibom-entry.js'];
// 单文件 JS 清单从 template.json 派生；四个分片的结构性列表见 check_ibom_split.py。
const manifest = JSON.parse(fs.readFileSync(path.join(srcDir, 'template.json'), 'utf8'));
const SINGLE = Object.keys(manifest.files).filter(
  (name) => name.endsWith('.js') && !PARTS.includes(name)
);

function commentRanges(src) {
  const out = [];
  acorn.parse(src, {
    ecmaVersion: 'latest',
    sourceType: 'script',
    allowReturnOutsideFunction: true,
    onComment: (_block, _text, start, end) => out.push([start, end]),
  });
  return out;
}

// 四个分片是同一 IIFE 的连续块，必须合并才能被 acorn 解析。
function partRanges() {
  let base = 0;
  const map = [];
  for (const name of PARTS) {
    const src = read(name);
    map.push({ name, base, len: src.length });
    base += src.length + 1; // 合并时插入一个 \n
  }
  const joined = PARTS.map(read).join('\n');
  const ranges = commentRanges(joined);
  const byFile = new Map(PARTS.map((n) => [n, []]));
  for (const [s, e] of ranges) {
    const owner = map.find((m) => s >= m.base && s < m.base + m.len);
    if (!owner) {
      console.error(`FAIL check_js_strip: comment range ${s}..${e} outside parts`);
      process.exit(1);
    }
    byFile.get(owner.name).push([s - owner.base, e - owner.base]);
  }
  return byFile;
}

function expected(src, ranges) {
  let out = '';
  let last = 0;
  for (const [s, e] of ranges.sort((a, b) => a[0] - b[0])) {
    out += src.slice(last, s);
    const text = src.slice(s, e);
    if (text.startsWith('/*!')) {
      out += text; // 许可证头
    } else {
      for (const ch of text) {
        if (ch === '\r' || ch === '\n') out += ch;
      }
    }
    last = e;
  }
  return out + src.slice(last);
}

function compare(name, ranges) {
  const src = read(name);
  const want = expected(src, ranges);
  const gotPath = path.join(strippedDir, name);
  if (!fs.existsSync(gotPath)) {
    console.error(`FAIL check_js_strip: missing ${gotPath}`);
    process.exit(1);
  }
  const got = fs.readFileSync(gotPath, 'utf8');
  if (got === want) return;
  let i = 0;
  while (i < Math.min(got.length, want.length) && got[i] === want[i]) i++;
  console.error(
    `FAIL check_js_strip: ${name} differs at char ${i}\n` +
      `  expected: ${JSON.stringify(want.slice(Math.max(0, i - 40), i + 80))}\n` +
      `  actual:   ${JSON.stringify(got.slice(Math.max(0, i - 40), i + 80))}`
  );
  process.exit(1);
}

const parts = partRanges();
for (const name of SINGLE) compare(name, commentRanges(read(name)));
for (const name of PARTS) compare(name, parts.get(name));
console.log(`OK check_js_strip: ${SINGLE.length + PARTS.length} files match acorn comment ranges`);
