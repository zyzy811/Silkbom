#!/usr/bin/env python3
"""精简版前端回归：只测 Silkbom 自带模板的行为契约，不测 Ant 样式像素细节。

串行执行、每个页面只加载一次，共 3 次 load：
  1. silkbom 官方 JSON 链（渲染/设置/BOM/持久化主战场）
  2. silkbom BRD 直通（旁路引脚编号）
  3. silkbom 全新用户偏好（默认 system 语言三态）
低价值/重复的逐帧波纹、图标尺寸、折叠动画等静态样式断言已移除；
保留跨数据链一致性、图层显隐、颜色分桶、作用域存储与本次交互改动。
"""
import os
import sys
from pathlib import Path

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parent.parent.parent
BOARD = os.environ.get("BOARD", "beaglebone_ai")
VERIFY = ROOT / "dist" / "verify"
NEW = VERIFY / f"{BOARD}__default__render__official__silkbom.html"
PREVIEW = VERIFY / f"{BOARD}__default__preview__brd__silkbom.html"
LANG_KEY = "silkbom:user:v1:language"

_results = []


def check(cond, name, detail=""):
    _results.append((bool(cond), name, detail))


def load(page, path):
    page.goto(path.resolve().as_uri(), wait_until="domcontentloaded")
    page.wait_for_function("document.querySelectorAll('#bombody tr').length > 0", timeout=10000)
    page.wait_for_function("!document.getElementById('spin-overlay')", timeout=10000)


def stats(page):
    def num(sid):
        try:
            return int(page.locator(f"#{sid}").inner_text(timeout=2000).strip())
        except Exception:
            return -1
    return {"components": num("stats-components-total"),
            "groups": num("stats-groups-total"),
            "rows": page.locator("#bombody tr").count()}


def call(page, fn, *args):
    import json
    a = ", ".join(json.dumps(x) for x in args)
    return page.evaluate(f"IBOM.bom.{fn}({a})")


def set_dark(page, on):
    page.evaluate("on => IBOM.bom.setTheme(on ? 'dark' : 'light')", on)


def run_sequence(page):
    """silkbom 页面固定交互序列：过滤、主题、布局后的可观察结果。"""
    rows0 = page.locator("#bombody tr").count()
    page.locator("#reflookup").fill("C181")
    page.wait_for_function(
        "Array.from(document.querySelectorAll('#bombody tr'))"
        ".filter(r => r.style.display !== 'none').length === 1", timeout=5000)
    visible = ("Array.from(document.querySelectorAll('#bombody tr'))"
               ".filter(r => r.style.display !== 'none').length")
    filtered = page.evaluate(visible)
    hit_c181 = "C181" in page.locator("#bombody").inner_text()
    page.locator("#reflookup").fill("")
    page.wait_for_function(f"{visible} > 1", timeout=5000)
    restored = page.evaluate(visible)
    set_dark(page, True)
    dark_on = page.evaluate(
        "IBOM.state.settings.themeMode === 'dark' && IBOM.state.settings.darkMode")
    set_dark(page, False)
    dark_off = page.evaluate(
        "IBOM.state.settings.themeMode === 'light' && !IBOM.state.settings.darkMode")
    call(page, "changeBomLayout", "top-bottom")
    call(page, "changeBomLayout", "left-right")
    return {"rows0": rows0, "filtered": filtered, "hit": hit_c181,
            "restored": restored, "dark_on": bool(dark_on), "dark_off": bool(dark_off),
            "rows_after": page.locator("#bombody tr").count()}


def pad_three_way_regression(page, label):
    """回归：pad 三分类（有效网络 / 无网络铜 / NPTH）的点击、高亮与右键文案。

    官方链无网络铜 pad 的 net 是 ""，BRD 链是 null/缺字段；两者都应按
    netKeyForPad 归到 NO_NET_COPPER 并批量高亮。NPTH（th 且 size<=drill）
    不进网络组：点击共走 netClick(null) 清高亮，不选中所属器件、不画描边；
    右键菜单仍显示「机械孔」以示区别。真实网络同网高亮不变。
    """
    no_net_key = page.evaluate("IBOM.render.NO_NET_COPPER")
    page.evaluate("""() => {
      window.__t3 = {
        ld: IBOM.state.allcanvas.front,
        screenOf(bx, by) {
          const t = this.ld.transform, dpr = window.devicePixelRatio || 1;
          const cssX = (t.panx + t.x + t.s * bx) * t.zoom / dpr;
          const cssY = (t.s * by + t.y + t.pany) * t.zoom / dpr;
          const r = this.ld.bg.getBoundingClientRect();
          return [r.left + cssX, r.top + cssY];
        },
        deviceOf(bx, by) {
          const t = this.ld.transform;
          return [(t.panx + t.x + t.s * bx) * t.zoom,
                  (t.s * by + t.y + t.pany) * t.zoom];
        },
        px(bx, by) {
          const [ix, iy] = this.deviceOf(bx, by);
          return [...this.ld.highlight.getContext('2d')
            .getImageData(Math.round(ix), Math.round(iy), 1, 1).data];
        },
        count() {
          const c = this.ld.highlight;
          const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
          let n = 0;
          for (let i = 3; i < d.length; i += 4) if (d[i]) n++;
          return n;
        },
        redCount() {
          const c = this.ld.highlight;
          const d = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
          let n = 0;
          for (let i = 0; i < d.length; i += 4) {
            const r = d[i], g = d[i + 1], b = d[i + 2];
            if (d[i + 3] > 0 && r > 150 && r > g * 1.5 && r > b * 1.5) n++;
          }
          return n;
        },
        reset() {
          IBOM.state.highlightedFootprints = new Set();
          IBOM.state.markedFootprints = new Set();
          IBOM.state.highlightedNet = null;
          IBOM.render.renderNow("all", "highlight");
        }
      };
      return true;
    }""")

    picks = page.evaluate("""() => {
      const kf = IBOM.render.netKeyForPad, NO = IBOM.render.NO_NET_COPPER;
      const out = {npth: [], noCopper: [], gnd: []};
      for (const fp of pcbdata.footprints) {
        for (const p of (fp.pads || [])) {
          if (!p.layers.includes('F')) continue;
          const k = kf(p);
          if (k === null && fp.ref === 'U37') {
            out.npth.push({ref: fp.ref, pos: p.pos, drill: p.drillsize && p.drillsize[0]});
          } else if (k === NO && fp.ref !== 'U37' && out.noCopper.length < 2) {
            out.noCopper.push({ref: fp.ref, pos: p.pos});
          }
          if (p.net === 'GND' && fp.ref !== 'U37' && out.gnd.length < 2) {
            out.gnd.push({ref: fp.ref, pos: p.pos});
          }
        }
      }
      return out;
    }""")
    check(len(picks["npth"]) == 3 and len(picks["noCopper"]) >= 1
          and len(picks["gnd"]) >= 2,
          f"{label}: 找到 U37 三颗 NPTH + 无网络铜 pad + GND 对照 pad", f"picks={picks}")

    def click_pad(pos, button="left"):
        sc = page.evaluate("([x, y]) => window.__t3.screenOf(x, y)", pos)
        page.mouse.click(sc[0], sc[1], button=button)
        page.wait_for_timeout(150)

    def px(pos):
        return page.evaluate("([x, y]) => window.__t3.px(x, y)", pos)

    def reddish(c):
        return len(c) == 4 and c[3] > 0 and c[0] > c[1] * 1.5 and c[0] > c[2] * 1.5

    # 1) 无网络但有铜的 pad（官方 "" / BRD 缺字段）→ 伪网络组 + 批量高亮
    page.evaluate("window.__t3.reset()")
    base = page.evaluate("window.__t3.count()")
    click_pad(picks["noCopper"][0]["pos"])
    nc = page.evaluate("""() => ({net: IBOM.state.highlightedNet,
        count: window.__t3.count(),
        badge: document.getElementById('net-badge').textContent})""")
    npth_px = px(picks["npth"][0]["pos"])
    check(nc["net"] == no_net_key and nc["count"] > base
          and not reddish(npth_px),
          f"{label}: 无网络铜 pad 选中伪网络并批量高亮，NPTH 不参与",
          f"net={nc['net']} count={base}->{nc['count']} npth_px={npth_px}")

    # 2) U37 NPTH 点击 → 按元件热点处理：清高亮/不建网络组/不高亮自身，
    # 但选中所属器件：highlight 层重绘该封装（选中红像素增加）；不画橙色描边
    # （描边 token 已从 CSS 删除），远处焊盘不得连带高亮。
    # 新编码用 12% 淡填充 + 5px 轮廓 + 四角柄，红像素比旧的 20% 整块填充少，
    # 因此阈值只要求可测的增量，不再用旧的大面积阈值。
    page.evaluate("window.__t3.reset()")
    red_base = page.evaluate("window.__t3.redCount()")
    npth = picks["npth"][0]
    click_pad(npth["pos"])
    hc = page.evaluate("""() => ({net: IBOM.state.highlightedNet,
        red: window.__t3.redCount(),
        selected: IBOM.state.highlightedFootprints.size,
        token: getComputedStyle(document.getElementById('topmostdiv'))
          .getPropertyValue('--npth-selected-color').trim()})""")
    far_px = px(picks["noCopper"][0]["pos"])
    check(hc["net"] is None and hc["selected"] > 0 and hc["red"] > red_base + 5
          and not reddish(far_px) and hc["token"] == "",
          f"{label}: NPTH 点击清高亮、不建分组、选中所属器件并重绘、无描边 token",
          f"state={hc} red_base={red_base} far={far_px}")

    # 3) 真实网络点击 → 同网高亮不变
    # 用整层红色像素计数而非单点颜色：BRD 链焊盘中心可能被引脚编号文字盖住。
    gnd = picks["gnd"][0]
    click_pad(gnd["pos"])
    gc = page.evaluate("""() => ({net: IBOM.state.highlightedNet})""")
    page.evaluate("window.__t3.reset()")
    red_base = page.evaluate("window.__t3.redCount()")
    click_pad(gnd["pos"])
    red_after = page.evaluate("window.__t3.redCount()")
    check(gc["net"] == "GND" and red_after > red_base + 100,
          f"{label}: 真实网络同网高亮不变",
          f"net={gc['net']} red={red_base}->{red_after}")

    # 4) 右键菜单三态文案
    def menu_text(pos):
        click_pad(pos, button="right")
        text = page.evaluate("""() => { const m = document.getElementById('canvas-context-menu');
          return m ? m.textContent : ''; }""")
        page.evaluate("IBOM.render.hideContextMenu()")
        return text

    hole_menu = menu_text(npth["pos"])
    noc_menu = menu_text(picks["noCopper"][0]["pos"])
    net_menu = menu_text(gnd["pos"])
    check("焊盘" not in hole_menu and "机械孔" in hole_menu,
          f"{label}: 机械孔右键菜单不出现「焊盘」", f"menu={hole_menu[:100]}")
    check("焊盘" in noc_menu and "无网络" in noc_menu and "更改颜色" not in noc_menu,
          f"{label}: 无网络右键菜单称「焊盘/无网络」且无改色", f"menu={noc_menu[:100]}")
    check("焊盘" in net_menu and "GND" in net_menu and "更改颜色" in net_menu,
          f"{label}: 真实网络右键菜单保留「焊盘/网络名/改色」", f"menu={net_menu[:100]}")


def search_highlight_all_columns(page):
    """回归：查找串变化时位号列与字段列必须同步刷新 <mark>（逐位号模式）。

    x4 同时命中位号 X4 与字段值 X4S16X12；旧实现只重绘字段列，位号列的
    mark 停留在建表状态，肉眼表现为“规格高亮、位号不高亮”。
    """
    page.locator("#reflookup").fill("x4")
    # 搜索框有 120ms 防抖：必须等 mark 真正出现，不能只看行数（旧行数已 >1）。
    page.wait_for_function(
        "document.querySelectorAll('#bombody td.references mark.highlight').length > 0",
        timeout=5000)
    marks = page.evaluate("""() => {
      const rows = [...document.querySelectorAll('#bombody tr')]
        .filter(r => r.style.display !== 'none');
      const markText = root => [...root.querySelectorAll('mark.highlight')]
        .map(m => m.textContent);
      return {
        mode: IBOM.state.settings.bommode,
        refs: rows.flatMap(r => markText(r.querySelector('td.references') || document.createElement('div'))),
        fields: rows.flatMap(r => [...r.querySelectorAll('td[data-field]')].flatMap(markText)),
      };
    }""")
    check(all(t.lower() == "x4" for t in marks["refs"] + marks["fields"])
          and marks["mode"] == "ungrouped" and marks["refs"] and marks["fields"],
          "search highlights References and field columns consistently",
          f"marks={marks}")
    page.locator("#reflookup").fill("")


def netlist_search_highlight(page):
    """网络清单：查找串变化必须同步刷新网络名列 <mark>，与过滤结果同口径。"""
    original = page.evaluate("IBOM.state.settings.bommode")
    queries = page.evaluate("""() => {
      const nets = IBOM.data.nets().filter(n => n && String(n).length >= 6).map(n => String(n).toLowerCase());
      const q1 = nets.find(n => n.length >= 5);
      const q2 = nets.find(n => n.length >= 5 && !n.includes(q1));
      return q1 && q2 ? [q1.slice(0, 5), q2.slice(0, 5)] : null;
    }""")
    if not queries:
        check(False, "netlist search highlights matching net names", "no usable nets in sample")
        return
    q1, q2 = queries
    page.evaluate("() => IBOM.bom.changeBomMode('netlist')")
    page.wait_for_function(
        "document.querySelectorAll('#bombody td.net-name-column').length > 0", timeout=5000)

    def marks_for(q):
        page.locator("#reflookup").fill(q)
        page.wait_for_function("""q => [...document.querySelectorAll('#bombody tr')]
          .filter(r => r.style.display !== 'none')
          .some(r => [...r.querySelectorAll('td.net-name-column mark.highlight')]
            .some(m => m.textContent.toLowerCase() === q))""", arg=q, timeout=5000)
        return page.evaluate("""q => {
          const rows = [...document.querySelectorAll('#bombody tr')]
            .filter(r => r.style.display !== 'none');
          const names = rows.map(r => (r.querySelector('td.net-name-column') || {}).textContent || '');
          const marks = rows.flatMap(r => [...r.querySelectorAll('td.net-name-column mark.highlight')]
            .map(m => m.textContent.toLowerCase()));
          return {hits: names.filter(n => n.toLowerCase().includes(q)).length, marks};
        }""", q)

    first = marks_for(q1)
    check(first["hits"] > 0 and first["marks"] and all(m == q1 for m in first["marks"]),
          "netlist search highlights matching net names", f"q={q1} marks={first}")
    second = marks_for(q2)
    check(second["hits"] > 0 and second["marks"]
          and all(m == q2 for m in second["marks"]),
          "netlist highlight follows changed query without stale marks",
          f"q={q2} marks={second}")
    page.locator("#reflookup").fill("")
    page.evaluate("m => IBOM.bom.changeBomMode(m)", original)
    page.wait_for_function(
        "document.querySelectorAll('#bombody td.references').length > 0", timeout=5000)


def bom_virtual_window(page, errors):
    """虚拟滚动契约：窗口只显示视口附近行，全量 DOM 保留，定位/导出/过滤可用。"""
    load(page, NEW)
    state = page.evaluate("""() => ({
      total: document.querySelectorAll('#bombody tr').length,
      visible: [...document.querySelectorAll('#bombody tr')]
        .filter(r => r.style.display !== 'none').length,
      tbodyCount: document.querySelectorAll('#bomtable > tbody').length,
      scrollH: document.querySelector('.bom-body').scrollHeight
    })""")
    check(state["total"] > 100 and 0 < state["visible"] < state["total"] / 2
          and state["tbodyCount"] == 3 and state["scrollH"] > state["total"] * 20,
          "virtual window shows only viewport rows with spacer tbodies", f"state={state}")

    # 滚动到中段：窗口跟随，滚动高度不变
    page.evaluate("() => document.querySelector('.bom-body').scrollTop = 15000")
    page.wait_for_timeout(150)
    scrolled = page.evaluate("""() => ({
      first: [...document.querySelectorAll('#bombody tr')]
        .find(r => r.style.display !== 'none')?.dataset.idx,
      visible: [...document.querySelectorAll('#bombody tr')]
        .filter(r => r.style.display !== 'none').length,
      scrollH: document.querySelector('.bom-body').scrollHeight
    })""")
    check(int(scrolled["first"] or 0) > 100 and scrolled["visible"] < state["total"] / 2
          and scrolled["scrollH"] == state["scrollH"],
          "virtual window follows scroll without collapsing height", f"scrolled={scrolled}")

    # 定位到窗口外行：先展开窗口再 scrollIntoView
    target = "bomrow" + str(state["total"])
    page.evaluate("id => IBOM.util.smoothScrollToRow(id)", target)
    page.wait_for_timeout(900)
    locate = page.evaluate("""id => ({
      exists: !!document.getElementById(id),
      shown: document.getElementById(id)?.style.display !== 'none'
    })""", target)
    check(locate["exists"] and locate["shown"],
          "virtual window expands before scrolling to off-window row", f"locate={locate}")

    # 导出源仍是全量行（窗口外行不参与显示但仍在 DOM）
    exported = page.evaluate("""() => ({
      rows: IBOM.bom.bombody.childNodes.length,
      cells: [...IBOM.bom.bombody.childNodes]
        .reduce((n, r) => n + r.querySelectorAll('td').length, 0)
    })""")
    check(exported["rows"] == state["total"] and exported["cells"] > state["total"],
          "virtual window keeps all rows for CSV export", f"exported={exported}")

    # 合并模式也虚拟化：位号列固定 3 行截断，行高收敛，逐行实测 + 前缀和可用
    page.evaluate("() => IBOM.bom.changeBomMode('grouped')")
    page.wait_for_timeout(150)
    grouped = page.evaluate("""() => ({
      total: document.querySelectorAll('#bombody tr').length,
      visible: [...document.querySelectorAll('#bombody tr')]
        .filter(r => r.style.display !== 'none').length,
      tbodyCount: document.querySelectorAll('#bomtable > tbody').length,
      scrollH: document.querySelector('.bom-body').scrollHeight
    })""")
    check(0 < grouped["visible"] < grouped["total"] and grouped["tbodyCount"] == 3
          and grouped["scrollH"] > grouped["total"] * 15,
          "grouped mode uses virtual window with variable heights", f"grouped={grouped}")
    page.evaluate("() => IBOM.bom.changeBomMode('ungrouped')")
    page.wait_for_timeout(150)
    check(not errors, "no page errors in virtual window run", f"errors={errors}")


def exact_ref_mode(page, errors):
    """精确位号模式：按钮位置、切换语义、命中唯一组、3 行截断保持；不自动定位。"""
    # 记录带 download 属性的 <a>.click()，防止「导出设置」被误接到模式切换按钮。
    page.evaluate("""() => {
      window.__downloadNames = [];
      window.__origAnchorClick = HTMLAnchorElement.prototype.click;
      HTMLAnchorElement.prototype.click = function () {
        if (this.download) window.__downloadNames.push(this.download);
        return window.__origAnchorClick.call(this);
      };
    }""")
    page.evaluate("() => IBOM.bom.changeBomMode('grouped')")
    page.wait_for_timeout(150)
    ui = page.evaluate("""() => ({
      next: document.getElementById('exact-ref-btn').nextElementSibling?.id,
      pressed: document.getElementById('exact-ref-btn').getAttribute('aria-pressed'),
      placeholder: document.getElementById('reflookup').placeholder
    })""")
    check(ui["next"] == "copy" and ui["pressed"] == "false"
          and "C181" not in ui["placeholder"],
          "exact-ref button sits left of copy, off by default", f"ui={ui}")

    page.locator("#exact-ref-btn").click()
    on = page.evaluate("""() => ({
      pressed: document.getElementById('exact-ref-btn').getAttribute('aria-pressed'),
      placeholder: document.getElementById('reflookup').placeholder,
      mode: IBOM.state.settings.exactRefMode,
      query: document.getElementById('reflookup').value
    })""")
    check(on["pressed"] == "true" and on["mode"] and on["query"] == ""
          and "C181" in on["placeholder"],
          "exact-ref toggle sets pressed, placeholder and clears query", f"on={on}")

    page.locator("#reflookup").fill("C181")
    page.wait_for_function(
      "Array.from(document.querySelectorAll('#bombody tr'))"
      ".filter(r => r.style.display !== 'none').length === 1", timeout=5000)
    hit = page.evaluate("""() => {
      const row = [...document.querySelectorAll('#bombody tr')]
        .find(r => r.style.display !== 'none');
      const clamp = row.querySelector('.refs-clamp');
      return {
        refs: clamp.textContent,
        expanded: clamp.classList.contains('expanded'),
        lineClamp: getComputedStyle(clamp).webkitLineClamp,
        highlighted: IBOM.state.highlightedFootprints.size > 0,
        rowHighlighted: !!document.querySelector('#bombody tr.highlighted')
      };
    }""")
    check("C181" in hit["refs"] and "," not in hit["refs"] and not hit["expanded"]
          and hit["lineClamp"] == "3" and not hit["highlighted"]
          and not hit["rowHighlighted"],
          "exact ref only filters: no auto scroll/highlight while typing",
          f"hit={hit}")
    manual = page.evaluate("""() => {
      const row = [...document.querySelectorAll('#bombody tr')]
        .find(r => r.style.display !== 'none');
      if (row && row._highlightHandler) row._highlightHandler();
      return {highlighted: IBOM.state.highlightedFootprints.size > 0,
              row: !!document.querySelector('#bombody tr.highlighted')};
    }""")
    check(manual["highlighted"] and manual["row"],
          "operator click still highlights the exact-match group", f"manual={manual}")

    page.locator("#exact-ref-btn").click()
    off = page.evaluate("""() => ({
      pressed: document.getElementById('exact-ref-btn').getAttribute('aria-pressed'),
      mode: IBOM.state.settings.exactRefMode,
      query: document.getElementById('reflookup').value,
      placeholder: document.getElementById('reflookup').placeholder
    })""")
    check(off["pressed"] == "false" and not off["mode"] and off["query"] == ""
          and "C181" not in off["placeholder"],
          "exact-ref toggle restores fuzzy mode", f"off={off}")
    page.evaluate("() => IBOM.bom.changeBomMode('ungrouped')")
    page.wait_for_timeout(150)
    downloads = page.evaluate("""() => {
      const names = window.__downloadNames || [];
      HTMLAnchorElement.prototype.click = window.__origAnchorClick || HTMLAnchorElement.prototype.click;
      delete window.__origAnchorClick;
      delete window.__downloadNames;
      return names;
    }""")
    check(not downloads, "exact-ref toggle never downloads settings.json", f"downloads={downloads}")
    check(not errors, "no page errors in exact ref run", f"errors={errors}")


def filter_switch_empty_and_reveal(page):
    """筛选切换：空状态在表格上方；只定位已选择且仍命中的行，不替操作人员改选择。"""
    setup = page.evaluate("""() => {
      const rows = [...document.querySelectorAll('#bombody tr')];
      const vis = rows.filter(r => r.style.display !== 'none');
      const a = vis[0], b = vis[Math.min(5, vis.length - 1)];
      const refOf = r => (r.querySelector('td.references')?.textContent || '').split(',')[0].trim();
      window.__selRef = refOf(a);
      window.__otherRef = refOf(b);
      window.__selIdx = a.dataset.idx;
      a._highlightHandler();
      return {sel: window.__selIdx, ref: window.__selRef, other: window.__otherRef};
    }""")
    sel_idx = setup["sel"]

    # 已选择行仍命中：滚动到它，选择不变。
    page.evaluate("() => IBOM.bom.updateRefLookup(window.__selRef.toLowerCase())")
    page.wait_for_timeout(450)
    hit = page.evaluate("""() => {
      const b = document.querySelector('.bom-body');
      const hi = document.querySelector('#bombody tr.highlighted');
      const r = hi && hi.getBoundingClientRect();
      const bb = b.getBoundingClientRect();
      return {idx: hi ? hi.dataset.idx || null : null,
        shown: hi ? hi.style.display !== 'none' : false,
        inView: !!(r && r.top >= bb.top && r.bottom <= bb.bottom)};
    }""")
    check(hit["idx"] == sel_idx and hit["shown"] and hit["inView"],
          "filter switch scrolls to already-selected row without changing selection",
          f"hit={hit} setup={setup}")

    # 无匹配：空状态在表格上方，选择不变。
    page.evaluate("() => IBOM.bom.updateRefLookup('__NO_MATCH_XYZ__')")
    page.wait_for_timeout(280)
    empty = page.evaluate("""() => {
      const e = document.getElementById('bomempty');
      const b = document.querySelector('.bom-body');
      const w = document.getElementById('bomtablewrap');
      const hi = document.querySelector('#bombody tr.highlighted');
      return {empty: getComputedStyle(e).display, body: getComputedStyle(b).display,
        offset: Math.round(e.getBoundingClientRect().top - w.getBoundingClientRect().top),
        idx: hi ? hi.dataset.idx || null : null};
    }""")
    check(empty["empty"] != "none" and empty["body"] == "none"
          and 0 <= empty["offset"] < 60 and empty["idx"] == sel_idx,
          "no-match filter shows empty state above table and keeps selection",
          f"empty={empty}")

    # 命中别的行但所选行不命中：不自动选第一行，选择不变。
    page.evaluate("() => IBOM.bom.updateRefLookup(window.__otherRef.toLowerCase())")
    page.wait_for_timeout(400)
    other = page.evaluate("""() => {
      const hi = document.querySelector('#bombody tr.highlighted');
      const matches = [...document.querySelectorAll('#bombody tr')]
        .filter(r => r.style.display !== 'none').length;
      return {idx: hi ? hi.dataset.idx || null : null, matches: matches};
    }""")
    check(other["idx"] == sel_idx and other["matches"] > 0,
          "filter switch does not auto-select first match", f"other={other}")
    page.evaluate("() => IBOM.bom.updateRefLookup('')")
    page.wait_for_timeout(250)


def no_native_title(page):
    """全局门禁：任何元素都不得带原生 title，提示统一走 data-ant-tip。"""
    out = page.evaluate("""() => {
      const titles = [...document.querySelectorAll('[title]')];
      const tips = [...document.querySelectorAll('[data-ant-tip]')];
      return {titles: titles.length,
              sample: titles.slice(0, 5).map(e => e.outerHTML.slice(0, 120)),
              tips: tips.length};
    }""")
    check(out["titles"] == 0 and out["tips"] > 20,
          "no native title; all tooltips use data-ant-tip", f"out={out}")


def copy_feedback(page):
    """复制按钮：成功后短暂变为对号 + 已复制，随后自动恢复。"""
    page.evaluate("() => document.getElementById('copy').click()")
    page.wait_for_timeout(100)
    on = page.evaluate("""() => {
      const b = document.getElementById('copy');
      return {ok: b.classList.contains('copy-feedback-ok'),
        tip: b.getAttribute('data-ant-tip'), aria: b.getAttribute('aria-label'),
        nativeTitle: b.getAttribute('title'),
        check: !!b.querySelector('path[d^="M3 8.5"]')};
    }""")
    check(on["ok"] and on["tip"] == "已复制" and on["aria"] == "已复制"
          and on["nativeTitle"] is None and on["check"],
          "copy button shows checkmark and copied label on success", f"on={on}")
    page.wait_for_timeout(1900)
    off = page.evaluate("""() => {
      const b = document.getElementById('copy');
      return {ok: b.classList.contains('copy-feedback-ok'),
        tip: b.getAttribute('data-ant-tip'), icon: !!b.querySelector('rect')};
    }""")
    check(not off["ok"] and off["icon"] and "复制" in off["tip"],
          "copy feedback restores original icon and label", f"off={off}")


def toolbar_responsive_widths(page):
    """BOM 收窄时搜索框与装配类型筛选各保留 min/max，不互相挤没。"""
    w = page.evaluate("""() => {
      const bom = document.getElementById('bomdiv');
      const old = bom.style.flex;
      bom.style.flex = '0 0 380px';
      const s = document.querySelector('.ant-input-wrapper:first-child').getBoundingClientRect().width;
      const a = document.getElementById('assemblyFilterBox').getBoundingClientRect().width;
      const t = document.querySelector('.toolbar').getBoundingClientRect().width;
      bom.style.flex = old;
      return {search: Math.round(s), assembly: Math.round(a), toolbar: Math.round(t)};
    }""")
    check(w["toolbar"] <= 390 and w["search"] >= 140 and w["assembly"] >= 96
          and w["search"] + w["assembly"] <= w["toolbar"] + 1,
          "toolbar controls keep min widths when BOM panel narrows", f"w={w}")


def silkbom_basics(page, errors):
    load(page, NEW)
    s, r = stats(page), run_sequence(page)
    lz = page.evaluate("typeof LZString !== 'undefined'")
    pad_three_way_regression(page, "official silkbom")
    check(s["rows"] > 0 and s["components"] > 0,
          "official silkbom populates BOM and component stats", f"stats={s}")
    # 虚拟窗口下 restored 是清除过滤后窗口内的可见行数（远小于全量），
    # 全量行仍留在 DOM；断言落在"过滤恢复多行 + 全量 DOM 不变"上。
    check(r["filtered"] == 1 and r["hit"] and r["restored"] > 1
          and r["rows_after"] == r["rows0"]
          and r["dark_on"] and r["dark_off"],
          "filter/theme/layout sequence keeps silkbom BOM stable", f"seq={r}")
    check(not lz, "silkbom template uses plain pcbdata without LZString", f"lz={lz}")
    theme_cache = page.evaluate("""() => ({
      cached: IBOM.render.themeColor('--pcb-copper'),
      computed: getComputedStyle(document.getElementById('topmostdiv'))
        .getPropertyValue('--pcb-copper').trim(),
    })""")
    check(theme_cache["cached"] == theme_cache["computed"] != "",
          "theme color cache matches computed token", f"theme={theme_cache}")
    handles = page.evaluate("""() => {
      const count = () => document.querySelectorAll('#bomhead .column-width-handle').length;
      const before = count();
      IBOM.bom.populateBomTable();
      return {before: before, after: count()};
    }""")
    check(handles["before"] == handles["after"] and handles["before"] > 0,
          "repeated populateBomTable keeps column handles stable", f"handles={handles}")
    check(not errors, "no page errors on official silkbom", f"errors={errors}")


def toolbar_order(page):
    groups = page.evaluate("""() => [...document.querySelectorAll('#bomcontrols .button-group')]
      .map(g => ({label: g.getAttribute('aria-label'), x: Math.round(g.getBoundingClientRect().x)}))""")
    labels = [g["label"] for g in sorted(groups, key=lambda g: g["x"])]
    check(labels == ["BOM 行模式", "视图组成", "排列方向", "PCB布局"],
          "top toolbar order: data mode, view, layout, layer",
          f"leftToRight={labels}")
    segs = page.evaluate("""() => [...document.querySelectorAll('#bomcontrols .button-group')]
      .map(g => ({label: g.getAttribute('aria-label'),
                  active: g.querySelectorAll('.seg-active').length,
                  checked: g.querySelectorAll('[aria-checked="true"]').length}))""")
    check(all(s["active"] == 1 and s["checked"] == 1 for s in segs),
          "every top segmented group has exactly one selected item on load", f"{segs}")


def segmented_theme_contrast(page):
    # 浅色：浅蓝底 + 深蓝字；深色：实蓝底 + 近白字。两组都保证选中态可辨。
    orig = page.evaluate("IBOM.state.settings.themeMode")
    samples = {}
    for theme in ("dark", "light"):
        page.evaluate("t => IBOM.bom.setTheme(t)", theme)
        page.wait_for_timeout(320)  # color 有 transition，须等过渡结束
        samples[theme] = page.evaluate("""() => {
          const g = document.querySelector('#bomcontrols .button-group');
          const a = g.querySelector('.seg-btn.seg-active');
          const idle = [...g.querySelectorAll('.seg-btn')].find(x => !x.classList.contains('seg-active'));
          return {active: getComputedStyle(a).color, idle: getComputedStyle(idle).color,
                  thumb: getComputedStyle(g.querySelector('.seg-thumb')).backgroundColor};
        }""")
    page.evaluate("t => IBOM.bom.setTheme(t)", orig)
    d, l = samples["dark"], samples["light"]
    check(d["active"] == "rgb(230, 244, 255)" and d["active"] != d["idle"]
          and d["thumb"] == "rgb(22, 58, 115)"
          and l["active"] == "rgb(9, 88, 217)" and l["active"] != l["idle"]
          and l["thumb"] == "rgb(240, 244, 250)",
          "segmented selected state: solid blue thumb + near-white dark text", f"{samples}")


def canvas_layer_order(page):
    # silkbom 用 DOM 顺序（全部 position:absolute、无 z-index）：
    # 铜/焊盘 → 装配 → 丝印 → 高亮。
    ids = page.evaluate("""() => [...document.querySelectorAll('#frontcanvas canvas')]
      .map(c => ({id: c.id, pos: getComputedStyle(c).position}))""")
    check([c["id"] for c in ids] == ["F_bg", "F_fab", "F_slk", "F_hl"]
          and all(c["pos"] == "absolute" for c in ids),
          "silkbom canvas stack: bg/pads < fab < silk < highlight",
          f"stack={[c['id'] for c in ids]}")


def language(page):
    read = """() => {
      const th = document.querySelector('#bomhead th.references');
      const val = document.querySelector('#bomhead th.value');
      return {ref: th ? th.textContent.trim() : '', val: val ? val.textContent.trim() : '',
              col: th ? th.getAttribute('col_name') : '', lang: IBOM.state.settings.language,
              htmlLang: document.documentElement.lang, stored: IBOM.storage.read('language')};
    }"""
    zh = page.evaluate(read)
    page.evaluate("IBOM.i18n.setLanguage('en')")
    en = page.evaluate(read)
    page.evaluate("IBOM.i18n.setLanguage('zh-CN')")
    check(zh["ref"] == "位号" and zh["val"] == "规格"
          and en["ref"] == "References" and en["val"] == "Value"
          and zh["col"] == en["col"] == "References",
          "language switch translates headers without changing canonical columns",
          f"zh={zh['ref']}/{zh['val']} en={en['ref']}/{en['val']}")
    check(en["lang"] == "en" and en["htmlLang"] == "en" and en["stored"] == "en",
          "language choice persists in state/document/storage", f"en={en}")
    # system 三态：清掉 language 键后 setLanguage('system') 应回到系统语言并持久化 system。
    page.evaluate("localStorage.removeItem(IBOM.storage.prefixFor('language'))")
    page.evaluate("IBOM.i18n.setLanguage('system')")
    system_mode = page.evaluate("""() => ({lang: IBOM.state.settings.language,
      resolved: IBOM.state.settings.resolvedLanguage,
      sys: IBOM.i18n.systemLanguage(), htmlLang: document.documentElement.lang,
      stored: IBOM.storage.read('language')})""")
    check(system_mode["lang"] == "system" and system_mode["resolved"] == system_mode["sys"]
          and system_mode["htmlLang"] == system_mode["sys"]
          and system_mode["stored"] == "system",
          "system language follows system and persists as 'system'", f"system={system_mode}")


def settings_ui(page):
    page.evaluate("IBOM.bom.openSettings()")
    page.wait_for_timeout(150)
    # <label> 会让浏览器把悬停联动到它关联的首个按钮；主题/语言行必须是
    # 普通 div，否则悬停任一选项会同时点亮另一个按钮（与顶栏/引脚组不一致）。
    hover_states = {}
    for group_id in ("themeSeg", "languageSeg", "highlightPin1Container"):
        buttons = page.locator(f"#{group_id} .seg-btn")
        buttons.nth(min(1, buttons.count() - 1)).hover()
        page.wait_for_timeout(250)
        hover_states[group_id] = page.evaluate("""(id) => ({
          rowTag: document.getElementById(id).closest('.ant-form-item').tagName,
          hovered: [...document.querySelectorAll('#' + id + ' .seg-btn:hover')]
            .map(btn => btn.dataset.value)
        })""", group_id)
    check(all(v["rowTag"] == "DIV" and len(v["hovered"]) == 1
              for v in hover_states.values()),
          "segmented hover highlights exactly one button in every settings row",
          f"hover={hover_states}")
    ui = page.evaluate("""() => {
      const label = k => document.querySelector(`.ant-form-label[data-i18n="${k}"]`);
      const scope = k => {
        const e = label(k) || document.querySelector(`.ant-form-label[data-i18n-dynamic="${k}"]`);
        return e ? e.dataset.scope : '';
      };
      const panel = document.querySelector('.settings-drawer-panel');
      const rows = [...document.querySelectorAll('.settings-slider-stack')].map(r => {
        const el = r.querySelector(':scope > .ant-form-label');
        const actions = r.querySelector(':scope > .settings-slider-actions');
        const cs = getComputedStyle(el), b = el.getBoundingClientRect(), ab = actions.getBoundingClientRect();
        return {text: el.textContent, w: b.width, h: b.height, line: parseFloat(cs.lineHeight),
                stacked: ab.top >= b.bottom - 1, actionsW: ab.width};
      });
      const sw = document.querySelector('.ant-tree-switcher');
      const btns = [...document.querySelectorAll('.settings-reset-group .ant-btn')];
      const children = [...document.querySelectorAll('#highlightColorChildren .ant-form-label')];
      return {
        drawerW: panel.getBoundingClientRect().width,
        rows, marks: document.querySelectorAll('.settings-color-theme-mark').length,
        switcherBg: getComputedStyle(sw).backgroundColor,
        groupScopes: document.querySelectorAll('.settings-group-title[data-scope]').length,
        mixed: document.body.innerText.includes('通·板'),
        scopes: {rotation: scope('menu.rotation'), highlightRow: scope('highlightRow'),
                 pin1: scope('menu.highlightPin1'), checkboxes: scope('menu.bomCheckboxes'),
                 data: scope('menu.groupSelectsFiltered')},
        highlight: label('menu.tree.highlight')?.textContent.trim(),
        pin1Label: label('menu.pin1Outline')?.textContent.trim(),
        textStrokeLabel: label('menu.textStroke')?.textContent.trim(),
        textStrokeChecked: document.getElementById('textStrokeCheckbox').checked,
        autoLocateLabel: label('menu.autoLocateOnRowClick')?.textContent.trim(),
        autoLocateChecked: document.getElementById('autoLocateOnRowClickCheckbox')?.checked,
        autoLocateBtnPressed: document.getElementById('auto-locate-btn')?.getAttribute('aria-pressed'),
        autoLocateBtnCircles: document.querySelectorAll('#auto-locate-btn svg circle').length,
        exactRefBtnCircles: document.querySelectorAll('#exact-ref-btn svg circle').length,
        holeEdge: getComputedStyle(document.getElementById('topmostdiv')).getPropertyValue('--pcb-hole-edge').trim(),
        holeEdgeSwatch: !!document.querySelector('[data-vars="--pcb-hole-edge"]'),
        firstChild: children[0]?.textContent.trim(),
        secondChild: children[1]?.textContent.trim(),
        highlightTokens: ['--pcb-selected', '--pcb-track-hi', '--pcb-pad-hi'].map(
          k => getComputedStyle(document.getElementById('topmostdiv')).getPropertyValue(k).trim()),
        componentSwatch: !!document.querySelector('[data-color-vars="--pcb-selected"]'),
        reset: btns.map(b => b.textContent.trim()),
        resetHandlers: btns.map(b => b.getAttribute('onclick')),
        groups: document.querySelectorAll('.settings-group').length,
        selfRepo: (() => {
          const badge = document.getElementById('about-self-badge');
          return {tag: badge && badge.tagName, href: badge && badge.getAttribute('href'),
                  target: badge && badge.target, text: badge && badge.textContent.trim()};
        })(),
        segments: [...document.querySelectorAll(
          '.button-group, #themeSeg .mark-when-segmented, '
          + '#languageSeg .mark-when-segmented, #highlightPin1Container .mark-when-segmented')]
          .map(g => { const cs = getComputedStyle(g), b = g.querySelector('.seg-btn');
                      return {h: g.getBoundingClientRect().height,
                              btnH: b ? b.getBoundingClientRect().height : 0,
                              pad: cs.padding, border: cs.borderWidth}; }),
        fabEdgeInput: !!document.getElementById('fabricationEdgeCheckbox'),
        fabGraphInput: !!document.getElementById('fabricationGraphicsCheckbox')
      };
    }""")
    check(ui["drawerW"] == 378 and ui["marks"] == 0 and ui["groupScopes"] == 0
          and not ui["mixed"] and ui["switcherBg"] == "rgba(0, 0, 0, 0)",
          "378px drawer, per-row scopes only, no theme marks or switcher fill",
          f"ui={ {k: ui[k] for k in ('drawerW', 'marks', 'groupScopes', 'mixed', 'switcherBg')} }")
    check(len(ui["segments"]) == 7
          and all(s["h"] == 32 and s["btnH"] == 28 and s["pad"] == "1px"
                  and s["border"] == "1px" for s in ui["segments"]),
          "all segmented groups share the 32px top-bar style", f"segments={ui['segments']}")
    check(ui["selfRepo"]["tag"] == "A"
          and ui["selfRepo"]["href"] == "https://github.com/zyzy811/Silkbom"
          and ui["selfRepo"]["target"] == "_blank"
          and ui["selfRepo"]["text"] == "Silkbom v1.0",
          "Silkbom badge links to the project GitHub repository", f"repo={ui['selfRepo']}")
    check(len(ui["rows"]) == 4
          and all(r["stacked"] and r["actionsW"] > 0 and r["w"] >= 50 for r in ui["rows"]),
          "slider rows stack title above actions", f"rows={ui['rows']}")
    check(ui["scopes"] == {"rotation": "板", "highlightRow": "通", "pin1": "板",
                           "checkboxes": "板", "data": "通"},
          "mixed groups annotate storage scope per row", f"scopes={ui['scopes']}")
    check(ui["highlight"] == "高亮" and ui["firstChild"] == "标记颜色"
          and ui["secondChild"] == "元件高亮",
          "highlight group renamed and component color follows mark color",
          f"highlight={ui['highlight']} first={ui['firstChild']} second={ui['secondChild']}")
    selected, track, pad = ui["highlightTokens"]
    check(selected not in (track, pad) and ui["componentSwatch"],
          "component highlight differs from copper/pad highlight and has a swatch",
          f"tokens={ui['highlightTokens']} swatch={ui['componentSwatch']}")
    check(ui["pin1Label"] == "引脚高亮" and ui["textStrokeLabel"] == "文字描边"
          and ui["autoLocateLabel"] == "定位到元件 / 网络"
          and not ui["textStrokeChecked"] and ui["autoLocateChecked"] is True,
          "pin-1 rename, text outline off and component/net locate on by default",
          f"pin1={ui['pin1Label']} stroke={ui['textStrokeChecked']} "
          f"locate={ui['autoLocateLabel']} checked={ui['autoLocateChecked']}")
    check(ui["autoLocateBtnPressed"] == "true" and ui["autoLocateBtnCircles"] == 2
          and ui["exactRefBtnCircles"] == 0,
          "toolbar locate toggle is on with crosshair icon; exact-ref icon replaced",
          f"pressed={ui['autoLocateBtnPressed']} locateCircles={ui['autoLocateBtnCircles']} "
          f"exactCircles={ui['exactRefBtnCircles']}")
    check(ui["holeEdge"] == "#6b7a76" and ui["holeEdgeSwatch"],
          "drill hole outline token and swatch present",
          f"edge={ui['holeEdge']} swatch={ui['holeEdgeSwatch']}")
    stroke = page.evaluate("""() => {
      const cb = document.getElementById('textStrokeCheckbox');
      const initial = cb.checked;
      cb.checked = true; cb.dispatchEvent(new Event('change', {bubbles: true}));
      const on = {state: IBOM.state.settings.textStroke, stored: IBOM.storage.read('textStroke')};
      cb.checked = initial; cb.dispatchEvent(new Event('change', {bubbles: true}));
      return {initial, on, restored: IBOM.state.settings.textStroke, checked: cb.checked};
    }""")
    check(stroke["initial"] is False and stroke["on"]["state"] is True
          and stroke["on"]["stored"] == "true" and stroke["restored"] is False
          and stroke["checked"] is False,
          "text outline switch defaults off and persists when toggled on",
          f"stroke={stroke}")
    check(ui["reset"] == ["本板", "通用", "全部"] and ui["groups"] == 7
          and all("reset" in (h or "") for h in ui["resetHandlers"])
          and ui["fabEdgeInput"] and ui["fabGraphInput"],
          "compact reset group and fabrication child switches present", f"ui={ui['reset']}")

    tips = page.evaluate("""() => {
      const parent = document.getElementById('silkscreenCheckbox');
      const old = parent.checked;
      parent.checked = false; parent.dispatchEvent(new Event('change', {bubbles: true}));
      const silk = document.querySelector('[data-color-vars="--pcb-silk-text"]');
      const byParent = {aria: silk.getAttribute('aria-disabled'),
                        pointer: getComputedStyle(silk).pointerEvents,
                        tip: silk.getAttribute('data-ant-tip')};
      const pcb = document.querySelector('[data-color-vars="--pcb-edge"]');
      IBOM.render.setColorEnabled('--pcb-edge', false);
      const byOverride = {aria: pcb.getAttribute('aria-disabled'),
                          pointer: getComputedStyle(pcb).pointerEvents,
                          tip: pcb.getAttribute('data-ant-tip')};
      IBOM.render.setColorEnabled('--pcb-edge', true);
      parent.checked = old; parent.dispatchEvent(new Event('change', {bubbles: true}));
      return {byParent, byOverride};
    }""")
    check(all(t["aria"] == "true" and t["pointer"] == "auto" and t["tip"]
              for t in (tips["byParent"], tips["byOverride"])),
          "disabled swatches keep tooltip available in every disable path", f"tips={tips}")

    # Tree 父行：文字是折叠热区；即便该父行自带 Switch，点文字也不能改开关。
    tree = page.evaluate("""() => {
      const click = el => el.dispatchEvent(new MouseEvent('click', {bubbles: true, cancelable: true}));
      const run = id => {
        const sw = document.querySelector(`[aria-controls="${id}"]`);
        const label = sw.closest('label.settings-tree-parent');
        const kids = document.getElementById(id);
        const input = label.querySelector('input[type=checkbox]');
        const before = input ? input.checked : null;
        const c0 = kids.classList.contains('settings-tree-collapsed');
        click(label.querySelector('.ant-form-label'));
        const c1 = kids.classList.contains('settings-tree-collapsed');
        const afterText = input ? input.checked : null;
        click(label.querySelector('.ant-form-label'));
        const c2 = kids.classList.contains('settings-tree-collapsed');
        if (input) click(input);
        const afterSwitch = input ? input.checked : null;
        const finalCollapsed = kids.classList.contains('settings-tree-collapsed');
        if (input && afterSwitch !== before) click(input);
        return {c0, c1, c2, before, afterText, afterSwitch, finalCollapsed,
                aria: sw.getAttribute('aria-expanded')};
      };
      return {withSwitch: run('fabricationSubLayers'), noSwitch: run('basicShapeLayers')};
    }""")
    ws, ns = tree["withSwitch"], tree["noSwitch"]
    check(ws["c0"] is True and ws["c1"] is False and ws["c2"] is True
          and ws["before"] == ws["afterText"] and ws["afterSwitch"] != ws["before"]
          and ws["finalCollapsed"] is True and ws["aria"] == "false"
          and ns["c0"] is True and ns["c1"] is False and ns["c2"] is True,
          "parent tree text toggles expansion only; switch stays a separate hit area",
          f"tree={tree}")


def settings_drawer_close(page):
    """设置抽屉头部无关闭按钮；点遮罩仍可关闭，焦点落在面板本身。"""
    state = page.evaluate("""() => {
      IBOM.bom.closeSettings();
      IBOM.bom.openSettings();
      const drawer = document.getElementById('settingsDrawer');
      return {
        open: drawer.classList.contains('open'),
        closeBtn: !!drawer.querySelector('.settings-close, .ant-drawer-close'),
        headerButtons: drawer.querySelectorAll('.settings-drawer-header button').length,
        focused: document.activeElement === drawer.querySelector('.settings-drawer-panel'),
      };
    }""")
    check(state["open"] and not state["closeBtn"] and state["headerButtons"] >= 2
          and state["focused"],
          "settings drawer has no header close button and focuses panel", f"state={state}")
    page.evaluate("() => document.querySelector('.settings-drawer-mask').click()")
    check(not page.evaluate(
          "document.getElementById('settingsDrawer').classList.contains('open')"),
          "settings drawer still closes by clicking the mask", "")


def row_cursor_follows_highlight_mode(page):
    """整行 pointer 只在「点击高亮」模式出现；hover 高亮模式点击无动作，不误导。"""
    orig = page.evaluate("IBOM.state.settings.highlightRowOnClick")
    page.evaluate("IBOM.bom.setHighlightRowOnClick(true)")
    page.locator("#bombody tr[data-idx]").first.hover()
    click_cursor = page.evaluate(
        "getComputedStyle(document.querySelector('#bombody tr[data-idx]')).cursor")
    click_cls = page.evaluate(
        "document.body.classList.contains('bom-row-click-highlight')")
    page.evaluate("IBOM.bom.setHighlightRowOnClick(false)")
    page.locator("#bombody tr[data-idx]").first.hover()
    hover_cursor = page.evaluate(
        "getComputedStyle(document.querySelector('#bombody tr[data-idx]')).cursor")
    hover_cls = page.evaluate(
        "document.body.classList.contains('bom-row-click-highlight')")
    page.evaluate("v => IBOM.bom.setHighlightRowOnClick(v)", orig)
    out = {"clickMode": {"cls": click_cls, "cursor": click_cursor},
           "hoverMode": {"cls": hover_cls, "cursor": hover_cursor},
           "restored": page.evaluate("IBOM.state.settings.highlightRowOnClick") == orig}
    check(out["clickMode"]["cls"] and out["clickMode"]["cursor"] == "pointer"
          and not out["hoverMode"]["cls"] and out["hoverMode"]["cursor"] == "auto"
          and out["restored"],
          "row pointer reflects click-to-highlight mode only", f"modes={out}")


def slider_wheel(page):
    out = page.evaluate("""async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      // 隔离前序测试的悬停定时器：util.js 的 300ms 悬停计时跨测试存活，
      // 若 wheelHoverEl 仍指向已关闭抽屉里的控件，本测试的 mouseover 会被
      // trackWheelHover 的同元素短路，第二个滑块永不 armed。
      document.body.dispatchEvent(new MouseEvent('mouseout', {bubbles: true}));
      window.dispatchEvent(new Event('blur'));
      await sleep(350);
      const hover = el => el.dispatchEvent(new MouseEvent('mouseover', {bubbles: true}));
      const leave = (el, to) => el.dispatchEvent(new MouseEvent('mouseout',
        {bubbles: true, relatedTarget: to}));
      const spin = (el, dy) => {
        const ev = new WheelEvent('wheel', {deltaY: dy, bubbles: true, cancelable: true});
        el.dispatchEvent(ev);
        return ev.defaultPrevented;
      };
      const el = document.getElementById('labelRatioRef'), rot = document.getElementById('boardRotation');
      const before = el.value, rb = rot.value;

      // 快速掠过：不调值、不吞页面滚动。
      hover(el);
      const quickPrevented = spin(el, -100);
      const quickIgnored = el.value === before && !quickPrevented;
      // 中途离开：计时撤销，之后同一位置滚轮仍不调值。
      hover(el);
      await sleep(120);
      leave(el, document.body);
      await sleep(250);
      const earlyPrevented = spin(el, -100);
      const earlyLeaveIgnored = el.value === before && !earlyPrevented;

      // 持续悬停超过阈值：滚轮调值并写入存储。
      hover(el);
      await sleep(350);
      const prevented = spin(el, -100);
      const after = el.value, stored = IBOM.storage.read('labelRatioRef');

      leave(el, rot);
      hover(rot);
      await sleep(350);
      const rotPrevented = spin(rot, 100);
      const ra = rot.value, rotStored = IBOM.storage.read('boardRotation');

      el.value = before; el.dispatchEvent(new Event('input', {bubbles: true}));
      rot.value = rb; rot.dispatchEvent(new Event('input', {bubbles: true}));
      return {before, quickIgnored, quickPrevented, earlyLeaveIgnored, earlyPrevented,
              after, stored, prevented, rb, ra, rotStored, rotPrevented};
    }""")
    check(out["quickIgnored"] and out["earlyLeaveIgnored"]
          and out["after"] == "0.41" and out["stored"] == "0.41"
          and out["ra"] == "-1" and out["rotStored"] == "-5"
          and out["prevented"] and out["rotPrevented"],
          "wheel adjusts sliders only after sustained hover, then persists", f"wheel={out}")

    guard = page.evaluate("""() => {
      const input = document.getElementById('dragCheckbox');
      const row = input.closest('label.ant-form-item');
      const text = row.querySelector('.ant-form-label');
      const before = input.checked, storedBefore = IBOM.storage.read('redrawOnDrag');
      text.dispatchEvent(new MouseEvent('click', {bubbles: true, cancelable: true}));
      const afterText = input.checked;
      input.click();
      const afterSwitch = input.checked, storedAfter = IBOM.storage.read('redrawOnDrag');
      input.click();
      return {before, afterText, afterSwitch, restored: input.checked,
              storedBefore, storedAfter};
    }""")
    check(guard["afterText"] == guard["before"]
          and guard["afterSwitch"] != guard["before"]
          and guard["restored"] == guard["before"]
          and guard["storedAfter"] != guard["storedBefore"],
          "settings switch toggles only on switch, not its label text", f"guard={guard}")

    numeric = page.evaluate("""async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const hover = el => el.dispatchEvent(new MouseEvent('mouseover', {bubbles: true}));
      const leave = (el, to) => el.dispatchEvent(new MouseEvent('mouseout',
        {bubbles: true, relatedTarget: to}));
      const spin = (el, dy) => el.dispatchEvent(new WheelEvent('wheel',
        {deltaY: dy, bubbles: true, cancelable: true}));
      const sw = document.querySelector('[data-color-vars="--pcb-edge"]');
      sw.click();
      const picker = IBOM.ui.activeColorPicker();
      if (!picker) return {open: false};
      picker.setColor('#123456');
      const input = picker.el.querySelector('.ant-color-picker-input-number[data-field="r"]');
      const alpha = picker.el.querySelector('.ant-color-picker-alpha-value');
      const before = input.value, alphaBefore = alpha.value;
      const base = picker.getBase();
      hover(input);
      await sleep(350);
      spin(input, -100);
      const after = input.value;
      leave(input, alpha);
      hover(alpha);
      await sleep(350);
      spin(alpha, 100);
      const alphaAfter = alpha.value, draft = picker.getColor();
      picker.cancel();
      return {open: true, before, after, alphaBefore, alphaAfter, base, draft,
              committed: document.querySelector('[data-color-vars="--pcb-edge"]')
                .querySelector('.ant-color-picker-color-block-inner').style.background};
    }""")
    check(numeric["open"] and int(numeric["after"]) == int(numeric["before"]) + 1
          and numeric["alphaAfter"] == "99%" and numeric["draft"] != numeric["base"],
          "wheel over color-picker numeric inputs steps draft values after hover",
          f"numeric={numeric}")

    snap = page.evaluate("""async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const spin = (el, dy) => el.dispatchEvent(new WheelEvent('wheel',
        {deltaY: dy, bubbles: true, cancelable: true}));
      const run = async (step, value, dir) => {
        const el = document.createElement('input');
        el.type = 'text'; el.setAttribute('role', 'spinbutton');
        el.setAttribute('inputmode', 'numeric');
        el.step = String(step);
        el.setAttribute('aria-valuemin', '0');
        el.setAttribute('aria-valuemax', '1000');
        el.value = String(value);
        document.body.appendChild(el);
        el.dispatchEvent(new MouseEvent('mouseover', {bubbles: true}));
        await sleep(350);
        spin(el, dir > 0 ? -100 : 100);
        const out = el.value;
        el.dispatchEvent(new MouseEvent('mouseout', {bubbles: true}));
        el.remove();
        return out;
      };
      return {intUp: await run(1, 10.5, 1), intDown: await run(1, 10.5, -1),
              decUp: await run(0.1, 2.35, 1), decDown: await run(0.1, 2.35, -1)};
    }""")
    check(snap["intUp"] == "11" and snap["intDown"] == "10"
          and snap["decUp"] == "2.4" and snap["decDown"] == "2.3",
          "wheel snaps off-grid values onto next/previous interval point",
          f"snap={snap}")

    # 颜色面板的 hue/alpha 是 div[role=slider]，应与 input 共用悬停+滚轮口径。
    slider = page.evaluate("""async () => {
      const sleep = ms => new Promise(r => setTimeout(r, ms));
      const sw = document.querySelector('[data-color-vars="--pcb-edge"]');
      sw.click();
      const picker = IBOM.ui.activeColorPicker();
      if (!picker) return {open: false};
      const hue = picker.el.querySelector('.ant-color-picker-hue-slider');
      const alpha = picker.el.querySelector('.ant-color-picker-alpha-slider');
      const hover = el => el.dispatchEvent(new MouseEvent('mouseover', {bubbles: true}));
      const spin = (el, dy) => {
        const ev = new WheelEvent('wheel', {deltaY: dy, bubbles: true, cancelable: true});
        el.dispatchEvent(ev);
        return ev.defaultPrevented;
      };
      const h0 = +hue.getAttribute('aria-valuenow');
      hover(hue); await sleep(350);
      const hp = spin(hue, -100), h1 = +hue.getAttribute('aria-valuenow');
      hover(alpha); await sleep(350);
      const ap = spin(alpha, 100), a1 = +alpha.getAttribute('aria-valuenow');
      picker.cancel();
      return {open: true, h0, h1, hp, a0: 100, a1, ap};
    }""")
    check(slider["open"] and slider["hp"] and slider["ap"]
          and slider["h1"] == slider["h0"] + 1 and slider["a1"] == 99,
          "wheel adjusts color-picker hue/alpha sliders after sustained hover",
          f"slider={slider}")


def layer_visibility(page):
    out = page.evaluate("""() => {
      const d = IBOM.state.allcanvas.front, s = IBOM.state.settings;
      function count() {
        const c = d.fab, a = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
        let n = 0; for (let i = 3; i < a.length; i += 4) if (a[i]) n++;
        return n;
      }
      const draw = () => { IBOM.render.drawBackground(d, true); return count(); };
      const old = [s.renderFabrication, s.renderFabricationText,
                   s.renderFabricationEdge, s.renderFabricationGraphics];
      s.renderFabrication = s.renderFabricationText = s.renderFabricationEdge = s.renderFabricationGraphics = true;
      const all = draw();
      s.renderFabricationEdge = false; const noEdge = draw();
      s.renderFabricationEdge = true; s.renderFabricationText = false; const noText = draw();
      s.renderFabricationText = true; s.renderFabricationGraphics = false;
      const orig = IBOM.data.drawingsOn;
      const fake = {type: 'polygon', pos: [0, 0], angle: 0, filled: true,
                    polygons: [[[-30,-30],[30,-30],[30,30],[-30,30]]]};
      IBOM.data.drawingsOn = function (layer, side) {
        const list = orig.apply(this, arguments);
        return layer === 'fabrication' && side === d.layer ? list.concat([fake]) : list;
      };
      const noPoly = draw();
      s.renderFabricationGraphics = true; const withPoly = draw();
      s.renderFabrication = false; const parentOff = draw();
      IBOM.data.drawingsOn = orig;
      [s.renderFabrication, s.renderFabricationText, s.renderFabricationEdge,
       s.renderFabricationGraphics] = old;
      draw();
      return {all, noEdge, noText, noPoly, withPoly, parentOff};
    }""")
    check(out["all"] > out["noEdge"] and out["all"] > out["noText"]
          and out["withPoly"] > out["noPoly"] and out["parentOff"] == 0,
          "fabrication edge/text/graphics/parent switches really hide drawing", f"pix={out}")

    toggle = page.evaluate("""() => {
      const edge = document.getElementById('fabricationEdgeCheckbox');
      edge.checked = false; edge.dispatchEvent(new Event('change', {bubbles: true}));
      const sw = document.querySelector('[data-color-vars="--pcb-fab-edge"]');
      const off = {state: IBOM.state.settings.renderFabricationEdge,
                   stored: IBOM.storage.read('fabricationEdgeVisible'),
                   rowDisabled: sw.dataset.rowDisabled, aria: sw.getAttribute('aria-disabled')};
      edge.checked = true; edge.dispatchEvent(new Event('change', {bubbles: true}));
      return {off, on: IBOM.state.settings.renderFabricationEdge};
    }""")
    check(toggle["off"] == {"state": False, "stored": "false",
                            "rowDisabled": "true", "aria": "true"}
          and toggle["on"] is True,
          "fabrication edge switch persists and disables its swatch", f"toggle={toggle}")


def colors_and_storage(page):
    out = page.evaluate("""() => {
      const root = document.getElementById('topmostdiv');
      IBOM.render.setCustomColor(['--pcb-edge'], '#111111');
      IBOM.bom.setTheme('dark');
      IBOM.render.setCustomColor(['--pcb-edge'], '#222222');
      const dark = getComputedStyle(root).getPropertyValue('--pcb-edge').trim();
      IBOM.bom.setTheme('light');
      const buckets = JSON.parse(JSON.stringify(IBOM.state.settings.customColors));
      const light = getComputedStyle(root).getPropertyValue('--pcb-edge').trim();
      IBOM.render.setCustomColor(['--pcb-edge'], null);
      const sw = document.querySelector('[data-color-vars="--pcb-edge"]');
      IBOM.render.setColorEnabled('--pcb-edge', false);
      const disabled = {aria: sw.getAttribute('aria-disabled'),
                        color: sw.querySelector('.ant-color-picker-color-block-inner').style.background};
      IBOM.render.setColorEnabled('--pcb-edge', true);
      const prefixes = {user: IBOM.storage.prefixFor('theme').startsWith('silkbom:user:v1:'),
                        board: IBOM.storage.prefixFor('bomCheckboxes').startsWith('silkbom:board:v1:')};
      IBOM.storage.write('theme', 'dark');
      const resetApis = ['reset', 'resetUser', 'resetAll'].every(k => typeof IBOM.storage[k] === 'function');
      IBOM.storage.resetAll();
      return {dark, light, buckets, disabled, prefixes, resetApis,
              cleared: IBOM.storage.read('theme') === null};
    }""")
    check(out["buckets"]["light"]["--pcb-edge"] == "#111111"
          and out["buckets"]["dark"]["--pcb-edge"] == "#222222"
          and out["light"] == "#111111" and out["dark"] == "#222222",
          "theme-aware color uses separate light/dark buckets", f"colors={out}")
    check(out["disabled"]["aria"] == "true" and out["disabled"]["color"] != "",
          "disabled color override hides effect but keeps chosen color", f"disabled={out['disabled']}")
    check(out["prefixes"]["user"] and out["prefixes"]["board"]
          and out["resetApis"] and out["cleared"],
          "user/board storage split and three-scope reset work", f"storage={out}")


def bom_checkbox(page):
    page.evaluate("IBOM.bom.closeSettings()")
    cb = page.locator("#bombody td.bom-checkbox input").first
    ref = page.locator("#bombody tr").first.get_attribute("data-ref") or "0"
    before = page.evaluate("""() => JSON.stringify(IBOM.state.settings.checkboxStoredRefs)""")
    cb.click()
    after = page.evaluate("""() => JSON.stringify(IBOM.state.settings.checkboxStoredRefs)""")
    check(before != after, "BOM checkbox writes stored refs", f"ref={ref} before={before} after={after}")
    check(not page.evaluate("typeof LZString !== 'undefined'"),
          "silkbom template stays LZString-free after interaction", "")
    widths = page.evaluate("""() => {
      const td = document.querySelector('#bombody td.bom-checkbox');
      const input = td.querySelector('input');
      const cols = document.querySelector('#bomheadtable colgroup');
      const idx = [...document.querySelectorAll('#bomheadtable th')]
        .findIndex(th => th.classList.contains('bom-checkbox'));
      const col = cols.querySelectorAll('col')[idx];
      return {colWidth: parseFloat(col.style.width), total: cols.querySelectorAll('col').length,
              tableW: document.getElementById('bomheadtable').getBoundingClientRect().width,
              inputW: input.getBoundingClientRect().width,
              preferredCheckbox: IBOM.pure.preferredColumnWidths(['checkbox'], 0)[0]};
    }""")
    actual_col = widths["colWidth"] / 100 * widths["tableW"]
    check(widths["preferredCheckbox"] == 26 and actual_col >= 25,
          "checkbox column min width fits checkbox plus small gaps",
          f"widths={widths} actualCol={actual_col:.1f}")


def bom_rebuild_scope(page):
    # 高价值契约：F/FB/B 改变 BOM 取层必须重建；同模式点击不重建；真模式切换重建。
    out = page.evaluate("""() => {
      const row = () => document.querySelector('#bombody tr');
      const origMode = IBOM.state.settings.bommode;
      const origLayout = IBOM.state.settings.canvaslayout;
      const first = row();
      const rowsBefore = document.querySelectorAll('#bombody tr').length;
      IBOM.bom.changeCanvasLayout(origLayout === 'FB' ? 'F' : 'FB');
      const afterLayout = row() !== first;   // 取层变了，行集合必须跟着换
      const layoutRow = row();
      IBOM.bom.changeBomMode(IBOM.state.settings.bommode);
      const afterSameMode = row() === layoutRow;  // 同模式点击是 no-op
      const other = origMode === 'grouped' ? 'ungrouped' : 'grouped';
      IBOM.bom.changeBomMode(other);
      const afterRealChange = row() !== layoutRow;
      IBOM.bom.changeBomMode(origMode);
      IBOM.bom.changeCanvasLayout(origLayout);
      return {rowsBefore, afterLayout, afterSameMode, afterRealChange,
              modeRestored: IBOM.state.settings.bommode === origMode,
              layoutRestored: IBOM.state.settings.canvaslayout === origLayout,
              rowsAfter: document.querySelectorAll('#bombody tr').length};
    }""")
    check(out["rowsBefore"] > 0 and out["afterLayout"] and out["afterSameMode"]
          and out["afterRealChange"] and out["modeRestored"] and out["layoutRestored"]
          and out["rowsAfter"] == out["rowsBefore"],
          "layout rebuilds BOM rows; same-mode click does not; real mode change does",
          f"scope={out}")


def bom_rebuild_idempotence(page):
    # 结构未变时重复建表必须幂等；force=true 才强制重建 716 行 DOM。
    out = page.evaluate("""() => {
      const row = () => document.querySelector('#bombody tr');
      const first = row();
      const before = document.querySelectorAll('#bombody tr').length;
      IBOM.bom.populateBomTable();                 // 无状态变化：保留行 DOM
      const afterSame = row() === first;
      IBOM.bom.populateBomTable();                 // 再调用一次仍幂等
      const afterTwice = row() === first;
      IBOM.bom.populateBomTable(true);             // 逃生口：必须重建
      const afterForce = row() !== first;
      return {before, afterSame, afterTwice, afterForce,
              rowsAfter: document.querySelectorAll('#bombody tr').length};
    }""")
    check(out["before"] > 0 and out["afterSame"] and out["afterTwice"]
          and out["afterForce"] and out["rowsAfter"] == out["before"],
          "repeated populateBomTable is idempotent; force=true rebuilds",
          f"idempotence={out}")


def highlight_row_mode_switches_event(page):
    # 行事件走 tbody 委托：切换 click/hover 不重建表格，但事件响应必须切换。
    out = page.evaluate("""() => {
      const orig = IBOM.state.settings.highlightRowOnClick;
      function probe(mode, type) {
        IBOM.bom.setHighlightRowOnClick(mode);     // 纯设置，不应重建
        IBOM.bom.populateBomTable(true);           // 重建以清除上次高亮
        const first = document.querySelector('#bombody tr[data-idx]');
        first.dispatchEvent(new MouseEvent(type, {bubbles: true, cancelable: true}));
        return IBOM.state.highlightedFootprints.size > 0;
      }
      const clickMode = {hover: probe(true, 'mousemove'), click: probe(true, 'mousedown')};
      const hoverMode = {hover: probe(false, 'mousemove'), click: probe(false, 'mousedown')};
      IBOM.bom.setHighlightRowOnClick(orig);
      IBOM.bom.populateBomTable(true);
      return {clickMode, hoverMode, restored: IBOM.state.settings.highlightRowOnClick === orig};
    }""")
    out_click = out["clickMode"]
    out_hover = out["hoverMode"]
    check(not out_click["hover"] and out_click["click"]
          and out_hover["hover"] and not out_hover["click"]
          and out["restored"],
          "highlightRowOnClick switches row event behavior without rebuild",
          f"mode={out}")


def checkbox_reducer_shared_by_all_paths(page):
    # 三套勾选写路径共用单一 reducer：验证运行时确实注入了 applyCheckboxRefs，
    # 且行内勾选经它写入后存储 csv 与 markedFootprints 一致。
    out = page.evaluate("""() => {
      if (typeof IBOM.pure.applyCheckboxRefs !== 'function')
        return {injected: false};
      IBOM.bom.setBomCheckboxes('已焊接');
      IBOM.bom.setMarkWhenChecked('已焊接');
      IBOM.state.settings.checkboxStoredRefs['已焊接'] = '';
      IBOM.storage.write('checkbox_已焊接', '');
      IBOM.state.markedFootprints.clear();

      // 模拟批量路径入口（setRefsCheckboxState 走同一 reducer）。
      const refs = pcbdata.footprints.slice(0, 2).map((f, i) => [f.ref, i]);
      IBOM.bom.setRefsCheckboxState('已焊接', refs, true);
      const csv = IBOM.state.settings.checkboxStoredRefs['已焊接'];
      const store = IBOM.storage.read('checkbox_已焊接');
      const marked = [0, 1].every(i => IBOM.state.markedFootprints.has(i));
      // 幂等：再勾一次不变。
      IBOM.bom.setRefsCheckboxState('已焊接', refs, true);
      const csv2 = IBOM.state.settings.checkboxStoredRefs['已焊接'];
      return {injected: true, csv, store, marked, csv2};
    }""")
    check(out.get("injected") and out["csv"] == "0,1"
          and out["store"] == "0,1" and out["marked"] and out["csv2"] == "0,1",
          "checkbox reducer injected and shared by batch path with marked linkage",
          f"reducer={out}")


def render_dispatch_no_duplicate_paint(page):
    # 渲染调度防退化：纯设置切换不重绘；同一状态重复点击不重复画；
    # 状态变化才画一次。锁定已实测的正确帧行为，避免后续“统一调度”回归。
    out = page.evaluate("""() => {
      let calls = 0;
      const orig = IBOM.render.renderNow;
      IBOM.render.renderNow = function(scope, level){
        // 定位成功时会把 highlight 升级为 full，两者都算一次绘制。
        if (scope === 'all' && (level === 'highlight' || level === 'full')) calls++;
        return orig.apply(this, arguments);
      };
      try {
        IBOM.state.highlightedFootprints.clear();
        IBOM.state.highlightedNet = null;
        IBOM.render.renderNow('all', 'highlight');
        const baseline = calls;

        for (let i = 0; i < 4; i++)
          IBOM.bom.setHighlightRowOnClick(!IBOM.state.settings.highlightRowOnClick);
        const afterSettings = calls;

        const rows = document.querySelectorAll('#bombody tr[data-idx]');
        const click = (row) => row.dispatchEvent(new MouseEvent('mousedown', {bubbles:true, cancelable:true}));
        click(rows[0]);
        const afterFirst = calls;
        click(rows[0]);                // 同状态再点：不应重复重绘
        const afterSame = calls;

        click(rows[1]);                // 换一行（不同 footprint）：状态变化，必须重绘一次
        const afterOtherRow = calls;
        return {baseline, afterSettings, afterFirst, afterSame, afterOtherRow};
      } finally {
        IBOM.render.renderNow = orig;
      }
    }""")
    check(out["afterSettings"] == out["baseline"]
          and out["afterFirst"] > out["afterSettings"]
          and out["afterSame"] == out["afterFirst"]
          and out["afterOtherRow"] > out["afterSame"],
          "render dispatch: pure settings skip paint, repeat click idempotent, state change repaints",
          f"dispatch={out}")


def render_request_unified_priority(page):
    # 统一调度入口：requestRender 只登记 dirty（同帧合帧），renderNow 立即落地；
    # 优先级 highlight < full < size 不可被低档降级；flush 后 pending 必须清空。
    out = page.evaluate("""() => {
      const R = IBOM.render;
      const proto = CanvasRenderingContext2D.prototype;
      const origClear = proto.clearRect;
      let n = 0;
      proto.clearRect = function(){ n++; return origClear.apply(this, arguments); };
      try {
        R.renderNow('all', 'size');   // 清掉页面遗留 pending
        n = 0;
        R.requestRender('front', 'full');
        const immediate = n;
        const s1 = R.pendingRenderStates();
        R.requestRender('front', 'highlight');   // 低档不得降级
        const s2 = R.pendingRenderStates();
        R.requestRender('all', 'size');          // 高档升级（含 back）
        const s3 = R.pendingRenderStates();
        R.requestRender('front', 'full');        // full 不得降级 size
        const s4 = R.pendingRenderStates();
        R.renderNow('all', 'highlight');         // 同步落地：size 胜出 → 双面全量
        const afterNow = n;
        const s5 = R.pendingRenderStates();
        return {immediate, s1, s2, s3, s4, afterNow, s5};
      } finally {
        proto.clearRect = origClear;
      }
    }""")
    check(out["immediate"] == 0
          and out["s1"]["front"] == "full" and not out["s1"].get("back")
          and out["s2"]["front"] == "full"
          and out["s3"]["front"] == "size" and out["s3"]["back"] == "size"
          and out["s4"]["front"] == "size"
          and out["afterNow"] > 0
          and not out["s5"],
          "unified render: rAF coalescing, level priority, sync drain",
          f"unified={out}")


def row_locate_behavior(page):
    # 阶段 2：BOM 行定位。点击立即居中；hover 停留才定位；快速划过不跳；
    # 关闭开关后仅高亮不改 transform。用画布真实 transform 验证“居中”，
    # 不复用 centerOnFootprints 的反解公式，避免自证。
    out = page.evaluate("""async () => {
      const R = IBOM.render;
      const all = IBOM.state.allcanvas;
      const origCenter = R.centerOnFootprints;
      const origNow = R.renderNow;
      const origHighlight = IBOM.state.settings.highlightRowOnClick;
      const origLocate = IBOM.state.settings.autoLocateOnRowClick;
      let calls = [], levels = [];

      R.centerOnFootprints = function (refs) {
        calls.push((refs || []).map(r => r[0]).join(','));
        return origCenter.apply(this, arguments);
      };
      R.renderNow = function (scope, level) {
        levels.push(scope + ':' + level);
        return origNow.apply(this, arguments);
      };

      const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
      const label = refs => (refs || []).map(r => r[0]).join(',');

      function refsBounds(refs) {
        let b = null;
        for (const r of (refs || [])) {
          const fp = pcbdata.footprints[r && r[1]];
          const bb = fp && IBOM.pure.footprintBBoxBounds(fp.bbox);
          if (!bb) continue;
          b = b ? {
            minx: Math.min(b.minx, bb.minx), miny: Math.min(b.miny, bb.miny),
            maxx: Math.max(b.maxx, bb.maxx), maxy: Math.max(b.maxy, bb.maxy)
          } : bb;
        }
        return b;
      }
      function score(row) {
        const b = refsBounds(row._references);
        return b ? Math.min(b.maxx - b.minx, b.maxy - b.miny) : Infinity;
      }
      function pickRows() {
        const rows = Array.from(document.querySelectorAll('#bombody tr[data-idx]'))
          .filter(r => r.style.display !== 'none' && refsBounds(r._references));
        rows.sort((a, b) => score(a) - score(b));
        return {a: rows[0], b: rows.find(r => r !== rows[0])};
      }
      function snapshot() {
        const t = all.front.transform;
        return {zoom: t.zoom, panx: t.panx, pany: t.pany};
      }
      function centerError(refs, key) {
        const ld = all[key];
        if (!ld || !ld.bg || !ld.bg.width || !ld.bg.height) return null;
        const b = refsBounds(refs);
        if (!b) return null;
        const p = [(b.minx + b.maxx) / 2, (b.miny + b.maxy) / 2];
        const m = ld.bg.getContext('2d').getTransform();
        const x = m.a * p[0] + m.c * p[1] + m.e;
        const y = m.b * p[0] + m.d * p[1] + m.f;
        return Math.round(Math.max(
          Math.abs(x - ld.bg.width / 2), Math.abs(y - ld.bg.height / 2)) * 100) / 100;
      }
      function reset() {
        for (const key of Object.keys(all)) {
          const t = all[key].transform;
          t.zoom = 1; t.panx = 0; t.pany = 0;
        }
        R.renderNow('all', 'full');
        calls = []; levels = [];
      }
      function mousedown(row) {
        row.dispatchEvent(new MouseEvent('mousedown', {bubbles: true, cancelable: true}));
      }
      function mousemove(row) {
        row.dispatchEvent(new MouseEvent('mousemove', {bubbles: true, cancelable: true}));
      }

      try {
        IBOM.bom.setHighlightRowOnClick(true);
        IBOM.bom.setAutoLocateOnRowClick(true);
        IBOM.bom.populateBomTable(true);
        const clickRows = pickRows();
        reset();
        const clickBefore = snapshot();
        mousedown(clickRows.a);
        const click = {
          expected: label(clickRows.a._references),
          calls: calls.slice(), levels: levels.slice(), before: clickBefore,
          after: snapshot(), zoom: all.front.transform.zoom,
          errFront: centerError(clickRows.a._references, 'front'),
          errBack: centerError(clickRows.a._references, 'back'),
          highlighted: Array.from(clickRows.a._references).every((r, i) =>
            IBOM.state.highlightedFootprints.has(r[1]))
        };
        click.changed = JSON.stringify(click.after) !== JSON.stringify(click.before);

        // 手动平移后再点同一行：应重新居中；视图未变时再点不应重复重绘。
        for (const key of Object.keys(all)) {
          all[key].transform.panx += 37;
          all[key].transform.pany -= 29;
        }
        R.renderNow('all', 'full');
        const repeatBefore = snapshot();
        const repeatCallAt = calls.length, repeatLevelAt = levels.length;
        mousedown(clickRows.a);
        const repeat = {
          calls: calls.slice(repeatCallAt), levels: levels.slice(repeatLevelAt),
          before: repeatBefore, after: snapshot(),
          errFront: centerError(clickRows.a._references, 'front')
        };
        repeat.changed = JSON.stringify(repeat.after) !== JSON.stringify(repeat.before);
        const quietCallAt = calls.length, quietLevelAt = levels.length;
        mousedown(clickRows.a);
        const quiet = {
          calls: calls.slice(quietCallAt), levels: levels.slice(quietLevelAt)
        };

        IBOM.bom.setHighlightRowOnClick(false);
        IBOM.bom.populateBomTable(true);
        const hoverRows = pickRows();
        reset();
        const hoverBefore = snapshot();
        mousemove(hoverRows.a);
        const hoverImmediate = {
          calls: calls.slice(), levels: levels.slice(), before: hoverBefore,
          after: snapshot()
        };
        hoverImmediate.changed = JSON.stringify(hoverImmediate.after) !==
          JSON.stringify(hoverImmediate.before);
        await sleep(230);
        const hoverDwell = {
          expected: label(hoverRows.a._references),
          calls: calls.slice(), levels: levels.slice(), after: snapshot(),
          errFront: centerError(hoverRows.a._references, 'front'),
          errBack: centerError(hoverRows.a._references, 'back')
        };
        hoverDwell.changed = JSON.stringify(hoverDwell.after) !==
          JSON.stringify(hoverBefore);

        IBOM.bom.populateBomTable(true);
        const sweepRows = pickRows();
        reset();
        const sweepBefore = snapshot();
        mousemove(sweepRows.a);
        await sleep(60);
        mousemove(sweepRows.b);
        await sleep(60);
        const sweepMid = {
          calls: calls.slice(), levels: levels.slice(), after: snapshot()
        };
        sweepMid.changed = JSON.stringify(sweepMid.after) !==
          JSON.stringify(sweepBefore);
        await sleep(150);
        const sweepAfter = {
          expectedB: label(sweepRows.b._references),
          calls: calls.slice(), levels: levels.slice(), after: snapshot(),
          errB: centerError(sweepRows.b._references, 'front'),
          errA: centerError(sweepRows.a._references, 'front')
        };

        IBOM.bom.setHighlightRowOnClick(true);
        IBOM.bom.setAutoLocateOnRowClick(false);
        IBOM.bom.populateBomTable(true);
        const offRows = pickRows();
        reset();
        const offBefore = snapshot();
        mousedown(offRows.a);
        const off = {
          calls: calls.slice(), levels: levels.slice(), before: offBefore,
          after: snapshot(),
          checked: document.getElementById('autoLocateOnRowClickCheckbox').checked,
          pressed: document.getElementById('auto-locate-btn')?.getAttribute('aria-pressed'),
          stored: IBOM.storage.read('autoLocateOnRowClick'),
          highlighted: Array.from(offRows.a._references).every((r, i) =>
            IBOM.state.highlightedFootprints.has(r[1]))
        };
        off.changed = JSON.stringify(off.after) !== JSON.stringify(off.before);
        IBOM.util.initDefaults();
        off.restored = {
          setting: IBOM.state.settings.autoLocateOnRowClick,
          checked: document.getElementById('autoLocateOnRowClickCheckbox').checked
        };

        // 工具栏快捷按钮与设置面板是同一个开关：点击按钮应恢复定位并立刻生效。
        IBOM.bom.toggleAutoLocateOnRowClick();
        const quick = {
          expected: label(offRows.a._references),
          pressed: document.getElementById('auto-locate-btn')?.getAttribute('aria-pressed'),
          checked: document.getElementById('autoLocateOnRowClickCheckbox').checked,
          stored: IBOM.storage.read('autoLocateOnRowClick')
        };
        reset();
        mousedown(offRows.a);
        quick.calls = calls.slice();
        quick.levels = levels.slice();
        quick.changed = JSON.stringify(snapshot()) !== JSON.stringify(offBefore);

        return {click, repeat, quiet, hoverImmediate, hoverDwell, sweepMid, sweepAfter, off, quick};
      } finally {
        IBOM.bom.setAutoLocateOnRowClick(origLocate);
        IBOM.bom.setHighlightRowOnClick(origHighlight);
        IBOM.bom.populateBomTable(true);
        for (const key of Object.keys(all)) {
          const t = all[key].transform;
          t.zoom = 1; t.panx = 0; t.pany = 0;
        }
        origNow('all', 'full');
        R.centerOnFootprints = origCenter;
        R.renderNow = origNow;
      }
    }""")
    click = out["click"]
    check(click["calls"] == [click["expected"]]
          and "all:full" in click["levels"]
          and click["changed"] and 1 < click["zoom"] <= 4
          and click["errFront"] is not None and click["errFront"] < 1
          and (click["errBack"] is None or click["errBack"] < 1)
          and click["highlighted"],
          "BOM row click centers component and zooms canvas",
          f"click={click}")
    repeat = out["repeat"]
    quiet = out["quiet"]
    check(repeat["calls"] == [click["expected"]]
          and "all:full" in repeat["levels"]
          and repeat["changed"]
          and repeat["errFront"] is not None and repeat["errFront"] < 1
          and quiet["calls"] == [click["expected"]] and quiet["levels"] == [],
          "repeat click re-centers after pan; unchanged view skips repaint",
          f"repeat={repeat} quiet={quiet}")
    hover = out["hoverDwell"]
    immediate = out["hoverImmediate"]
    check(not immediate["changed"] and immediate["calls"] == []
          and "all:highlight" in immediate["levels"]
          and hover["calls"] == [hover["expected"]]
          and "all:full" in hover["levels"]
          and hover["changed"]
          and hover["errFront"] is not None and hover["errFront"] < 1
          and (hover["errBack"] is None or hover["errBack"] < 1),
          "BOM row hover locates only after dwell",
          f"immediate={immediate} dwell={hover}")
    mid = out["sweepMid"]
    swept = out["sweepAfter"]
    check(not mid["changed"] and mid["calls"] == []
          and swept["calls"] == [swept["expectedB"]]
          and swept["errB"] is not None and swept["errB"] < 1
          and (swept["errA"] is None or swept["errA"] > 1),
          "fast row sweep does not jump canvas to earlier rows",
          f"mid={mid} after={swept}")
    off = out["off"]
    check(off["calls"] == [] and not off["changed"]
          and off["checked"] is False and off["pressed"] == "false"
          and off["stored"] == "false"
          and off["restored"]["setting"] is False
          and off["restored"]["checked"] is False
          and off["highlighted"],
          "auto locate off keeps row highlight and survives defaults reload",
          f"off={off}")
    quick = out["quick"]
    check(quick["pressed"] == "true" and quick["checked"] is True
          and quick["stored"] == "true"
          and quick["calls"] == [quick["expected"]]
          and "all:full" in quick["levels"] and quick["changed"],
          "toolbar locate toggle re-enables locating immediately",
          f"quick={quick}")


def row_highlight_mode_button(page):
    # 工具栏按钮与设置面板是同一个「点击/悬停高亮」开关：双向同步状态、
    # storage、aria-pressed、data-ant-tip/data-i18n-title 与行光标类。
    # 这三个按钮不写原生 title，避免点击后浏览器在自定义气泡外再弹原生气泡。
    out = page.evaluate("""() => {
      const btn = document.getElementById('highlight-mode-btn');
      const cb = document.getElementById('highlightRowOnClickCheckbox');
      const orig = IBOM.state.settings.highlightRowOnClick;
      const clickHint = IBOM.i18n.text('menu.highlightRowClickHint');
      const hoverHint = IBOM.i18n.text('menu.highlightRowHoverHint');
      function snap() {
        return {
          pressed: btn.getAttribute('aria-pressed'),
          tip: btn.getAttribute('data-ant-tip'),
          nativeTitle: btn.getAttribute('title'),
          aria: btn.getAttribute('aria-label'),
          i18n: btn.getAttribute('data-i18n-title'),
          checked: cb.checked,
          stored: IBOM.storage.read('highlightRowOnClick'),
          state: IBOM.state.settings.highlightRowOnClick,
          clickCursor: document.body.classList.contains('bom-row-click-highlight')
        };
      }
      try {
        const initial = snap();
        IBOM.bom.toggleHighlightRowOnClick();
        const hover = snap();
        IBOM.bom.toggleHighlightRowOnClick();
        const click = snap();
        cb.checked = false;
        cb.dispatchEvent(new Event('change', {bubbles: true}));
        const viaCheckbox = snap();
        return {initial, hover, click, viaCheckbox, clickHint, hoverHint};
      } finally {
        IBOM.bom.setHighlightRowOnClick(orig);
      }
    }""")
    initial = out["initial"]
    hover = out["hover"]
    click = out["click"]
    via_checkbox = out["viaCheckbox"]
    base = (initial["pressed"] == "true" and initial["checked"] is True
            and initial["state"] is True and initial["stored"] == "true"
            and initial["clickCursor"] is True
            and initial["i18n"] == "menu.highlightRowClickHint"
            and initial["tip"] == out["clickHint"]
            and initial["nativeTitle"] is None
            and initial["aria"] == out["clickHint"])
    check(base, "highlight mode toolbar button starts in click mode",
          f"initial={initial}")
    switched = (hover["pressed"] == "false" and hover["checked"] is False
                and hover["state"] is False and hover["stored"] == "false"
                and hover["clickCursor"] is False
                and hover["i18n"] == "menu.highlightRowHoverHint"
                and hover["tip"] == out["hoverHint"]
                and hover["nativeTitle"] is None
                and hover["aria"] == out["hoverHint"]
                and click["pressed"] == "true" and click["checked"] is True
                and click["state"] is True and click["stored"] == "true"
                and click["clickCursor"] is True
                and click["i18n"] == "menu.highlightRowClickHint"
                and click["tip"] == out["clickHint"]
                and click["nativeTitle"] is None)
    check(switched, "toolbar button toggles click/hover highlight mode both ways",
          f"hover={hover} click={click}")
    check(via_checkbox["pressed"] == "false" and via_checkbox["checked"] is False
          and via_checkbox["state"] is False and via_checkbox["stored"] == "false"
          and via_checkbox["clickCursor"] is False
          and via_checkbox["i18n"] == "menu.highlightRowHoverHint",
          "settings switch keeps toolbar button in sync",
          f"viaCheckbox={via_checkbox}")


def row_locate_long_axis_fit(page):
    # 定位必须同时约束长宽：长条目标不能被短边公式放到溢出画布。
    out = page.evaluate("""() => {
      const R = IBOM.render, all = IBOM.state.allcanvas;
      const origHighlight = IBOM.state.settings.highlightRowOnClick;
      const origLocate = IBOM.state.settings.autoLocateOnRowClick;
      function refsBounds(refs) {
        let b = null;
        for (const r of (refs || [])) {
          const fp = pcbdata.footprints[r && r[1]];
          const bb = fp && IBOM.pure.footprintBBoxBounds(fp.bbox);
          if (!bb) continue;
          b = b ? {
            minx: Math.min(b.minx, bb.minx), miny: Math.min(b.miny, bb.miny),
            maxx: Math.max(b.maxx, bb.maxx), maxy: Math.max(b.maxy, bb.maxy)
          } : bb;
        }
        return b;
      }
      function aspect(row) {
        const b = refsBounds(row._references);
        if (!b) return 0;
        const w = b.maxx - b.minx, h = b.maxy - b.miny;
        return w > 0 && h > 0 ? Math.max(w / h, h / w) : 0;
      }
      function cornersInside(bounds, key) {
        const ld = all[key];
        if (!ld || !ld.bg || !ld.bg.width || !ld.bg.height) return null;
        const m = ld.bg.getContext('2d').getTransform();
        const pts = [
          [bounds.minx, bounds.miny], [bounds.minx, bounds.maxy],
          [bounds.maxx, bounds.miny], [bounds.maxx, bounds.maxy]
        ].map(p => ({
          x: m.a * p[0] + m.c * p[1] + m.e,
          y: m.b * p[0] + m.d * p[1] + m.f
        }));
        return pts.every(p => p.x >= 1 && p.y >= 1 &&
          p.x <= ld.bg.width - 1 && p.y <= ld.bg.height - 1);
      }
      try {
        IBOM.bom.setHighlightRowOnClick(true);
        IBOM.bom.setAutoLocateOnRowClick(true);
        IBOM.bom.populateBomTable(true);
        const rows = Array.from(document.querySelectorAll('#bombody tr[data-idx]'))
          .filter(r => r.style.display !== 'none' && refsBounds(r._references));
        rows.sort((a, b) => aspect(b) - aspect(a));
        const row = rows[0];
        const bounds = refsBounds(row._references);
        for (const key of Object.keys(all)) {
          const t = all[key].transform;
          t.zoom = 1; t.panx = 0; t.pany = 0;
        }
        R.renderNow('all', 'full');
        row.dispatchEvent(new MouseEvent('mousedown', {bubbles: true, cancelable: true}));
        return {
          ref: row._references.map(r => r[0]).join(','),
          aspect: Math.round(aspect(row) * 100) / 100,
          zoom: all.front.transform.zoom,
          frontInside: cornersInside(bounds, 'front'),
          backInside: cornersInside(bounds, 'back')
        };
      } finally {
        IBOM.bom.setAutoLocateOnRowClick(origLocate);
        IBOM.bom.setHighlightRowOnClick(origHighlight);
        IBOM.bom.populateBomTable(true);
        for (const key of Object.keys(all)) {
          const t = all[key].transform;
          t.zoom = 1; t.panx = 0; t.pany = 0;
        }
        IBOM.render.renderNow('all', 'full');
      }
    }""")
    check(out["aspect"] >= 2
          and out["zoom"] > 1 and out["zoom"] <= 4
          and out["frontInside"] is True
          and (out["backInside"] is None or out["backInside"] is True),
          "locate fit respects both width and height for elongated targets",
          f"long-axis={out}")


def netlist_row_locate_behavior(page):
    # netlist 行没有 refs：点击/hover 应按网络几何定位，关闭开关后只高亮。
    out = page.evaluate("""async () => {
      const R = IBOM.render, all = IBOM.state.allcanvas;
      const origMode = IBOM.state.settings.bommode;
      const origHighlight = IBOM.state.settings.highlightRowOnClick;
      const origLocate = IBOM.state.settings.autoLocateOnRowClick;
      const origCenterNet = R.centerOnNet;
      const origCenterFootprints = R.centerOnFootprints;
      const origNow = R.renderNow;
      let netCalls = [], fpCalls = 0, levels = [];
      R.centerOnNet = function (net) {
        netCalls.push(net == null ? '' : String(net));
        return origCenterNet.apply(this, arguments);
      };
      R.centerOnFootprints = function () {
        fpCalls++;
        return origCenterFootprints.apply(this, arguments);
      };
      R.renderNow = function (scope, level) {
        levels.push(scope + ':' + level);
        return origNow.apply(this, arguments);
      };

      const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
      function netFromRow(row) {
        const txt = row._cells.net.textContent.trim();
        return txt === '<no net>' ? '' : txt;
      }
      function netBounds(net) {
        let b = null;
        const pseudo = net === '' || net === R.NO_NET_COPPER;
        function add(x, y) {
          const p = {minx: x, miny: y, maxx: x, maxy: y};
          b = b ? {
            minx: Math.min(b.minx, p.minx), miny: Math.min(b.miny, p.miny),
            maxx: Math.max(b.maxx, p.maxx), maxy: Math.max(b.maxy, p.maxy)
          } : p;
        }
        for (const fp of pcbdata.footprints) {
          for (const pad of fp.pads) {
            const match = pseudo
              ? R.netKeyForPad(pad) === R.NO_NET_COPPER
              : pad.net === net;
            if (match && pad.pos) add(pad.pos[0], pad.pos[1]);
          }
        }
        if (!pseudo) {
          for (const layer of ['F', 'B']) {
            for (const t of IBOM.data.tracksOn(layer)) {
              if (t.net !== net) continue;
              if (t.start) add(t.start[0], t.start[1]);
              if (t.end) add(t.end[0], t.end[1]);
              if (t.center) add(t.center[0], t.center[1]);
            }
          }
        }
        return b;
      }
      function centerError(bounds, key) {
        const ld = all[key];
        if (!ld || !ld.bg || !ld.bg.width || !ld.bg.height || !bounds) return null;
        const p = [(bounds.minx + bounds.maxx) / 2, (bounds.miny + bounds.maxy) / 2];
        const m = ld.bg.getContext('2d').getTransform();
        return Math.round(Math.max(
          Math.abs(m.a * p[0] + m.c * p[1] + m.e - ld.bg.width / 2),
          Math.abs(m.b * p[0] + m.d * p[1] + m.f - ld.bg.height / 2)) * 100) / 100;
      }
      function snapshot() {
        const t = all.front.transform;
        return {zoom: t.zoom, panx: t.panx, pany: t.pany};
      }
      function reset() {
        for (const key of Object.keys(all)) {
          const t = all[key].transform;
          t.zoom = 1; t.panx = 0; t.pany = 0;
        }
        R.renderNow('all', 'full');
        netCalls = []; fpCalls = 0; levels = [];
      }
      function visibleRow(net) {
        return Array.from(document.querySelectorAll('#bombody tr[data-idx]'))
          .find(r => r.style.display !== 'none' && netFromRow(r) === net);
      }
      function mousedown(row) {
        row.dispatchEvent(new MouseEvent('mousedown', {bubbles: true, cancelable: true}));
      }
      function mousemove(row) {
        row.dispatchEvent(new MouseEvent('mousemove', {bubbles: true, cancelable: true}));
      }

      try {
        IBOM.bom.setHighlightRowOnClick(true);
        IBOM.bom.setAutoLocateOnRowClick(true);
        IBOM.bom.changeBomMode('netlist');
        const wanted = 'B19_UART5_RXD';
        IBOM.bom.updateRefLookup(wanted);
        const row = visibleRow(wanted);
        const bounds = netBounds(wanted);
        reset();
        const clickBefore = snapshot();
        mousedown(row);
        const click = {
          net: wanted, calls: netCalls.slice(), fpCalls, levels: levels.slice(),
          before: clickBefore, after: snapshot(),
          errFront: centerError(bounds, 'front'), errBack: centerError(bounds, 'back'),
          highlightedNet: IBOM.state.highlightedNet
        };
        click.changed = JSON.stringify(click.after) !== JSON.stringify(click.before);

        IBOM.bom.setHighlightRowOnClick(false);
        IBOM.bom.populateBomTable(true);
        IBOM.bom.changeBomMode('netlist');
        IBOM.bom.updateRefLookup(wanted);
        const hoverRow = visibleRow(wanted);
        reset();
        const hoverBefore = snapshot();
        mousemove(hoverRow);
        const immediate = {
          calls: netCalls.slice(), levels: levels.slice(), after: snapshot()
        };
        immediate.changed = JSON.stringify(immediate.after) !== JSON.stringify(hoverBefore);
        await sleep(230);
        const dwell = {
          calls: netCalls.slice(), levels: levels.slice(), after: snapshot(),
          errFront: centerError(bounds, 'front')
        };
        dwell.changed = JSON.stringify(dwell.after) !== JSON.stringify(hoverBefore);

        IBOM.bom.setHighlightRowOnClick(true);
        IBOM.bom.setAutoLocateOnRowClick(false);
        IBOM.bom.populateBomTable(true);
        IBOM.bom.changeBomMode('netlist');
        IBOM.bom.updateRefLookup(wanted);
        const offRow = visibleRow(wanted);
        reset();
        const offBefore = snapshot();
        mousedown(offRow);
        const off = {
          calls: netCalls.slice(), levels: levels.slice(),
          before: offBefore, after: snapshot(),
          highlightedNet: IBOM.state.highlightedNet,
          checked: document.getElementById('autoLocateOnRowClickCheckbox').checked
        };
        off.changed = JSON.stringify(off.after) !== JSON.stringify(off.before);

        IBOM.bom.setAutoLocateOnRowClick(true);
        IBOM.bom.updateRefLookup('');
        reset();
        const pseudoBounds = netBounds(R.NO_NET_COPPER);
        R.centerOnNet(R.NO_NET_COPPER);
        const pseudo = {
          errFront: centerError(pseudoBounds, 'front'),
          errBack: centerError(pseudoBounds, 'back')
        };

        return {click, immediate, dwell, off, pseudo};
      } finally {
        IBOM.bom.updateRefLookup('');
        IBOM.bom.setAutoLocateOnRowClick(origLocate);
        IBOM.bom.setHighlightRowOnClick(origHighlight);
        IBOM.bom.changeBomMode(origMode);
        IBOM.bom.populateBomTable(true);
        for (const key of Object.keys(all)) {
          const t = all[key].transform;
          t.zoom = 1; t.panx = 0; t.pany = 0;
        }
        origNow('all', 'full');
        R.centerOnNet = origCenterNet;
        R.centerOnFootprints = origCenterFootprints;
        R.renderNow = origNow;
      }
    }""")
    click = out["click"]
    check(click["calls"] == [click["net"]] and click["fpCalls"] == 0
          and "all:full" in click["levels"] and click["changed"]
          and click["errFront"] is not None and click["errFront"] < 30
          and (click["errBack"] is None or click["errBack"] < 30)
          and click["highlightedNet"] == click["net"],
          "netlist row click locates the net without footprint locator",
          f"click={click}")
    immediate = out["immediate"]
    dwell = out["dwell"]
    check(not immediate["changed"] and immediate["calls"] == []
          and "all:highlight" in immediate["levels"]
          and dwell["calls"] == [click["net"]]
          and "all:full" in dwell["levels"]
          and dwell["changed"]
          and dwell["errFront"] is not None and dwell["errFront"] < 30,
          "netlist row hover locates only after dwell",
          f"immediate={immediate} dwell={dwell}")
    off = out["off"]
    check(off["calls"] == [] and not off["changed"]
          and off["checked"] is False
          and off["highlightedNet"] == click["net"],
          "auto locate off keeps net highlight but leaves transform unchanged",
          f"off={off}")
    pseudo = out["pseudo"]
    check(pseudo["errFront"] is not None and pseudo["errFront"] < 30
          and (pseudo["errBack"] is None or pseudo["errBack"] < 30),
          "pseudo no-net locator centers uncovered copper pads",
          f"pseudo={pseudo}")


def context_menu_copy_full_refs(page):
    # 合并态位号行显示只列前 5 个；复制必须给全量（行复制与标题复制均如此）。
    out = page.evaluate("""() => {
      const origMode = IBOM.state.settings.bommode;
      IBOM.bom.changeBomMode('grouped');
      let idx = -1, labels = [];
      for (let i = 0; i < pcbdata.footprints.length; i++) {
        const refs = IBOM.bom.refsForFootprintIndex(i);
        if (refs.length > 5) { idx = i; labels = refs.map(r => r[0]); break; }
      }
      const copied = [];
      Object.defineProperty(navigator, 'clipboard', {
        configurable: true,
        value: { writeText: t => { copied.push(t); return Promise.resolve(); } }
      });
      IBOM.render.showContextMenu({ kind: 'footprints', indexes: [idx] }, 200, 200, null);
      const menu = document.getElementById('canvas-context-menu');
      const refRow = menu.querySelector('.ctx-header-line');
      const display = refRow.textContent;
      refRow.click();
      const rowCopy = copied.pop();
      menu.querySelector('.ctx-header-title').click();
      const allCopy = copied.pop();
      IBOM.render.hideContextMenu();
      delete navigator.clipboard;
      IBOM.bom.changeBomMode(origMode);
      return { count: labels.length, labels, display, rowCopy, allCopy,
               modeRestored: IBOM.state.settings.bommode === origMode };
    }""")
    ok = (out["count"] > 5 and "…" in out["display"]
          and all(ref in out["rowCopy"] for ref in out["labels"])
          and "…" not in out["rowCopy"]
          and all(ref in out["allCopy"] for ref in out["labels"])
          and "…" not in out["allCopy"] and out["modeRestored"])
    check(ok, "context menu copies full refs despite truncated display",
          f"count={out['count']} display={out['display'][:60]} copy={out['rowCopy'][:60] if out['rowCopy'] else None}")


def checkbox_columns_editor(page):
    # 干净基线：两列，标记列=第一列，第一列有勾选数据。
    page.evaluate("""() => {
      IBOM.bom.setBomCheckboxes('已焊接,空贴');
      IBOM.bom.setMarkWhenChecked('已焊接');
      IBOM.storage.write('checkbox_已焊接', '1,2');
      IBOM.state.settings.checkboxStoredRefs['已焊接'] = '1,2';
    }""")
    base = page.evaluate("""() => ({
      summary: document.getElementById('checkboxColumnsSummary').textContent,
      editBtn: !!document.getElementById('editCheckboxColumnsBtn'),
      sideSeg: !!document.querySelector('#markWhenCheckedContainer .mark-when-segmented')
    })""")
    check(base["editBtn"] and not base["sideSeg"] and "已焊接" in base["summary"]
          and "空贴" in base["summary"] and "标记" in base["summary"],
          "checkbox columns show read-only summary + edit button, no side segmented",
          f"base={base}")

    # 打开弹窗：draft 与持久化状态一致，标记单圆点。
    page.evaluate("IBOM.bom.openCheckboxColumnsEditor()")
    opened = page.evaluate("""() => {
      const p = document.querySelector('#cb-editor-popup');
      const preview = p.querySelector('.cb-editor-preview');
      const cs = getComputedStyle(preview);
      return {visible: !!p, dialog: !!(p && p.querySelector('[role=dialog]')),
        rows: document.querySelectorAll('#cb-editor-popup .cb-editor-item').length,
        marks: document.querySelectorAll('#cb-editor-popup .cb-editor-mark-on').length,
        radioInputs: document.querySelectorAll('#cb-editor-popup .cb-editor-mark input[type=radio]').length,
        radioChecked: document.querySelectorAll('#cb-editor-popup .cb-editor-mark input:checked').length,
        values: [...document.querySelectorAll('#cb-editor-popup .cb-editor-name')].map(i => i.value),
        preview: preview.textContent, previewTip: preview.getAttribute('data-ant-tip'),
        ellipsis: [cs.overflow, cs.textOverflow, cs.whiteSpace]};
    }""")
    check(opened["visible"] and opened["dialog"] and opened["rows"] == 2
          and opened["marks"] == 1 and opened["values"] == ["已焊接", "空贴"],
          "editor opens with draft rows and a single mark radio", f"opened={opened}")
    check(opened["radioInputs"] == 2 and opened["radioChecked"] == 1,
          "mark column uses real radio inputs (single choice, not switch/checkbox)",
          f"radios={opened['radioInputs']} checked={opened['radioChecked']}")
    check(opened["preview"].startswith("列串预览: 标记·已焊接, 空贴")
          and opened["previewTip"] == opened["preview"]
          and opened["ellipsis"] == ["hidden", "ellipsis", "nowrap"],
          "column preview puts mark first and ellipsizes long lists with full title",
          f"preview={opened['preview']} ellipsis={opened['ellipsis']}")

    # 取消回滚：改 draft 后取消，持久化状态不变。
    cancelled = page.evaluate("""() => {
      const i = document.querySelector('#cb-editor-popup .cb-editor-name');
      i.value = '临时改动'; i.dispatchEvent(new Event('input', {bubbles: true}));
      document.querySelector('#cb-editor-popup .cb-editor-footer .ant-btn').click();
      return {popup: !!document.querySelector('#cb-editor-popup'),
              cols: IBOM.state.settings.checkboxes.slice()};
    }""")
    check(not cancelled["popup"] and cancelled["cols"] == ["已焊接", "空贴"],
          "cancel discards draft without touching persisted columns", f"cancelled={cancelled}")

    # 改名 + 标记列联动 + 数据迁移：改第一列名字、把标记切到第二列、确定。
    moved = page.evaluate("""() => {
      IBOM.bom.openCheckboxColumnsEditor();
      const i = document.querySelector('#cb-editor-popup .cb-editor-name');
      i.value = '已焊接2'; i.dispatchEvent(new Event('input', {bubbles: true}));
      document.querySelectorAll('#cb-editor-popup .cb-editor-mark')[1].click();
      document.querySelector('#cb-editor-popup .cb-editor-footer .ant-btn-primary').click();
      return {
        cols: IBOM.state.settings.checkboxes.slice(),
        stored: IBOM.storage.read('bomCheckboxes'),
        mark: IBOM.state.settings.markWhenChecked,
        markStored: IBOM.storage.read('markWhenChecked'),
        newRefs: IBOM.storage.read('checkbox_已焊接2'),
        oldRefs: IBOM.storage.read('checkbox_已焊接'),
        cacheNew: IBOM.state.settings.checkboxStoredRefs['已焊接2'],
        cacheOld: '已焊接' in IBOM.state.settings.checkboxStoredRefs,
        popup: !!document.querySelector('#cb-editor-popup')
      };
    }""")
    check(moved["cols"] == ["已焊接2", "空贴"] and moved["stored"] == "已焊接2,空贴"
          and moved["mark"] == "空贴" and moved["markStored"] == "空贴"
          and moved["newRefs"] == "1,2" and moved["oldRefs"] == ""
          and moved["cacheNew"] == "1,2" and not moved["cacheOld"]
          and not moved["popup"],
          "rename migrates checkbox data and mark column follows the draft", f"moved={moved}")

    # 排序 + 新增 + 删除：下移首列、新增一列、删掉改名列、确定。
    shaped = page.evaluate("""() => {
      IBOM.bom.openCheckboxColumnsEditor();
      document.querySelector('#cb-editor-popup .cb-editor-item .cb-editor-move').click();
      document.querySelector('#cb-editor-popup .cb-editor-add .cb-editor-link').click();
      const inputs = document.querySelectorAll('#cb-editor-popup .cb-editor-name');
      const last = inputs[inputs.length - 1];
      last.value = '待检'; last.dispatchEvent(new Event('input', {bubbles: true}));
      const items = [...document.querySelectorAll('#cb-editor-popup .cb-editor-item')];
      const doomed = items.find(it => it.querySelector('.cb-editor-name').value === '已焊接2');
      doomed.querySelector('.cb-editor-delete').click();
      document.querySelector('#cb-editor-popup .cb-editor-footer .ant-btn-primary').click();
      return {cols: IBOM.state.settings.checkboxes.slice(),
              cleared: IBOM.storage.read('checkbox_已焊接2'),
              newCol: IBOM.storage.read('checkbox_待检')};
    }""")
    check(shaped["cols"] == ["空贴", "待检"] and shaped["cleared"] == ""
          and shaped["newCol"] == "",
          "reorder/add/delete commit shapes columns and clears deleted data",
          f"shaped={shaped}")

    # 校验：逗号/空名/重名拒绝提交并给出可见错误，Esc 关闭。
    invalid = page.evaluate("""() => {
      const out = {};
      IBOM.bom.openCheckboxColumnsEditor();
      let i = document.querySelector('#cb-editor-popup .cb-editor-name');
      i.value = '含,逗号'; i.dispatchEvent(new Event('input', {bubbles: true}));
      document.querySelector('#cb-editor-popup .cb-editor-footer .ant-btn-primary').click();
      out.comma = document.querySelector('#cb-editor-popup .cb-editor-error').textContent;
      i.value = ''; i.dispatchEvent(new Event('input', {bubbles: true}));
      document.querySelector('#cb-editor-popup .cb-editor-footer .ant-btn-primary').click();
      out.empty = document.querySelector('#cb-editor-popup .cb-editor-error').textContent;
      i.value = '待检'; i.dispatchEvent(new Event('input', {bubbles: true}));
      document.querySelector('#cb-editor-popup .cb-editor-footer .ant-btn-primary').click();
      out.dup = document.querySelector('#cb-editor-popup .cb-editor-error').textContent;
      const before = IBOM.state.settings.checkboxes.slice();
      window.dispatchEvent(new KeyboardEvent('keydown', {key: 'Escape', bubbles: true}));
      out.popup = !!document.querySelector('#cb-editor-popup');
      out.cols = before;
      return out;
    }""")
    check("逗号" in invalid["comma"] and "空" in invalid["empty"]
          and "重复" in invalid["dup"] and not invalid["popup"]
          and invalid["cols"] == ["空贴", "待检"],
          "validation blocks bad names, Esc rolls back draft", f"invalid={invalid}")


def hit_scan_grid_equivalence(page):
    """网格命中索引与原始全量扫描必须给出完全相同的 net/hole/bbox 结果。"""
    out = page.evaluate("""() => {
      const bb = IBOM.data.edgesBbox();
      if (!bb) return {ok: false, reason: 'no board bbox'};
      const pts = [];
      for (let i = 1; i <= 7; i++) {
        for (let j = 1; j <= 7; j++) {
          pts.push([bb.minx + (bb.maxx - bb.minx) * i / 8,
                    bb.miny + (bb.maxy - bb.miny) * j / 8]);
        }
      }
      const scan = () => ({
        net: IBOM.render.netHitScan(layer, x, y),
        hole: IBOM.render.holeHitScan(layer, x, y),
        bbox: IBOM.render.bboxHitScan(layer, x, y)
      });
      let mismatch = 0;
      const samples = [];
      let layer, x, y;
      for (const l of ['F', 'B']) {
        layer = l;
        for (const p of pts) {
          x = p[0]; y = p[1];
          IBOM.render.setHitScanMode(true);
          const grid = scan();
          IBOM.render.setHitScanMode(false);
          const brute = scan();
          IBOM.render.setHitScanMode(true);
          if (JSON.stringify(grid) !== JSON.stringify(brute)) {
            mismatch++;
            if (samples.length < 3) samples.push({layer, x, y, grid, brute});
          }
        }
      }
      return {ok: true, points: pts.length * 2, mismatch, samples};
    }""")
    check(out.get("ok") and out.get("mismatch") == 0,
          "hit scan grid matches brute-force net/hole/bbox results",
          f"scan={out}")


def preview_chain(page, errors):
    load(page, PREVIEW)
    pad_three_way_regression(page, "BRD preview")
    out = page.evaluate("""() => ({pad: !!padnumbers, rows: document.querySelectorAll('#bombody tr').length,
                                   ref: document.querySelector('#bombody tr td.references')?.textContent.trim() || ''})""")
    check(out["pad"] and out["rows"] > 0 and out["ref"] != "",
          "BRD preview carries pad-number side channel and BOM rows", f"preview={out}")
    # 通用契约（与板号/位号无关）：padmounts 是权威贴装分类；每个引脚编号在
    # 所画的那层必须真有同坐标焊盘，防止背面出现无对应焊盘的幽灵编号。
    pad_audit = page.evaluate("""() => {
      if (typeof padmounts === 'undefined' || !padmounts) return {mounts: false};
      if (typeof IBOM.render.padNumberLayout !== 'function') return {mounts: false, reason: 'no layout API'};
      const key = (x, y) => x.toFixed(4) + ',' + y.toFixed(4);
      let footprints = 0, numbered = 0, ghost = 0;
      const samples = [];
      for (const fp of pcbdata.footprints) {
        for (const layer of ['F', 'B']) {
          const pads = new Set((fp.pads || [])
            .filter(p => !p.layers || p.layers.indexOf(layer) !== -1)
            .map(p => key(p.pos[0], p.pos[1])));
          const layout = IBOM.render.padNumberLayout(fp, layer);
          if (!layout) continue;
          footprints++;
          for (const item of layout) {
            numbered++;
            if (!pads.has(key(item.pos[0], item.pos[1]))) {
              ghost++;
              if (samples.length < 5) samples.push({layer, ref: fp.ref, pos: item.pos});
            }
          }
        }
      }
      return {mounts: true, footprints, numbered, ghost, samples,
              mountEntries: Object.keys(padmounts).length};
    }""")
    check(pad_audit.get("mounts") and pad_audit.get("footprints", 0) > 0
          and pad_audit.get("ghost") == 0,
          "BRD pad numbers only on pads of the rendered layer", f"audit={pad_audit}")
    assembly = page.evaluate("""() => {
      if (typeof padmounts === 'undefined' || !padmounts) return {ok: false};
      if (typeof IBOM.bom.mountTypeOf !== 'function') return {ok: false, reason: 'no mountTypeOf API'};
      if (IBOM.state.settings.bommode !== 'ungrouped') IBOM.bom.changeBomMode('ungrouped');
      let rows = 0, mismatch = 0;
      const samples = [];
      for (const tr of document.querySelectorAll('#bombody tr')) {
        const refCell = tr.querySelector('td.references');
        const asmCell = tr.querySelector('td.assembly');
        if (!refCell || !asmCell) continue;
        const ref = refCell.textContent.trim();
        if (!Object.prototype.hasOwnProperty.call(padmounts, ref)) continue;
        rows++;
        const shown = (asmCell.querySelector('.ant-tag') || asmCell).textContent.trim();
        if (shown !== padmounts[ref]) {
          mismatch++;
          if (samples.length < 5) samples.push({ref, shown, expected: padmounts[ref]});
        }
      }
      return {ok: true, rows, mismatch, samples};
    }""")
    check(assembly.get("ok") and assembly.get("rows", 0) > 0
          and assembly.get("mismatch") == 0,
          "BOM Assembly matches authoritative padmounts", f"assembly={assembly}")
    check(not errors, "no page errors on BRD preview", f"errors={errors}")


def default_language_tristate(browser):
    ctx = browser.new_context(viewport={"width": 1200, "height": 800})
    ctx.add_init_script(f"localStorage.removeItem('{LANG_KEY}')")
    page = ctx.new_page()
    load(page, NEW)
    out = page.evaluate("""() => ({lang: IBOM.state.settings.language,
      sys: IBOM.i18n.systemLanguage(), htmlLang: document.documentElement.lang,
      stored: IBOM.storage.read('language'),
      fabRender: IBOM.state.settings.renderFabricationText,
      fabChecked: document.getElementById('fabricationTextCheckbox').checked,
      fabStored: IBOM.storage.read('fabricationTextVisible')})""")
    check(out["lang"] == "system" and out["htmlLang"] == out["sys"]
          and out["stored"] == "system",
          "language defaults to system and follows system for fresh users", f"fresh={out}")
    # initBooleanSetting 会把默认值经 makeVisibilitySetter 持久化，故首次打开即写入 "false"；
    # 状态侧只有 renderFabricationText，不存在 fabricationTextVisible 字段。
    check(out["fabRender"] is False and out["fabChecked"] is False
          and out["fabStored"] == "false",
          "fabrication references default off for fresh users", f"fresh={out}")
    # 三态 Segmented：点击 system/en/zh-CN 均写 language 键并同步 document.lang。
    seg = """v => {
      document.querySelector(`#languageSeg .seg-btn[data-value="${v}"]`).click();
      return {lang: IBOM.state.settings.language,
              sys: IBOM.i18n.systemLanguage(), htmlLang: document.documentElement.lang,
              stored: IBOM.storage.read('language')};
    }"""
    en = page.evaluate(seg, "en")
    check(en["lang"] == "en" and en["htmlLang"] == "en" and en["stored"] == "en",
          "languageSeg en selection persists", f"en={en}")
    zh = page.evaluate(seg, "zh-CN")
    check(zh["lang"] == "zh-CN" and zh["htmlLang"] == "zh-CN"
          and zh["stored"] == "zh-CN",
          "languageSeg zh-CN selection persists", f"zh={zh}")
    system_mode = page.evaluate(seg, "system")
    check(system_mode["lang"] == "system" and system_mode["htmlLang"] == system_mode["sys"]
          and system_mode["stored"] == "system",
          "languageSeg system selection persists", f"system={system_mode}")
    # 正常加载路径必须生成主题/语言两组三态 Segmented，不只是空容器。
    tri = page.evaluate("""() => {
      const values = id => [...document.querySelectorAll(`#${id} .seg-btn`)]
        .map(btn => btn.dataset.value);
      return {theme: values('themeSeg'), language: values('languageSeg')};
    }""")
    check(tri["theme"] == ["system", "light", "dark"]
          and tri["language"] == ["system", "zh-CN", "en"],
          "theme and language segmented controls expose three states",
          f"tri={tri}")
    # 与顶栏统一：容器一层 1px 边框 + thumb 阴影，按钮自身无边框；
    # 挂载点不再复用 .mark-when-segmented，避免内外两层同款边框。
    outlines = page.evaluate("""() => ['themeSeg', 'languageSeg'].map(id => {
      const mount = document.getElementById(id);
      const group = mount && mount.querySelector(':scope > .mark-when-segmented');
      const thumb = group && group.querySelector(':scope > .seg-thumb');
      const btn = group && group.querySelector('.seg-btn');
      return {id, mountStyled: mount && mount.classList.contains('mark-when-segmented'),
              nested: mount ? mount.querySelectorAll('.mark-when-segmented').length : 0,
              border: group ? getComputedStyle(group).borderTopWidth : 'missing',
              shadow: thumb ? getComputedStyle(thumb).boxShadow : 'missing',
              btnBorder: btn ? getComputedStyle(btn).borderTopWidth : 'missing'};
    })""")
    check(all(not o["mountStyled"] and o["nested"] == 1
              and o["border"] == "1px" and o["shadow"] != "none"
              and o["btnBorder"] == "0px" for o in outlines),
          "theme and language segmented controls have exactly one top-bar border",
          f"outlines={outlines}")
    # system 态点击顶栏语言快捷按钮：落到明确语言而不是停在 system。
    quick = page.evaluate("""() => {
      IBOM.i18n.toggleLanguage();
      return {lang: IBOM.state.settings.language,
              resolved: IBOM.state.settings.resolvedLanguage,
              stored: IBOM.storage.read('language')};
    }""")
    check(quick["lang"] == quick["resolved"] and quick["stored"] == quick["lang"],
          "quick language toggle leaves system for an explicit language", f"quick={quick}")
    # official silkbom 无 padmounts：用合成 footprint 验证几何 fallback。
    # 全部位号均为测试内构造，push 后 pop，不绑定真实板号/位号。
    fallback = page.evaluate("""() => {
      if (typeof padmounts !== 'undefined' && padmounts) return {ok: false, reason: 'official path has padmounts'};
      if (typeof IBOM.bom.mountTypeOf !== 'function') return {ok: false, reason: 'no mountTypeOf API'};
      const start = pcbdata.footprints.length;
      const base = {layer: 'F', bbox: [0, 0, 0, 0], center: [0, 0], drawings: []};
      const pad = (type, size, drillsize, layers) => ({type, size, drillsize, pos: [0, 0], layers});
      const synth = [
        {ref: '__SYNTH_TH__', pads: [pad('th', [10, 10], [6, 0], ['F'])], ...base},
        {ref: '__SYNTH_NPTH__', pads: [pad('th', [6, 6], [6, 0], ['F']),
                                     pad('smd', [4, 4], null, ['B'])], ...base},
        {ref: '__SYNTH_SLOT__', pads: [pad('th', [10, 5], [8, 3], ['F'])], ...base},
        {ref: '__SYNTH_EMPTY__', pads: [], ...base},
      ];
      for (const fp of synth) pcbdata.footprints.push(fp);
      try {
        const call = i => [['__SYNTH__' + i, start + i]];
        return {
          ok: true,
          plated: IBOM.bom.mountTypeOf(call(0)),
          npthWithBackSmd: IBOM.bom.mountTypeOf(call(1)),
          slot: IBOM.bom.mountTypeOf(call(2)),
          noPads: IBOM.bom.mountTypeOf(call(3)),
        };
      } finally {
        for (let i = 0; i < synth.length; i++) pcbdata.footprints.pop();
      }
    }""")
    check(fallback.get("ok") and fallback.get("plated") == "DIP"
          and fallback.get("npthWithBackSmd") == "SMT"
          and fallback.get("slot") == "DIP" and fallback.get("noPads") == "",
          "official fallback counts only plated TH pads as DIP", f"fallback={fallback}")
    legacy = page.evaluate("""() => {
      localStorage.setItem(IBOM.storage.prefixFor('darkmode'), 'true');
      localStorage.removeItem(IBOM.storage.prefixFor('theme'));
      IBOM.util.initDefaults();
      return {mode: IBOM.state.settings.themeMode, dark: IBOM.state.settings.darkMode,
              sysDark: window.matchMedia('(prefers-color-scheme: dark)').matches,
              legacy: IBOM.storage.read('darkmode')};
    }""")
    check(legacy["mode"] == "system" and legacy["dark"] == legacy["sysDark"]
          and legacy["legacy"] == "true",
          "legacy darkmode storage key is ignored", f"legacy={legacy}")
    ctx.close()


def main():
    for p in (NEW, PREVIEW):
        if not p.exists():
            print(f"MISSING {p}")
            return 1
    with sync_playwright() as p:
        try:
            browser = p.chromium.launch(channel="msedge", headless=True)
        except Exception:
            browser = p.chromium.launch(headless=True)
        ctx = browser.new_context(viewport={"width": 1600, "height": 1000})
        # 主流程固定中文 + 每次加载清掉上一轮残留偏好，避免测试机语言与历史存储污染断言。
        ctx.add_init_script(
            "Object.keys(localStorage).filter(k => k.startsWith('silkbom:')).forEach(k => localStorage.removeItem(k));"
            f"localStorage.setItem('{LANG_KEY}','zh-CN')")
        page = ctx.new_page()
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        try:
            silkbom_basics(page, errors)
            no_native_title(page)
            bom_virtual_window(page, errors)
            exact_ref_mode(page, errors)
            filter_switch_empty_and_reveal(page)
            copy_feedback(page)
            toolbar_responsive_widths(page)
            search_highlight_all_columns(page)
            netlist_search_highlight(page)
            toolbar_order(page)
            segmented_theme_contrast(page)
            canvas_layer_order(page)
            language(page)
            settings_ui(page)
            settings_drawer_close(page)
            row_cursor_follows_highlight_mode(page)
            slider_wheel(page)
            layer_visibility(page)
            colors_and_storage(page)
            bom_checkbox(page)
            bom_rebuild_scope(page)
            bom_rebuild_idempotence(page)
            highlight_row_mode_switches_event(page)
            render_dispatch_no_duplicate_paint(page)
            render_request_unified_priority(page)
            row_locate_behavior(page)
            row_highlight_mode_button(page)
            row_locate_long_axis_fit(page)
            netlist_row_locate_behavior(page)
            checkbox_reducer_shared_by_all_paths(page)
            context_menu_copy_full_refs(page)
            checkbox_columns_editor(page)
            hit_scan_grid_equivalence(page)
            preview_chain(page, errors)
        finally:
            ctx.close()
        default_language_tristate(browser)
        browser.close()

    print("HTML frontend behaviour regression (silkbom templates, serial, 3 loads)")
    print("=" * 72)
    for ok, name, detail in _results:
        print(f"[{'PASS' if ok else 'FAIL'}] {name}: {detail}")
    npass = sum(1 for ok, _, _ in _results if ok)
    nfail = len(_results) - npass
    print("-" * 72)
    print(f"TOTAL: {npass} PASS, {nfail} FAIL")
    return 1 if nfail else 0


if __name__ == "__main__":
    sys.exit(main())
