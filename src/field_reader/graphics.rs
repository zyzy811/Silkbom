//! Split-out field accessors: silk_chain_items, build_graphics, build_outline, layer_stack.
//! Methods are `pub(super)` only within `field_reader`; public API is unchanged.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::{nm, nm2, FieldReader, MAX_GEOM_SEGMENTS, MAX_TRACK_SEGMENTS};
use crate::byte_reader::u8_at;
use crate::geometry::fmt_nm_into;
use crate::ir::{GraphicItem, GraphicText, Graphics, Track, Via, Zone};
use crate::model::optional_net;

#[derive(Debug, Default)]
struct GraphicKeys {
    track: Vec<u32>,
    via: Vec<u32>,
    zone: Vec<u32>,
    x14: Vec<u32>,
}

#[derive(Debug, PartialEq, Eq)]
enum GraphicKeyKind {
    Track,
    Via,
    Zone,
    SilkLine,
}

fn graphic_key_kind(t: u8) -> Option<GraphicKeyKind> {
    match t {
        0x05 => Some(GraphicKeyKind::Track),
        0x33 => Some(GraphicKeyKind::Via),
        0x28 => Some(GraphicKeyKind::Zone),
        0x14 => Some(GraphicKeyKind::SilkLine),
        _ => None,
    }
}

#[derive(Debug, Default)]
struct OutlineCandidates {
    /// x28 BOARD_GEOMETRY outline / cutout shapes.
    shape: Vec<(u32, usize)>,
    /// x24 BOARD_GEOMETRY rectangles.
    rect: Vec<(u32, usize)>,
    /// x14 BOARD_GEOMETRY paths (fallback when no x28/x24 edges exist).
    path: Vec<(u32, usize)>,
}

#[derive(Debug, PartialEq, Eq)]
enum OutlineCandidateKind {
    Shape,
    Rect,
    Path,
}

fn outline_candidate_kind(t: u8, class: u8, sub: u8) -> Option<OutlineCandidateKind> {
    match t {
        0x28 if class == 0x01 && matches!(sub, 0xEA | 0xFD | 0xE9) => {
            Some(OutlineCandidateKind::Shape)
        }
        0x24 if class == 0x01 && matches!(sub, 0xEA | 0xFD) => Some(OutlineCandidateKind::Rect),
        0x14 if class == 0x01 && matches!(sub, 0xEA | 0xFD) => Some(OutlineCandidateKind::Path),
        _ => None,
    }
}

/// Merge one axis-aligned rectangle into the running outline bounds using the
/// x28 corner-order convention (Y-up: first corner is the upper one).
fn union_outline_rect(
    bounds: &mut Option<(f64, f64, f64, f64)>,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
) {
    let (x0, x1) = if ax <= bx { (ax, bx) } else { (bx, ax) };
    let (y0, y1) = if ay >= by { (ay, by) } else { (by, ay) };
    *bounds = Some(match *bounds {
        None => (x0, y0, x1, y1),
        Some((mx0, my0, mx1, my1)) => (mx0.min(x0), my0.max(y0), mx1.max(x1), my1.min(y1)),
    });
}

fn bbox_from_outline_bounds(bounds: Option<(f64, f64, f64, f64)>) -> crate::ir::BboxValue {
    match bounds {
        Some((x0, y0, x1, y1)) => crate::ir::BboxValue {
            min: nm2([x0, y0]),
            max: nm2([x1, y1]),
        },
        None => crate::ir::BboxValue {
            min: [nm(0.0), nm(0.0)],
            max: [nm(0.0), nm(0.0)],
        },
    }
}

/// Convert one decoded track segment into an outline segment. The caller
/// decides whether an arc carries a prebuilt svgpath (x14 fallback) or leaves
/// it structural (x28 chain), so this conversion stays pure.
fn track_to_outline_segment(seg: Track, svgpath: Option<String>) -> crate::ir::OutlineSegment {
    match seg {
        Track::Segment {
            start, end, width, ..
        } => crate::ir::OutlineSegment::Segment { start, end, width },
        Track::Arc {
            start,
            end,
            center,
            radius,
            width,
            ..
        } => crate::ir::OutlineSegment::Arc {
            svgpath,
            start: Some(start),
            end: Some(end),
            center: Some(center),
            radius: Some(radius),
            width,
        },
    }
}

/// Counters accumulated while sweeping x30 text and x01 arc geometry. Keeping
/// them in one value lets `build_graphics` collect facts and format messages in
/// separate, independently testable steps.
#[derive(Debug, Default)]
struct GraphicsCounters {
    attr_x30: BTreeMap<(u8, u8), usize>,
    nonproj_refdes_x30: BTreeMap<(u8, u8), usize>,
    unmapped_x30: BTreeMap<(u8, u8), usize>,
    missing_font: usize,
    /// (bbox-tie, bbox-mismatch) arc counts.
    arc_bbox: (usize, usize),
}

/// Why an x30 design text has no projection group. Class 16/17 are component
/// metadata, class 13 on DISPLAY/HIDDEN_SILK is an intentionally hidden
/// designator copy, and a genuinely unmapped REF DES / unknown class is a
/// real loss. Other known-but-unprojected classes are silently dropped, as
/// before, and therefore do not produce a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum X30DropBucket {
    ComponentAttr,
    NonProjectedRefdes,
    Unmapped,
}

/// Pure EDA layer-semantics classification for x30 text. The caller has
/// already established that `projection_group(class_code, layer)` is `None`,
/// so this only decides which diagnostic bucket (if any) records the drop.
fn x30_drop_bucket(class_code: u8, layer: u8) -> Option<X30DropBucket> {
    if class_code == 16 || class_code == 17 {
        return Some(X30DropBucket::ComponentAttr);
    }
    if class_code == 13 && crate::layer_semantics::refdes_nonprojected_subclass(layer).is_some() {
        return Some(X30DropBucket::NonProjectedRefdes);
    }
    if class_code == 13 || crate::layer_semantics::class_name(class_code) == "UNKNOWN" {
        return Some(X30DropBucket::Unmapped);
    }
    None
}

fn class_subclass_pairs(counts: &BTreeMap<(u8, u8), usize>) -> Vec<String> {
    counts
        .iter()
        .map(|((c, s), n)| format!("class=0x{c:02X} subclass=0x{s:02X}:{n}"))
        .collect()
}

fn nonprojected_refdes_pairs(counts: &BTreeMap<(u8, u8), usize>) -> Vec<String> {
    counts
        .iter()
        .map(|((c, s), n)| {
            let name =
                crate::layer_semantics::refdes_nonprojected_subclass(*s).unwrap_or("UNKNOWN");
            format!("class=0x{c:02X} subclass=0x{s:02X}({name}):{n}")
        })
        .collect()
}

/// Render diagnostics in the historical order. Pure over counters so message
/// text, severity and ordering can be tested without a BRD fixture.
fn graphics_diagnostics(counters: &GraphicsCounters) -> Vec<crate::ir::Diagnostic> {
    let mut diagnostics = Vec::new();
    if !counters.attr_x30.is_empty() {
        diagnostics.push(crate::ir::Diagnostic {
            severity: "info".to_owned(),
            code: "I-X30-COMPONENT-ATTR-UNPROJECTED".to_owned(),
            message: format!(
                "{} TOLERANCE / USER PART NUMBER x30 texts are footprint metadata on assembly layers, intentionally not projected (not REF DES, not design labels): {}",
                counters.attr_x30.values().sum::<usize>(),
                class_subclass_pairs(&counters.attr_x30).join(", ")
            ),
        });
    }
    if !counters.nonproj_refdes_x30.is_empty() {
        diagnostics.push(crate::ir::Diagnostic {
            severity: "info".to_owned(),
            code: "I-X30-REFDES-NONPROJECTED".to_owned(),
            message: format!(
                "{} REF DES texts on DISPLAY / HIDDEN_SILK subclasses are intentionally not projected (not lost): {}",
                counters.nonproj_refdes_x30.values().sum::<usize>(),
                nonprojected_refdes_pairs(&counters.nonproj_refdes_x30).join(", ")
            ),
        });
    }
    if !counters.unmapped_x30.is_empty() {
        diagnostics.push(crate::ir::Diagnostic {
            severity: "warning".to_owned(),
            code: "W-X30-REFDES-UNMAPPED".to_owned(),
            message: format!(
                "{} REF DES / genuinely unknown-class x30 texts have no projection group: {}",
                counters.unmapped_x30.values().sum::<usize>(),
                class_subclass_pairs(&counters.unmapped_x30).join(", ")
            ),
        });
    }
    if counters.missing_font > 0 {
        diagnostics.push(crate::ir::Diagnostic {
            severity: "warning".to_owned(),
            code: "W-X30-FONT-MISSING".to_owned(),
            message: format!(
                "{} x30 texts reference a font key absent from the x36/font table",
                counters.missing_font
            ),
        });
    }
    if counters.arc_bbox.0 > 0 {
        // A tie is no longer a loss: the BRD's own x01+3 direction bit
        // decides sweep, and the bbox is only a cross-check.
        diagnostics.push(crate::ir::Diagnostic {
            severity: "info".to_owned(),
            code: "I-X01-ARC-BBOX-TIE".to_owned(),
            message: format!(
                "{} x01 arcs have identical candidate envelopes for both sweep flags; BRD x01+3 direction bit resolves every tie",
                counters.arc_bbox.0
            ),
        });
    }
    if counters.arc_bbox.1 > 0 {
        diagnostics.push(crate::ir::Diagnostic {
            severity: "warning".to_owned(),
            code: "W-X01-ARC-BBOX-MISMATCH".to_owned(),
            message: format!(
                "{} x01 arcs have a structural bbox that matches neither sweep candidate",
                counters.arc_bbox.1
            ),
        });
    }
    diagnostics
}

impl<'a> FieldReader<'a> {
    /// Walk an x14 graphics-path segment chain (x15/x16/x17 lines + x01 arcs)
    /// into standalone stroke items: lines become [`crate::ir::GraphicItem::Segment`],
    /// arcs become [`crate::ir::GraphicItem::Svgpath`]. Each stroke is emitted
    /// independently — official exportJson stores every silk stroke separately,
    /// never as a joined polyline, so the two stay one-to-one comparable.
    pub(super) fn silk_chain_items(&self, first_seg: u32) -> Vec<crate::ir::GraphicItem> {
        use crate::ir::GraphicItem;
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        let mut sk = first_seg;
        let mut guard = 0usize;
        while sk != 0 && guard < MAX_GEOM_SEGMENTS {
            guard += 1;
            if !seen.insert(sk) {
                break;
            }
            let Some(st) = self.ty(sk) else { break };
            let Some(so) = self.off(sk) else { break };
            match st {
                0x15..=0x17 => {
                    let width = self.len(self.i32(so + self.offs.t15_width));
                    items.push(GraphicItem::Segment {
                        start: nm2([
                            self.x(self.i32(so + self.offs.t15_coords)),
                            self.y(self.i32(so + self.offs.t15_coords + 4)),
                        ]),
                        end: Some(nm2([
                            self.x(self.i32(so + self.offs.t15_coords + 8)),
                            self.y(self.i32(so + self.offs.t15_coords + 12)),
                        ])),
                        width: Some(nm(width)),
                    });
                    sk = self.u32(so + self.offs.t15_next);
                }
                0x01 => {
                    let s = (
                        self.x(self.i32(so + self.offs.t01_coords)),
                        self.y(self.i32(so + self.offs.t01_coords + 4)),
                    );
                    let e = (
                        self.x(self.i32(so + self.offs.t01_coords + 8)),
                        self.y(self.i32(so + self.offs.t01_coords + 12)),
                    );
                    let width = self.len(self.i32(so + self.offs.t01_width));
                    // A closed 360° ring is stored as an x01 arc whose start
                    // equals its end. An SVG `A` from a point back to itself
                    // would render nothing, so emit it as a full `circle`
                    // (centre + radius) instead of an arc svgpath. The centre
                    // comes from the arc's own centre field (t01_x/y), not the
                    // degenerate start point.
                    let eps = self.scale * 0.5;
                    let is_full_circle = (s.0 - e.0).abs() < eps && (s.1 - e.1).abs() < eps;
                    if is_full_circle {
                        let center = (
                            self.cd_len_exact(so + self.offs.t01_x),
                            self.cd_y_exact(so + self.offs.t01_y),
                        );
                        items.push(GraphicItem::Circle {
                            start: nm2([center.0, center.1]),
                            radius: nm(self.cd_len_exact(so + self.offs.t01_r)),
                            width: Some(nm(width)),
                        });
                    } else if let Some(path) = self.arc_svgpath(so) {
                        items.push(GraphicItem::Svgpath {
                            svgpath: path,
                            thickness: Some(nm(width)),
                        });
                    }
                    sk = self.u32(so + self.offs.t01_next);
                }
                _ => break,
            }
        }
        items
    }

    fn bucket_graphic_keys(&self) -> GraphicKeys {
        let mut keys: Vec<u32> = self.table.objects.keys().copied().collect();
        keys.sort_unstable();
        let mut out = GraphicKeys::default();
        // Single pass buckets keys by type so each stage iterates only its own
        // objects instead of re-scanning the full table and re-testing the type.
        for &k in &keys {
            match graphic_key_kind(self.table.objects[&k].0) {
                Some(GraphicKeyKind::Track) => out.track.push(k),
                Some(GraphicKeyKind::Via) => out.via.push(k),
                Some(GraphicKeyKind::Zone) => out.zone.push(k),
                Some(GraphicKeyKind::SilkLine) => out.x14.push(k),
                None => {}
            }
        }
        out
    }

    fn collect_tracks(&self, track_keys: &[u32], nlayers: u8) -> BTreeMap<String, Vec<Track>> {
        // ---- tracks: x05 lines with copper layer, walk first_segment chain ----
        let _t_tracks = t_start!();
        let mut track_by: BTreeMap<String, Vec<Track>> = BTreeMap::new();
        for &k in track_keys {
            let o = match self.off(k) {
                Some(v) => v,
                None => continue,
            };
            let lay = u8_at(&self.buf, o + self.offs.t05_layer);
            if lay >= nlayers {
                continue;
            }
            let net = self.net_via_x04(self.u32(o + self.offs.t05_ptr1));
            let lname = Self::copper_layer_name(lay, nlayers);
            let arr = track_by.entry(lname).or_default();
            let mut sk = self.u32(o + self.offs.t05_firstseg);
            let mut seen = HashSet::new();
            let mut guard = 0;
            while sk != 0 && self.off(sk).is_some() && seen.insert(sk) && guard < MAX_TRACK_SEGMENTS
            {
                guard += 1;
                let (mut seg, next) = match self.seg_to_j(sk, true) {
                    Some(v) => v,
                    None => break,
                };
                let net = optional_net(net.clone());
                match &mut seg {
                    crate::ir::Track::Segment { net: n, .. } => *n = net,
                    crate::ir::Track::Arc { net: n, .. } => *n = net,
                }
                arr.push(seg);
                sk = next;
            }
        }
        t_log!("graphics.tracks", _t_tracks);
        track_by
    }

    fn collect_vias(&self, via_keys: &[u32]) -> Vec<Via> {
        // ---- vias: x33 objects with a placed x04 net pair ----
        // Our x33 sweep uses the raw object table, not Cadence's net search
        // tree. An x33 whose ptr1 points at x2B is an unused footprint-library
        // via definition (the via analogue of a template REF text), so ptr1
        // must be x04. This yields the structural via population without
        // depending on net-name heuristics.
        let _t_vias = t_start!();
        let mut vias: Vec<Via> = Vec::new();
        for &k in via_keys {
            let o = match self.off(k) {
                Some(v) => v,
                None => continue,
            };
            let ptr1 = self.u32(o + self.offs.t33_ptr1);
            if !self.is_type(ptr1, 0x04) {
                continue;
            }
            let ptr4 = self.u32(o + self.offs.t33_ptr4);
            let (diameter, drill) = if self.is_type(ptr4, 0x1C) {
                match self.off(ptr4) {
                    Some(o1c) => (self.via_regular_width(o1c), self.via_drill_diameter(o1c)),
                    None => (0.0, None),
                }
            } else {
                (0.0, None)
            };
            let net = self.net_via_x04(ptr1);
            vias.push(Via {
                pos: nm2(self.point(o + self.offs.t33_coords)),
                diameter: nm(diameter),
                drill: drill.map(nm),
                net: optional_net(net),
                layers: vec!["F.Cu".to_owned(), "B.Cu".to_owned()],
            });
        }
        t_log!("graphics.vias", _t_vias);
        vias
    }

    /// Cache x2C/x37 member chains for every zone key. The BRD graph is
    /// static; both the cut-out filter and the owner cut-out pass read this
    /// cache instead of walking the chain twice.
    fn zone_members_cache(&self, zone_keys: &[u32]) -> HashMap<u32, Vec<u32>> {
        let mut members = HashMap::new();
        for &k in zone_keys {
            if let Some(o) = self.off(k) {
                members.insert(k, self.zone_member_keys(o));
            }
        }
        members
    }

    /// x28 keys that are members of a real ETCH pour and must be skipped as
    /// independent zones. Only class-6 owners and class-6 members count —
    /// BOUNDARY (0x15) references would otherwise swallow real pours.
    fn zone_cutout_members(
        &self,
        zone_keys: &[u32],
        members: &HashMap<u32, Vec<u32>>,
    ) -> HashSet<u32> {
        let mut cutout_members = HashSet::new();
        let no_members: &[u32] = &[];
        for &k in zone_keys {
            let Some(o) = self.off(k) else { continue };
            if u8_at(&self.buf, o + self.offs.t28_class) != 6 {
                continue;
            }
            for &mkey in members.get(&k).map(Vec::as_slice).unwrap_or(no_members) {
                if mkey == k || !self.is_type(mkey, 0x28) {
                    continue;
                }
                let Some(mo) = self.off(mkey) else { continue };
                if u8_at(&self.buf, mo + self.offs.t28_class) == 6 {
                    cutout_members.insert(mkey);
                }
            }
        }
        cutout_members
    }

    /// Pour outline SVG: real x15/x16/x17/x01 segment chain first, x28 bbox
    /// rectangle fallback only when no chain is reachable. Takes `arc_bbox`
    /// by mutable reference so its diagnostic counters advance in the same
    /// order as before.
    fn zone_outline_svg(&self, o: usize, arc_bbox: &mut (usize, usize)) -> String {
        let path_opt = self.walk_zone_segments(self.u32(o + self.offs.t28_firstseg), arc_bbox);
        if let Some(path) = path_opt {
            return path;
        }
        let x0 = self.x(self.i32(o + self.offs.t28_coords));
        let y0 = self.y(self.i32(o + self.offs.t28_coords + 4));
        let x1 = self.x(self.i32(o + self.offs.t28_coords + 8));
        let y1 = self.y(self.i32(o + self.offs.t28_coords + 12));
        let mut fb = String::with_capacity(64);
        fb.push_str("M ");
        fmt_nm_into(&mut fb, x0);
        fb.push(' ');
        fmt_nm_into(&mut fb, y0);
        fb.push_str(" H ");
        fmt_nm_into(&mut fb, x1);
        fb.push_str(" V ");
        fmt_nm_into(&mut fb, y1);
        fb.push_str(" H ");
        fmt_nm_into(&mut fb, x0);
        fb.push('Z');
        fb
    }

    /// Net of an ETCH pour: x28.ptr1 -> x04 (common) or ptr3 -> x05 -> x04
    /// (some pours) — tried in that order, empty wins over a stale value.
    fn zone_net(&self, o: usize) -> String {
        let mut net = String::new();
        let p1 = self.u32(o + self.offs.t28_ptr1);
        if self.is_type(p1, 0x04) {
            net = self.net_via_x04(p1);
        }
        if net.is_empty() {
            let p3 = self.u32(o + self.offs.t28_ptr3);
            if let Some(ol) = self.typed_off(p3, 0x05) {
                net = self.net_via_x04(self.u32(ol + self.offs.t05_ptr1));
            }
        }
        net
    }

    fn collect_zones(
        &self,
        zone_keys: &[u32],
        nlayers: u8,
        arc_bbox: &mut (usize, usize),
    ) -> BTreeMap<String, Vec<Zone>> {
        // ---- zones: copper x28 as real polygon outlines from their segment chains ----
        // Every copper x28 owns a `first_segment_ptr` chain of x15/x16/x17 lines
        // and x01 arcs that traces its exact outline (thermal-relief spokes,
        // teardrop transitions, pour islands). The old code emitted only the
        // x28 axis-aligned bbox with a 500 mm^2 cutoff, which silently dropped
        // every small pad-track junction polygon (the "water drops" IBOM paints
        // semi-transparent). Official exportJson encodes the same chain as an
        // SVG path: `M <start> A r r 0 sweep <end> L <end> ... Z`.
        let _t_zones = t_start!();
        #[cfg(feature = "timing")]
        let (mut boundary_ns, mut net_ns, mut cutouts_ns, mut keepout_ns) =
            (0u128, 0u128, 0u128, 0u128);
        let mut zone_by: BTreeMap<String, Vec<Zone>> = BTreeMap::new();
        // x2C/x37 member chains feed two decisions: which x28 are cut-out
        // children (skipped as independent zones) and each owner's cut-out
        // outlines. Walk once into a cache, then derive the skip set.
        let _t_members = t_start!();
        let zone_members = self.zone_members_cache(zone_keys);
        t_log!("zones.members_cache", _t_members);
        let no_members: &[u32] = &[];
        let _t_filter = t_start!();
        let cutout_members = self.zone_cutout_members(zone_keys, &zone_members);
        t_log!("zones.cutout_filter", _t_filter);
        for &k in zone_keys {
            if cutout_members.contains(&k) {
                continue;
            }
            let o = match self.off(k) {
                Some(v) => v,
                None => continue,
            };
            // Copper pours are ETCH shapes only. BOUNDARY/ROUTE_KEEPOUT/
            // VIA_KEEPOUT x28 share low layer bytes but are not fill regions
            // and must not be painted as zones (they have no net and would
            // otherwise appear as net-less ghost pours).
            if u8_at(&self.buf, o + self.offs.t28_class) != 6 {
                continue;
            }
            // ETCH shapes whose ptr1 -> x2B are footprint-library templates
            // (copper defined inside a footprint symbol, not placed on the
            // board). Skip them exactly like the silk stroke/polygon sweeps
            // filter their x2B templates — otherwise they show up as net-less
            // ghost pours on the copper layers.
            if self.is_type(self.u32(o + self.offs.t28_ptr1), 0x2B) {
                continue;
            }
            let lay = u8_at(&self.buf, o + self.offs.t28_layer);
            if lay >= nlayers {
                continue;
            }
            let lname = Self::copper_layer_name(lay, nlayers);

            // Walk the real outline chain via the shared segment walker (the
            // same routine drives cut-out outlines). Zones are the hot spot
            // (~80k coordinate writes per board); the walker builds one String
            // with no per-command format!/Vec<String> churn.
            let _tw = t_start!();
            let svg = self.zone_outline_svg(o, arc_bbox);
            #[cfg(feature = "timing")]
            {
                boundary_ns += _tw.elapsed().as_nanos();
            }

            // net: x28.ptr1 -> x04 -> x1B is the common case (verified on the
            // U49 droplet: ptr1=x04 net=2.5V). Some pours attach via the
            // ptr3 -> x05 -> x04 chain instead; try both.
            let _tn = t_start!();
            let net = self.zone_net(o);
            #[cfg(feature = "timing")]
            {
                net_ns += _tn.elapsed().as_nanos();
            }
            let members = zone_members
                .get(&k)
                .map(Vec::as_slice)
                .unwrap_or(no_members);
            let _tc = t_start!();
            let mut cutouts = self.zone_cutouts(members, k, arc_bbox);
            #[cfg(feature = "timing")]
            {
                cutouts_ns += _tc.elapsed().as_nanos();
            }
            let _tk = t_start!();
            cutouts.extend(self.zone_keepout_holes(o, arc_bbox));
            #[cfg(feature = "timing")]
            {
                keepout_ns += _tk.elapsed().as_nanos();
            }
            zone_by.entry(lname).or_default().push(Zone {
                svgpath: svg,
                layer: Some(Self::copper_layer_name(lay, nlayers)),
                net: optional_net(net),
                cutouts,
            });
        }
        #[cfg(feature = "timing")]
        ::log::debug!(
            stage = "zones.parts",
            boundary_ms = boundary_ns as f64 / 1e6,
            net_ms = net_ns as f64 / 1e6,
            cutouts_ms = cutouts_ns as f64 / 1e6,
            keepout_ms = keepout_ns as f64 / 1e6;
            "stage timing"
        );
        t_log!("graphics.zones", _t_zones);
        zone_by
    }

    fn collect_x30_text(
        &self,
        counters: &mut GraphicsCounters,
    ) -> (
        BTreeMap<String, Vec<GraphicItem>>,
        BTreeMap<String, Vec<GraphicItem>>,
    ) {
        // ---- silk / fab text: x30 grouped by (class, subclass, face) ----
        // A graphic's identity is the triple (x30.subtype, x30.layer, derived
        // face), NOT a single hardcoded layer byte. The old code read only
        // `layer`, so it mixed REF DES designators with DEVICE TYPE model
        // numbers and PIN_NUMBER labels into one bucket (painting part numbers
        // onto the board) and had F/B backwards. Every stored item keeps its
        // class/subclass/face as first-class fields; the projection decides
        // what reaches IBOM.
        let mut silk_by: BTreeMap<String, Vec<GraphicItem>> = BTreeMap::new();
        let mut fab_by: BTreeMap<String, Vec<GraphicItem>> = BTreeMap::new();
        // Silent-drop accounting. Three categories are known and intentionally
        // unprojected (info-level in the IR, never a delivery warning):
        //   - class 16/17 TOLERANCE / USER PART NUMBER (component metadata)
        //   - REF DES on DISPLAY / HIDDEN_SILK subclasses (on-screen copies)
        // Only a brand-new class or a REF DES on a genuinely unmapped subclass
        // is a real loss and still surfaces as W-X30-REFDES-UNMAPPED.
        // Design-scope x30 only. A plain `keys` sweep also sees footprint
        // library definition placeholders (REF/U*/C?/...) that Cadence never
        // paints; see design_x30_keys() for the BRD structural proof.
        let x30_keys = self.design_x30_keys();
        let mut x30_keys: Vec<u32> = x30_keys.into_iter().collect();
        x30_keys.sort_unstable();
        let fonts = self.font_defs();
        for &k in &x30_keys {
            if self.ty(k) != Some(0x30) {
                continue;
            }
            let o = match self.off(k) {
                Some(v) => v,
                None => continue,
            };
            let class_code = u8_at(&self.buf, o + self.offs.t30_subtype);
            let layer = u8_at(&self.buf, o + self.offs.t30_layer);
            let class = crate::layer_semantics::class_name(class_code);
            let (subclass, face) = crate::layer_semantics::subclass_info(layer);
            let Some(grp) = crate::layer_semantics::projection_group(class_code, layer) else {
                match x30_drop_bucket(class_code, layer) {
                    Some(X30DropBucket::ComponentAttr) => {
                        // Known component metadata (TOLERANCE / USER PART NUMBER):
                        // assembly-layer properties, intentionally not painted.
                        *counters.attr_x30.entry((class_code, layer)).or_default() += 1;
                    }
                    Some(X30DropBucket::NonProjectedRefdes) => {
                        // Real designators on DISPLAY / HIDDEN_SILK subclasses:
                        // known, intentionally hidden layers (extracta-verified),
                        // not a loss. Kept as info in the IR, not a delivery warning.
                        *counters
                            .nonproj_refdes_x30
                            .entry((class_code, layer))
                            .or_default() += 1;
                    }
                    Some(X30DropBucket::Unmapped) => {
                        // REF DES on a genuinely unmapped subclass, or a brand-new
                        // class code: both would silently drop design text.
                        *counters
                            .unmapped_x30
                            .entry((class_code, layer))
                            .or_default() += 1;
                    }
                    None => {}
                }
                continue;
            };
            let sg = self.u32(o + self.offs.t30_strgraphic);
            let s = self.x31_text(sg);
            if s.is_empty() {
                continue;
            }
            // Text geometry is first-class BoardIR data: raw Cadence rotation,
            // justification, mirror flag and font metrics. The IBOM projection
            // consumes these instead of guessing a single global text height.
            let font_key = u8_at(&self.buf, o + self.offs.t30_font) as usize;
            let font_idx = font_key.checked_sub(1);
            let (height, width, stroke) = font_idx
                .and_then(|i| fonts.get(i))
                .copied()
                .unwrap_or((0.0, 0.0, 0.0));
            // A 1-based font key that cannot be resolved is real data loss:
            // the text would render with zero height and disappear silently.
            if font_key > 0 && fonts.get(font_idx.unwrap_or(usize::MAX)).is_none() {
                counters.missing_font += 1;
            }
            let item = GraphicItem::Text(GraphicText {
                text: s,
                layer: grp.to_owned(),
                class: class.to_owned(),
                subclass: subclass.to_owned(),
                face: face.to_owned(),
                class_code,
                subclass_code: layer,
                start: nm2(self.point(o + self.offs.t30_coords)),
                rotation_deg: self.u32(o + self.offs.t30_rot) as f64 / 1000.0,
                align: u8_at(&self.buf, o + self.offs.t30_align),
                reversed: u8_at(&self.buf, o + self.offs.t30_reversed) != 0,
                height: nm(height),
                char_width: nm(width),
                stroke: nm(stroke),
            });
            if grp.ends_with("Fabrication") {
                fab_by.entry(grp.to_owned()).or_default().push(item);
            } else {
                silk_by.entry(grp.to_owned()).or_default().push(item);
            }
        }
        (silk_by, fab_by)
    }

    fn collect_x14_strokes(
        &self,
        x14_keys: &[u32],
        silk_by: &mut BTreeMap<String, Vec<GraphicItem>>,
        fab_by: &mut BTreeMap<String, Vec<GraphicItem>>,
    ) {
        // ---- silk / fab *lines*: x14 graphics-path strokes (silkscreen
        // outlines, polarity marks, logos). The x30 sweep above covers only
        // REF DES text; the outline strokes live in x14 segment chains that
        // field_reader never read before. Same scope filter as x30 text and
        // x33 vias: x14.ptr1 -> x2B is a footprint-library definition, not a
        // placed stroke. Strokes are already board coordinates (pre-rotated
        // and pre-translated), so they project directly. ----
        let _t_silk_lines = t_start!();
        for &k in x14_keys {
            let Some(o) = self.off(k) else { continue };
            if self.is_type(self.u32(o + self.offs.t14_ptr1), 0x2B) {
                continue;
            }
            let subtype = u8_at(&self.buf, o + self.offs.t14_subtype);
            let layer = u8_at(&self.buf, o + self.offs.t14_layer);
            let Some(grp) = crate::layer_semantics::graphic_group(subtype, layer) else {
                continue;
            };
            let items = self.silk_chain_items(self.u32(o + self.offs.t14_ptr2));
            if items.is_empty() {
                continue;
            }
            if grp.ends_with("Fabrication") {
                fab_by.entry(grp.to_owned()).or_default().extend(items);
            } else {
                silk_by.entry(grp.to_owned()).or_default().extend(items);
            }
        }
        t_log!("graphics.silk_lines", _t_silk_lines);
    }

    fn collect_silk_polygons(
        &self,
        zone_keys: &[u32],
        arc_bbox: &mut (usize, usize),
        silk_by: &mut BTreeMap<String, Vec<GraphicItem>>,
        fab_by: &mut BTreeMap<String, Vec<GraphicItem>>,
    ) {
        // ---- silk / fab *polygons*: x28 PACKAGE GEOMETRY shapes. These are
        // filled silkscreen/assembly regions (fiducials, logos, pin-1 markers),
        // the filled complement to the x14 outline strokes above. Class 9
        // (PACKAGE GEOMETRY) uses subclass 247/246 for silk and 253/252 for
        // assembly; 251/250 under class 9 are place-bound courtyards and are
        // deliberately NOT drawn. The same segment-chain walker that traces
        // copper pours produces the closed contour (arcs share its bbox
        // disambiguation). ----
        let _t_silk_poly = t_start!();
        for &k in zone_keys {
            let Some(o) = self.off(k) else { continue };
            let cls = u8_at(&self.buf, o + self.offs.t28_class);
            if cls != 9 {
                continue;
            }
            // Same scope filter as x14 strokes: ptr1 -> x2B is a footprint-
            // library template whose geometry lives in footprint-local space
            // (near the origin), not a placed board shape. Placed shapes have
            // ptr1 -> x2D or 0 (board-level silk, e.g. a fiducial).
            if self.is_type(self.u32(o + self.offs.t28_ptr1), 0x2B) {
                continue;
            }
            let layer = u8_at(&self.buf, o + self.offs.t28_layer);
            let Some(grp) = crate::layer_semantics::graphic_group(cls, layer) else {
                continue;
            };
            let Some(path) =
                self.walk_zone_segments(self.u32(o + self.offs.t28_firstseg), arc_bbox)
            else {
                continue;
            };
            let item = GraphicItem::Polygon {
                svgpath: path,
                filled: true,
                width: nm(0.0),
            };
            if grp.ends_with("Fabrication") {
                fab_by.entry(grp.to_owned()).or_default().push(item);
            } else {
                silk_by.entry(grp.to_owned()).or_default().push(item);
            }
        }
        t_log!("graphics.silk_polygons", _t_silk_poly);
    }

    /// Build tracks/zones/silkscreen/fabrication groups from raw graphics objects.
    /// Iteration is by ascending key to match C++ `fs.ptrs` (std::map) order.
    pub(super) fn build_graphics(
        &self,
        nlayers: u8,
    ) -> (crate::ir::Graphics, Vec<crate::ir::Diagnostic>) {
        let mut counters = GraphicsCounters::default();
        let keys = self.bucket_graphic_keys();

        let tracks = self.collect_tracks(&keys.track, nlayers);
        let vias = self.collect_vias(&keys.via);
        let zones = self.collect_zones(&keys.zone, nlayers, &mut counters.arc_bbox);

        let _t_silk = t_start!();
        let (mut silk_by, mut fab_by) = self.collect_x30_text(&mut counters);
        self.collect_x14_strokes(&keys.x14, &mut silk_by, &mut fab_by);
        self.collect_silk_polygons(
            &keys.zone,
            &mut counters.arc_bbox,
            &mut silk_by,
            &mut fab_by,
        );
        t_log!("graphics.silk_fab", _t_silk);

        let diagnostics = graphics_diagnostics(&counters);
        (
            Graphics {
                silkscreen: crate::ir::LayerGroups { groups: silk_by },
                fabrication: crate::ir::LayerGroups { groups: fab_by },
                tracks,
                vias,
                zones,
            },
            diagnostics,
        )
    }

    fn collect_outline_candidates(&self) -> OutlineCandidates {
        let mut out = OutlineCandidates::default();
        for (&k, &(t, o)) in &self.table.objects {
            let (class, sub) = match t {
                0x28 => (
                    u8_at(&self.buf, o + self.offs.t28_class),
                    u8_at(&self.buf, o + self.offs.t28_layer),
                ),
                0x24 => (
                    u8_at(&self.buf, o + self.offs.t24_class),
                    u8_at(&self.buf, o + self.offs.t24_layer),
                ),
                0x14 => (
                    u8_at(&self.buf, o + self.offs.t14_subtype),
                    u8_at(&self.buf, o + self.offs.t14_layer),
                ),
                _ => continue,
            };
            match outline_candidate_kind(t, class, sub) {
                Some(OutlineCandidateKind::Shape) => out.shape.push((k, o)),
                Some(OutlineCandidateKind::Rect) => out.rect.push((k, o)),
                Some(OutlineCandidateKind::Path) => out.path.push((k, o)),
                None => {}
            }
        }
        out.shape.sort_unstable_by_key(|&(k, _)| k);
        out.rect.sort_unstable_by_key(|&(k, _)| k);
        out.path.sort_unstable_by_key(|&(k, _)| k);
        out
    }

    fn collect_x28_outline_segments(
        &self,
        candidates: &[(u32, usize)],
        segs: &mut Vec<crate::ir::OutlineSegment>,
        bounds: &mut Option<(f64, f64, f64, f64)>,
    ) {
        for &(_, o28) in candidates {
            let ax = self.x(self.i32(o28 + self.offs.t28_coords));
            let ay = self.y(self.i32(o28 + self.offs.t28_coords + 4));
            let bx = self.x(self.i32(o28 + self.offs.t28_coords + 8));
            let by = self.y(self.i32(o28 + self.offs.t28_coords + 12));
            union_outline_rect(bounds, ax, ay, bx, by);

            let mut k = self.u32(o28 + self.offs.t28_firstseg);
            let mut seen = HashSet::new();
            while k != 0
                && self.off(k).is_some()
                && seen.insert(k)
                && segs.len() < MAX_GEOM_SEGMENTS
            {
                // Reuse the single segment decoder: V172 board outlines mix
                // x15/x16/x17 lines with x01 arcs. Do not duplicate the type
                // switch here or arcs will break the chain at seg[0].
                let (seg, next) = match self.seg_to_j(k, true) {
                    Some(v) => v,
                    None => break,
                };
                segs.push(track_to_outline_segment(seg, None));
                k = next;
            }
        }
    }

    fn collect_rect_outline_segments(
        &self,
        candidates: &[(u32, usize)],
        segs: &mut Vec<crate::ir::OutlineSegment>,
        bounds: &mut Option<(f64, f64, f64, f64)>,
    ) {
        for &(_, o24) in candidates {
            let ax = self.x(self.i32(o24 + self.offs.t24_coords));
            let ay = self.y(self.i32(o24 + self.offs.t24_coords + 4));
            let bx = self.x(self.i32(o24 + self.offs.t24_coords + 8));
            let by = self.y(self.i32(o24 + self.offs.t24_coords + 12));
            union_outline_rect(bounds, ax, ay, bx, by);
            if segs.len() + 4 > MAX_GEOM_SEGMENTS {
                break;
            }
            // A rectangle outline is four straight edges in the corner order
            // (x0,y0)->(x1,y0)->(x1,y1)->(x0,y1)->(x0,y0), Y-up.
            let corners = [(ax, ay), (bx, ay), (bx, by), (ax, by), (ax, ay)];
            for w in corners.windows(2) {
                segs.push(crate::ir::OutlineSegment::Segment {
                    start: nm2([w[0].0, w[0].1]),
                    end: nm2([w[1].0, w[1].1]),
                    width: None,
                });
            }
        }
    }

    fn collect_x14_fallback_segments(
        &self,
        candidates: &[(u32, usize)],
        segs: &mut Vec<crate::ir::OutlineSegment>,
        bounds: &mut Option<(f64, f64, f64, f64)>,
    ) {
        for &(_, o14) in candidates {
            let mut k = self.u32(o14 + self.offs.t14_ptr2);
            let mut seen = HashSet::new();
            while k != 0
                && self.off(k).is_some()
                && seen.insert(k)
                && segs.len() < MAX_GEOM_SEGMENTS
            {
                let Some(so) = self.off(k) else { break };
                let (seg, next) = match self.seg_to_j(k, true) {
                    Some(v) => v,
                    None => break,
                };
                let (start, end) = match &seg {
                    Track::Segment { start, end, .. } => (*start, *end),
                    Track::Arc { start, end, .. } => (*start, *end),
                };
                let (sf, ef) = (
                    start.map(crate::format::Nm::as_f64),
                    end.map(crate::format::Nm::as_f64),
                );
                union_outline_rect(bounds, sf[0], sf[1], ef[0], ef[1]);
                // x01 carries a direction bit; use the same flag decoder as
                // zones/silk instead of re-deriving sweep in the mapper.
                let svgpath = match &seg {
                    Track::Arc { .. } => self.arc_svgpath(so),
                    Track::Segment { .. } => None,
                };
                segs.push(track_to_outline_segment(seg, svgpath));
                k = next;
            }
        }
    }

    /// Build the true board outline from every x28 BOARD_GEOMETRY outline chain
    /// and every 0x24 RECT board-geometry rectangle.
    pub(super) fn build_outline(&self) -> (Vec<crate::ir::OutlineSegment>, crate::ir::BboxValue) {
        // KiCad's builder maps BOARD_GEOMETRY/BGEOM_OUTLINE (0xEA) and
        // BOARD_GEOMETRY/BGEOM_DESIGN_OUTLINE (0xFD) to Edge.Cuts; DRAWING_FORMAT
        // 0xFD is DFMT_OUTLINE (the drawing-sheet frame) and is NOT a board edge.
        // Import every structurally declared outline contour instead of picking
        // the largest bounding box: cut-outs/multiple contours are part of the
        // faithful core, and an area heuristic is explicitly forbidden here.
        let candidates = self.collect_outline_candidates();
        let mut segs = Vec::new();
        let mut bounds = None;
        self.collect_x28_outline_segments(&candidates.shape, &mut segs, &mut bounds);
        self.collect_rect_outline_segments(&candidates.rect, &mut segs, &mut bounds);
        // x14 paths are a fallback only: several validated boards store the
        // same contour in both x28 and x14, so emitting both would double edges.
        if segs.is_empty() {
            self.collect_x14_fallback_segments(&candidates.path, &mut segs, &mut bounds);
        }
        (segs, bbox_from_outline_bounds(bounds))
    }

    pub(super) fn layer_stack(&self, n: u8) -> crate::ir::Layers {
        let mut layers = Vec::new();
        for i in 0..n {
            // Single source of truth for copper layer names: the same helper
            // that names tracks/zones groups. Previously this hand-rolled the
            // F/B/In naming a second time; any drift here vs build_graphics
            // would desynchronise the projection's layer lookup.
            let name = Self::copper_layer_name(i, n);
            let side = if i == 0 {
                "Front"
            } else if i + 1 >= n {
                "Back"
            } else {
                "Inner"
            };
            layers.push(crate::ir::LayerDef {
                index: i as i64,
                name,
                kind: "signal".to_owned(),
                side: side.to_owned(),
                is_copper: true,
            });
        }
        crate::ir::Layers {
            units: self.unit,
            axis: "y-up".to_owned(),
            copper_count: n as i64,
            layers,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        bbox_from_outline_bounds, graphic_key_kind, graphics_diagnostics, outline_candidate_kind,
        track_to_outline_segment, union_outline_rect, x30_drop_bucket, GraphicKeyKind,
        GraphicsCounters, OutlineCandidateKind, X30DropBucket,
    };
    use std::collections::BTreeMap;

    use crate::format::Nm;

    #[test]
    fn graphic_key_kind_classifies_only_projected_object_types() {
        assert_eq!(graphic_key_kind(0x05), Some(GraphicKeyKind::Track));
        assert_eq!(graphic_key_kind(0x33), Some(GraphicKeyKind::Via));
        assert_eq!(graphic_key_kind(0x28), Some(GraphicKeyKind::Zone));
        assert_eq!(graphic_key_kind(0x14), Some(GraphicKeyKind::SilkLine));
        assert_eq!(graphic_key_kind(0x2D), None);
        assert_eq!(graphic_key_kind(0x00), None);
    }

    #[test]
    fn empty_counters_emit_no_diagnostics() {
        assert!(graphics_diagnostics(&GraphicsCounters::default()).is_empty());
    }

    #[test]
    fn x30_drop_bucket_matches_class_and_subclass_semantics() {
        for class_code in [16, 17] {
            assert_eq!(
                x30_drop_bucket(class_code, 0xFD),
                Some(X30DropBucket::ComponentAttr),
                "class {class_code}"
            );
        }
        for layer in [0xF8, 0xF9, 0x00, 0x01, 0x02] {
            assert_eq!(
                x30_drop_bucket(13, layer),
                Some(X30DropBucket::NonProjectedRefdes),
                "subclass {layer:#x}"
            );
        }
        // Class 13 on an unmapped subclass (234/OUTLINE here) and unknown
        // class codes are real losses. Note 249 is class-dependent: under
        // REF DES it is DISPLAY_TOP (hidden), not PIN_NUMBER.
        assert_eq!(x30_drop_bucket(13, 234), Some(X30DropBucket::Unmapped));
        assert_eq!(x30_drop_bucket(99, 0xFD), Some(X30DropBucket::Unmapped));
        for class_code in [1, 2, 3, 4, 7, 9] {
            assert_eq!(x30_drop_bucket(class_code, 249), None, "class {class_code}");
        }
    }

    #[test]
    fn graphics_diagnostics_keep_historical_order_and_counts() {
        let counters = GraphicsCounters {
            attr_x30: BTreeMap::from([((16, 1), 1)]),
            nonproj_refdes_x30: BTreeMap::from([((13, 2), 2)]),
            unmapped_x30: BTreeMap::from([((99, 3), 1)]),
            missing_font: 4,
            arc_bbox: (5, 6),
        };

        let diags = graphics_diagnostics(&counters);
        let codes: Vec<_> = diags.iter().map(|d| d.code.as_str()).collect();
        assert_eq!(
            codes,
            vec![
                "I-X30-COMPONENT-ATTR-UNPROJECTED",
                "I-X30-REFDES-NONPROJECTED",
                "W-X30-REFDES-UNMAPPED",
                "W-X30-FONT-MISSING",
                "I-X01-ARC-BBOX-TIE",
                "W-X01-ARC-BBOX-MISMATCH",
            ]
        );
        assert_eq!(diags[0].severity, "info");
        assert!(diags[0].message.contains("class=0x10 subclass=0x01:1"));
        assert!(diags[2].message.contains("class=0x63 subclass=0x03:1"));
        assert!(diags[3].message.contains("4 x30 texts"));
        assert!(diags[4].message.contains("5 x01 arcs"));
        assert!(diags[5].message.contains("6 x01 arcs"));
    }

    #[test]
    fn outline_candidate_kind_uses_class_and_subclass_not_type_alone() {
        assert_eq!(
            outline_candidate_kind(0x28, 0x01, 0xEA),
            Some(OutlineCandidateKind::Shape)
        );
        assert_eq!(
            outline_candidate_kind(0x28, 0x01, 0xE9),
            Some(OutlineCandidateKind::Shape)
        );
        assert_eq!(
            outline_candidate_kind(0x28, 0x09, 0xEA),
            None,
            "package-geometry silk is not a board outline"
        );
        assert_eq!(
            outline_candidate_kind(0x24, 0x01, 0xFD),
            Some(OutlineCandidateKind::Rect)
        );
        assert_eq!(
            outline_candidate_kind(0x14, 0x01, 0xFD),
            Some(OutlineCandidateKind::Path)
        );
        assert_eq!(outline_candidate_kind(0x14, 0x04, 0xFD), None);
    }

    #[test]
    fn outline_bounds_union_keeps_y_up_corner_order() {
        let mut bounds = None;
        union_outline_rect(&mut bounds, 10.0, -2.0, 2.0, -8.0);
        assert_eq!(bounds, Some((2.0, -2.0, 10.0, -8.0)));
        union_outline_rect(&mut bounds, 0.0, -1.0, 1.0, -12.0);
        assert_eq!(bounds, Some((0.0, -1.0, 10.0, -12.0)));
        assert_eq!(
            bbox_from_outline_bounds(bounds).min,
            [Nm::ZERO, Nm::new(-1)]
        );
        assert_eq!(
            bbox_from_outline_bounds(bounds).max,
            [Nm::new(10), Nm::new(-12)]
        );
        assert_eq!(bbox_from_outline_bounds(None).max, [Nm::ZERO, Nm::ZERO]);
    }

    #[test]
    fn track_to_outline_segment_preserves_structure_and_optional_svgpath() {
        let line = crate::ir::Track::Segment {
            net: None,
            start: [Nm::ZERO, Nm::new(1)],
            end: [Nm::new(2), Nm::new(3)],
            width: Some(Nm::ZERO),
        };
        match track_to_outline_segment(line, Some("ignored".to_owned())) {
            crate::ir::OutlineSegment::Segment { start, end, width } => {
                assert_eq!(start, [Nm::ZERO, Nm::new(1)]);
                assert_eq!(end, [Nm::new(2), Nm::new(3)]);
                assert_eq!(width, Some(Nm::ZERO));
            }
            other => panic!("unexpected segment: {other:?}"),
        }

        let arc = crate::ir::Track::Arc {
            net: None,
            start: [Nm::ZERO, Nm::ZERO],
            end: [Nm::new(1), Nm::new(1)],
            center: [Nm::new(1), Nm::new(1)],
            radius: Nm::new(1),
            startangle: None,
            endangle: None,
            width: None,
        };
        match track_to_outline_segment(arc, Some("M 0 0 A 1 1 0 0 1 1 1".to_owned())) {
            crate::ir::OutlineSegment::Arc {
                svgpath,
                start,
                end,
                center,
                radius,
                width,
            } => {
                assert_eq!(svgpath.as_deref(), Some("M 0 0 A 1 1 0 0 1 1 1"));
                assert_eq!(start, Some([Nm::ZERO, Nm::ZERO]));
                assert_eq!(end, Some([Nm::new(1), Nm::new(1)]));
                assert_eq!(center, Some([Nm::new(1), Nm::new(1)]));
                assert_eq!(radius, Some(Nm::new(1)));
                assert_eq!(width, None);
            }
            other => panic!("unexpected arc: {other:?}"),
        }
    }
}
