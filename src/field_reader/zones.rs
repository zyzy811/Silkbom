//! Split-out field accessors: walk_zone_segments, arc_svgpath, zone_member_keys, zone_cutouts, zone_keepout_holes.
//! Methods are `pub(super)` only within `field_reader`; public API is unchanged.

use ahash::AHashSet;
use std::fmt::Write as _;

use super::{FieldReader, MAX_GEOM_SEGMENTS};
use crate::byte_reader::u8_at;
use crate::geometry::{fmt_nm, fmt_nm_into, ArcEnvelope};

#[derive(Debug, PartialEq, Eq)]
struct ZoneArcFlags {
    large: u8,
    sweep: u8,
    tie: bool,
    mismatch: bool,
}

/// Decode one x01 arc's SVG flags plus its bbox cross-check result. Pure so
/// direction-bit behaviour and envelope tolerance can be tested without BRD
/// bytes; callers decide whether the cross-check becomes a diagnostic.
fn decode_zone_arc_flags(
    s: (f64, f64),
    e: (f64, f64),
    center: (f64, f64),
    r_exact: f64,
    target: [f64; 4],
    dir: u8,
    tol: f64,
) -> ZoneArcFlags {
    let arc = ArcEnvelope::new(s, e, center, r_exact);
    let (large, sweep, err0, err1) = arc.flags(target, dir);
    let min_err = err0.min(err1);
    ZoneArcFlags {
        large,
        sweep,
        tie: (err0 - err1).abs() <= tol,
        mismatch: !min_err.is_finite() || min_err > tol,
    }
}

fn push_zone_move(path: &mut String, p: (f64, f64), have_m: &mut bool) {
    if *have_m {
        return;
    }
    path.push_str("M ");
    fmt_nm_into(path, p.0);
    path.push(' ');
    fmt_nm_into(path, p.1);
    path.push(' ');
    *have_m = true;
}

fn push_zone_line(path: &mut String, p: (f64, f64)) {
    path.push_str("L ");
    fmt_nm_into(path, p.0);
    path.push(' ');
    fmt_nm_into(path, p.1);
    path.push(' ');
}

/// One `A` command without a trailing space. Closed zone paths add the space
/// before the next command; standalone strokes keep the string byte-identical.
fn push_zone_arc(path: &mut String, r: f64, flags: &ZoneArcFlags, e: (f64, f64)) {
    path.push_str("A ");
    fmt_nm_into(path, r);
    path.push(' ');
    fmt_nm_into(path, r);
    let _ = write!(path, " 0 {} {} ", flags.large, flags.sweep);
    fmt_nm_into(path, e.0);
    path.push(' ');
    fmt_nm_into(path, e.1);
}

/// Emit a zone arc, splitting a full circle into two 180-degree arcs.
///
/// W3C SVG 1.1 F.6.2 (normative): "If the endpoints (x1,y1) and (x2,y2) are
/// identical, then this is equivalent to omitting the elliptical arc segment
/// entirely." A single `A` with start == end is therefore *invisible* in every
/// conforming renderer (including `new Path2D(...)` in Chromium). Cadence's
/// exportJson (`arcToSvgPath`) handles this by replacing the circle's end with
/// the diametral point and emitting two arcs; IBOM's `svgpath.py` states the
/// same rule ("start and end cannot be the same. To make a full ellipse or
/// circle, use two Arc objects"). We match that: two large-arc=0 sweeps via
/// the horizontal diametral point `(cx - r, cy)`, preserving direction.
///
/// `s` is the current point (arc start), `e` the stored arc end. The opposite
/// point is re-derived from `s` and the emitted radius so both halves share
/// one serialized radius. The tolerance is relative to the radius: BRD stores
/// millidegree/mil words, so a "closed" circle can differ by < 1e-9 board
/// units between its two endpoint words.
fn push_zone_arc_or_circle(
    path: &mut String,
    r: f64,
    flags: &ZoneArcFlags,
    s: (f64, f64),
    e: (f64, f64),
) {
    let closed = ((s.0 - e.0).powi(2) + (s.1 - e.1).powi(2)).sqrt() <= r * 1e-9;
    if !closed {
        push_zone_arc(path, r, flags, e);
        return;
    }
    // Derive the opposite point from the SAME emitted radius and the rounded
    // start point the path already carries. Rounding `r` and `(cx - r)`
    // independently can break `endpoint distance == 2r` on sub-mm cutouts,
    // which renders a lens instead of a circle. Reusing `s.1` verbatim keeps
    // the two halves exactly horizontal after serialization.
    let r_s = fmt_nm(r);
    let sx_s = fmt_nm(s.0);
    let r_e: f64 = r_s.parse().expect("fmt_nm emits a number");
    let sx_e: f64 = sx_s.parse().expect("fmt_nm emits a number");
    let diametral = (sx_e - 2.0 * r_e, s.1);
    let half = ZoneArcFlags {
        large: 0,
        sweep: flags.sweep,
        tie: flags.tie,
        mismatch: flags.mismatch,
    };
    push_zone_arc(path, r, &half, diametral);
    path.push(' ');
    push_zone_arc(path, r, &half, s);
}

impl<'a> FieldReader<'a> {
    /// Walk a zone's segment chain (x15/x16/x17 lines and x01 arcs) into one
    /// closed SVG path. Returns `None` when no reachable segment exists. Shared
    /// by the main boundary and its cut-out (island/hole) outlines. `stats`
    /// accumulates (ambiguous, mismatch) arc-bbox disambiguation counts for the
    /// W-X01-ARC-BBOX diagnostics.
    pub(super) fn walk_zone_segments(
        &self,
        first_seg: u32,
        stats: &mut (usize, usize),
    ) -> Option<String> {
        let mut path = String::with_capacity(256);
        let mut have_m = false;
        let mut seen = AHashSet::new();
        let mut fk = first_seg;
        let mut guard = 0usize;
        while fk != 0 && guard < MAX_GEOM_SEGMENTS {
            guard += 1;
            if !seen.insert(fk) {
                break;
            }
            let (st, so) = self.object(fk)?;
            let (next, p0, p1) = match st {
                0x15..=0x17 => {
                    let s = (
                        self.x(self.i32(so + self.offs.t15_coords)),
                        self.y(self.i32(so + self.offs.t15_coords + 4)),
                    );
                    let e = (
                        self.x(self.i32(so + self.offs.t15_coords + 8)),
                        self.y(self.i32(so + self.offs.t15_coords + 12)),
                    );
                    (self.u32(so + self.offs.t15_next), s, e)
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
                    let r = self.cd_len(so + self.offs.t01_r);
                    let cx_exact = self.cd_len_exact(so + self.offs.t01_x);
                    let cy_exact = self.cd_y_exact(so + self.offs.t01_y);
                    let r_exact = self.cd_len_exact(so + self.offs.t01_r);
                    let target = [
                        self.len(self.i32(so + self.offs.t01_bbox)),
                        self.len(self.i32(so + self.offs.t01_bbox + 4)),
                        self.len(self.i32(so + self.offs.t01_bbox + 8)),
                        self.len(self.i32(so + self.offs.t01_bbox + 12)),
                    ];
                    let dir = u8_at(&self.buf, so + self.offs.t01_dir);
                    let tol = self.len(10);
                    let flags = decode_zone_arc_flags(
                        s,
                        e,
                        (cx_exact, cy_exact),
                        r_exact,
                        target,
                        dir,
                        tol,
                    );
                    if flags.tie {
                        stats.0 += 1;
                    }
                    if flags.mismatch {
                        stats.1 += 1;
                    }
                    push_zone_move(&mut path, s, &mut have_m);
                    push_zone_arc_or_circle(&mut path, r, &flags, s, e);
                    path.push(' ');
                    fk = self.u32(so + self.offs.t01_next);
                    continue;
                }
                _ => break,
            };
            push_zone_move(&mut path, p0, &mut have_m);
            push_zone_line(&mut path, p1);
            fk = next;
        }
        if !have_m {
            return None;
        }
        path.push('Z');
        Some(path)
    }

    /// One x01 arc as a standalone stroke SVG path
    /// (`M sx sy A r r 0 large sweep ex ey`). Sweep/large-arc flags are derived
    /// the same way as zone arcs (bbox disambiguation against the stored arc
    /// bbox), so a silk stroke reuses the exact geometry the zone walker does.
    pub(super) fn arc_svgpath(&self, so: usize) -> Option<String> {
        let s = (
            self.x(self.i32(so + self.offs.t01_coords)),
            self.y(self.i32(so + self.offs.t01_coords + 4)),
        );
        let e = (
            self.x(self.i32(so + self.offs.t01_coords + 8)),
            self.y(self.i32(so + self.offs.t01_coords + 12)),
        );
        let r = self.cd_len(so + self.offs.t01_r);
        let cx_exact = self.cd_len_exact(so + self.offs.t01_x);
        let cy_exact = self.cd_y_exact(so + self.offs.t01_y);
        let r_exact = self.cd_len_exact(so + self.offs.t01_r);
        let target = [
            self.len(self.i32(so + self.offs.t01_bbox)),
            self.len(self.i32(so + self.offs.t01_bbox + 4)),
            self.len(self.i32(so + self.offs.t01_bbox + 8)),
            self.len(self.i32(so + self.offs.t01_bbox + 12)),
        ];
        let dir = u8_at(&self.buf, so + self.offs.t01_dir);
        let flags = decode_zone_arc_flags(s, e, (cx_exact, cy_exact), r_exact, target, dir, 0.0);
        let mut path = String::with_capacity(64);
        let mut have_m = false;
        push_zone_move(&mut path, s, &mut have_m);
        push_zone_arc(&mut path, r, &flags, e);
        Some(path)
    }

    /// Keys of the related blocks of a pour, following the group chain
    /// `x28.ptr7 -> x2C -> x37.m_Ptrs[]` (KiCad `getShapeRelatedBlocks`). May
    /// include the owner itself, cut-out (island/hole) shapes, and non-shape
    /// members (e.g. the owning net); callers filter by type.
    pub(super) fn zone_member_keys(&self, o: usize) -> Vec<u32> {
        let mut out = Vec::new();
        let table_key = self.u32(o + self.offs.t28_tableptr);
        if table_key == 0 || !self.is_type(table_key, 0x2C) {
            return out;
        }
        let Some(ot) = self.off(table_key) else {
            return out;
        };
        let arr_key = self.u32(ot + self.offs.t2c_ptr1);
        if arr_key == 0 || !self.is_type(arr_key, 0x37) {
            return out;
        }
        let Some(oa) = self.off(arr_key) else {
            return out;
        };
        let count = (self.u32(oa + self.offs.t37_count) as usize).min(100);
        for i in 0..count {
            let mkey = self.u32(oa + self.offs.t37_ptrs + i * 4);
            if mkey != 0 {
                out.push(mkey);
            }
        }
        out
    }

    /// Cut-out (island/hole) outlines of a pour: every member that is itself an
    /// x28 shape contributes one closed outline to be subtracted from the
    /// boundary (SVG evenodd fill). Members that are not shapes (e.g. the
    /// owning net) are skipped.
    pub(super) fn zone_cutouts(
        &self,
        members: &[u32],
        self_key: u32,
        stats: &mut (usize, usize),
    ) -> Vec<String> {
        let mut out = Vec::new();
        for &mkey in members {
            if mkey == self_key || !self.is_type(mkey, 0x28) {
                continue;
            }
            let Some(mo) = self.off(mkey) else {
                continue;
            };
            if let Some(path) =
                self.walk_zone_segments(self.u32(mo + self.offs.t28_firstseg), stats)
            {
                out.push(path);
            }
        }
        out
    }

    /// Keepout *holes* of a copper pour: the 0x34 KEEPOUT chain hung off the
    /// x28 shape's `m_FirstKeepoutPtr` (KiCad `shapeToPolySet` walks this exact
    /// chain and adds each keepout's own segment chain as a polygon hole). This
    /// is a second void mechanism alongside the x2C/x37 member cut-outs above:
    /// thermal-relief voids, pad/via clearances and route keepouts are stored as
    /// 0x34 children of the pour, not as x28 member shapes. Missing them leaves
    /// the pour "solid" where the board actually has clearance holes.
    pub(super) fn zone_keepout_holes(&self, o: usize, stats: &mut (usize, usize)) -> Vec<String> {
        let mut out = Vec::new();
        let mut hole = self.u32(o + self.offs.t28_firstkeepout);
        let mut seen = AHashSet::new();
        while hole != 0 && seen.insert(hole) {
            let Some(ho) = self.typed_off(hole, 0x34) else {
                break;
            };
            if let Some(path) =
                self.walk_zone_segments(self.u32(ho + self.offs.t34_firstseg), stats)
            {
                out.push(path);
            }
            hole = self.u32(ho + self.offs.t34_next);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{
        decode_zone_arc_flags, push_zone_arc, push_zone_arc_or_circle, push_zone_line,
        push_zone_move, ZoneArcFlags,
    };

    #[test]
    fn zone_path_commands_keep_exact_spacing() {
        let mut path = String::new();
        let mut have_m = false;
        push_zone_move(&mut path, (1.0, 2.0), &mut have_m);
        push_zone_move(&mut path, (9.0, 9.0), &mut have_m);
        push_zone_line(&mut path, (3.0, 4.0));
        push_zone_arc(
            &mut path,
            5.0,
            &ZoneArcFlags {
                large: 1,
                sweep: 0,
                tie: false,
                mismatch: false,
            },
            (6.0, 7.0),
        );
        assert_eq!(path, "M 1 2 L 3 4 A 5 5 0 1 0 6 7");
    }

    #[test]
    fn full_circle_splits_into_two_semi_arcs() {
        // W3C SVG 1.1 F.6.2: A with start == end is omitted entirely. Match
        // Cadence exportJson: two 180-degree arcs through the diametral point.
        let flags = ZoneArcFlags {
            large: 1,
            sweep: 1,
            tie: false,
            mismatch: false,
        };
        let mut path = String::new();
        push_zone_move(&mut path, (5.0, 0.0), &mut false);
        push_zone_arc_or_circle(&mut path, 5.0, &flags, (5.0, 0.0), (5.0, 0.0));
        assert_eq!(path, "M 5 0 A 5 5 0 0 1 -5 0 A 5 5 0 0 1 5 0");
    }

    #[test]
    fn sub_mm_full_circle_keeps_diameter_after_rounding() {
        // Regression: a 1.3 mm NPTH cutout under the scaled-unit path used to
        // emit r=0.022 with endpoints only 0.043 apart (2r=0.044), which SVG
        // renders as a lens. The opposite point must be re-derived from the
        // same emitted radius so the serialized halves stay a true circle.
        let r = 0.0216667;
        let s = (0.25 + r, -0.11);
        let flags = ZoneArcFlags {
            large: 0,
            sweep: 1,
            tie: false,
            mismatch: false,
        };
        let mut path = String::new();
        push_zone_arc_or_circle(&mut path, r, &flags, s, s);
        let nums: Vec<f64> = path
            .split_whitespace()
            .filter_map(|t| t.parse::<f64>().ok())
            .collect();
        // A r r 0 0 sweep dx dy A r r 0 0 sweep sx sy
        assert_eq!(nums.len(), 14, "path: {path}");
        assert_eq!(nums[0], nums[7], "both halves must share one radius");
        let emitted_r = nums[0];
        let d = ((nums[5] - nums[12]).powi(2) + (nums[6] - nums[13]).powi(2)).sqrt();
        assert!(
            (d - 2.0 * emitted_r).abs() < 1e-9,
            "endpoint distance {d} != 2r {} (path: {path})",
            2.0 * emitted_r
        );
        assert_eq!(nums[6], nums[13], "halves must be horizontal");
    }

    #[test]
    fn non_closed_arc_keeps_single_command() {
        // A normal arc must stay byte-identical: only start==end is split.
        let flags = ZoneArcFlags {
            large: 0,
            sweep: 1,
            tie: false,
            mismatch: false,
        };
        let mut path = String::new();
        push_zone_arc_or_circle(&mut path, 5.0, &flags, (5.0, 0.0), (0.0, 5.0));
        let mut expected = String::new();
        push_zone_arc(&mut expected, 5.0, &flags, (0.0, 5.0));
        assert_eq!(path, expected);
    }

    #[test]
    fn zone_arc_flags_follow_the_brd_direction_bit() {
        let cw = decode_zone_arc_flags(
            (1.0, 0.0),
            (-1.0, 0.0),
            (0.0, 0.0),
            1.0,
            [0.0; 4],
            0x40,
            1e-9,
        );
        let ccw = decode_zone_arc_flags(
            (1.0, 0.0),
            (-1.0, 0.0),
            (0.0, 0.0),
            1.0,
            [0.0; 4],
            0x00,
            1e-9,
        );
        assert_eq!(cw.sweep, 1);
        assert_eq!(ccw.sweep, 0);
    }
}
