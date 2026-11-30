//! Shared geometry and numeric primitives for the BRD → BoardIR → IBOM chain.
//!
//! `pub(crate)` only: this is an internal refactor seam, not a public API.
//! Every function here is a verbatim extraction of code that used to live in
//! `field_reader.rs` / `mapper.rs`, so moving a call site must not change a
//! single output byte.

use std::fmt::Write as _;

/// Normalise any angle into [0, 360). `rem_euclid` is the O(1) form of the old
/// `while d < 0 { d += 360 } while d >= 360 { d -= 360 }` loop.
pub(crate) fn norm_angle(d: f64) -> f64 {
    d.rem_euclid(360.0)
}

/// Append a coordinate for the SVG path. 6 decimal places matches the JSON
/// payload (`round_half_even(f, 6)`), the stroke-font formatter and Cadence
/// exportJson's `%f` / iBOM's `.6f`. 3 decimals was tried to shrink paths
/// ~14%, but on scaled unit paths a small hole's radius and its opposite
/// endpoint round independently and can break `endpoint distance == 2r`,
/// which draws a lens instead of a circle. Integral values stay integers;
/// trailing zeros are trimmed.
///
/// The zone SVG path builder calls this ~80k times per board, so it writes
/// straight into the shared path buffer instead of returning a fresh `String`
/// per coordinate.
pub(crate) fn fmt_num_into(out: &mut String, v: f64) {
    if !v.is_finite() || v == 0.0 {
        out.push('0');
        return;
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        let _ = write!(out, "{}", v as i64);
        return;
    }
    // 6 decimals, then trim trailing zeros in place to avoid a second
    // allocation (14.900000 -> 14.9, 14.916667 stays 14.916667).
    let start = out.len();
    let _ = write!(out, "{:.6}", v);
    let mut end = out.len();
    while end > start && out.as_bytes()[end - 1] == b'0' {
        end -= 1;
    }
    if end > start && out.as_bytes()[end - 1] == b'.' {
        end -= 1;
    }
    out.truncate(end);
}

/// Append an integer-nanometre SVG coordinate. IR 1.0.0 path text must be exact
/// integer nm, so this quantises once instead of using the mm-oriented six
/// decimal formatter. Non-finite input becomes canonical zero.
pub(crate) fn fmt_nm_into(out: &mut String, v: f64) {
    if !v.is_finite() {
        out.push('0');
        return;
    }
    let _ = write!(out, "{}", v.round_ties_even() as i64);
}

/// Owned variant of [`fmt_nm_into`], used where a radius string is parsed back
/// for the diametral-point derivation of 360° zone arcs.
pub(crate) fn fmt_nm(v: f64) -> String {
    let mut s = String::new();
    fmt_nm_into(&mut s, v);
    s
}

/// L1 distance between two `[minx, miny, maxx, maxy]` boxes.
pub(crate) fn bbox_l1(a: [f64; 4], b: [f64; 4]) -> f64 {
    (0..4).map(|i| (a[i] - b[i]).abs()).sum()
}

/// Pre-decoded arc geometry. `sa` / `ea` are computed once here and shared by
/// both sweep candidates; the old code recomputed four `atan2` calls per arc
/// (two per `arc_candidate` invocation).
pub(crate) struct ArcEnvelope {
    /// Start angle in mathematical (Y-up) convention, normalised to [0, 360).
    sa: f64,
    /// End angle in the same convention.
    ea: f64,
    cx: f64,
    /// BoardIR Y of the centre (already Y-up); negated when building the bbox,
    /// exactly as the original `arc_candidate` did.
    cy: f64,
    r: f64,
}

impl ArcEnvelope {
    /// Decode start/end angles once from an x01 arc's endpoints, centre and
    /// radius. All arguments use BoardIR (Y-up) coordinates.
    pub(crate) fn new(s: (f64, f64), e: (f64, f64), c: (f64, f64), r: f64) -> Self {
        let (sx, sy) = s;
        let (ex, ey) = e;
        let (cx, cy) = c;
        let sa = norm_angle((-(sy - cy)).atan2(sx - cx).to_degrees());
        let ea = norm_angle((-(ey - cy)).atan2(ex - cx).to_degrees());
        Self { sa, ea, cx, cy, r }
    }

    /// Candidate SVG arc envelope for one sweep flag.
    ///
    /// SVG `sweep=1` traverses decreasing mathematical angle (clockwise on
    /// screen), `sweep=0` increasing. The returned delta is what
    /// `arcToSvgPath()` uses for `large-arc-flag = delta > 180`.
    pub(crate) fn candidate(&self, sweep: u8) -> ([f64; 4], f64) {
        let Self { sa, ea, cx, cy, r } = *self;
        let cym = -cy; // mathematical Y of the centre; BoardIR Y is already flipped
        let intervals: &[(f64, f64)] = if sweep == 1 {
            // decreasing: sweep=1
            if sa > ea {
                &[(ea, sa)]
            } else {
                &[(0.0, sa), (ea, 360.0)]
            }
        } else if sa < ea {
            &[(sa, ea)]
        } else {
            &[(sa, 360.0), (0.0, ea)]
        };
        let delta = if sweep == 1 {
            if sa > ea {
                sa - ea
            } else {
                sa + 360.0 - ea
            }
        } else if sa > ea {
            ea + 360.0 - sa
        } else {
            ea - sa
        };

        let mut bbox = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        let include = |deg: f64, bbox: &mut [f64; 4]| {
            let t = deg.to_radians();
            let x = cx + r * t.cos();
            let y = cym + r * t.sin();
            bbox[0] = bbox[0].min(x);
            bbox[1] = bbox[1].min(y);
            bbox[2] = bbox[2].max(x);
            bbox[3] = bbox[3].max(y);
        };
        for &(a0, a1) in intervals {
            include(a0, &mut bbox);
            include(a1, &mut bbox);
            for m in [0.0_f64, 90.0, 180.0, 270.0, 360.0] {
                if m >= a0 - 1e-9 && m <= a1 + 1e-9 {
                    include(m, &mut bbox);
                }
            }
        }
        (bbox, delta)
    }

    /// Resolve sweep / large-arc flags from the BRD's own direction bit.
    ///
    /// `dir` is byte 3 of the x01 object: `0x40` = CLOCKWISE (SVG sweep=1),
    /// `0x00` = COUNTERCLOCKWISE (sweep=0). extracta view5 confirms the mapping
    /// against all 20661 board-level ETCH arcs with zero exceptions. The stored
    /// bbox is only a cross-check now: its two sweep candidates can be exactly
    /// tied (7558 arcs on the main sample), which made the old bbox-only rule
    /// default to sweep=0 and silently reverse every CW arc in that tie.
    ///
    /// Returns `(large, sweep, err0, err1)`; errors keep the diagnostic policy
    /// in the caller (ambiguity/mismatch reporting), not in geometry.
    pub(crate) fn flags(&self, target: [f64; 4], dir: u8) -> (u8, u8, f64, f64) {
        let (b0, d0) = self.candidate(0);
        let (b1, d1) = self.candidate(1);
        let err0 = bbox_l1(b0, target);
        let err1 = bbox_l1(b1, target);
        let sweep = match dir {
            0x40 => 1,
            0x00 => 0,
            _ => {
                if err0 <= err1 {
                    0
                } else {
                    1
                }
            }
        };
        let delta = if sweep == 0 { d0 } else { d1 };
        let large = if delta > 180.0 { 1 } else { 0 };
        (large, sweep, err0, err1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 测试伪随机源统一由 `hash::test_support::Lcg` 提供。
    use crate::hash::test_support::Lcg;

    /// Independent oracle: sample the arc densely in angle space and take the
    /// min/max directly. Deliberately does NOT reuse `candidate`'s interval
    /// decomposition — that would copy the logic under test. Sampling at
    /// 0.1 deg bounds the bbox underestimate by ~r*(1-cos(0.05 deg)).
    fn dense_arc_bbox(cx: f64, cy: f64, r: f64, sa: f64, delta: f64, sweep: u8) -> [f64; 4] {
        let cym = -cy; // candidate() uses mathematical Y = -BoardIR Y
        let dir = if sweep == 1 { -1.0 } else { 1.0 };
        let steps = ((delta / 0.1).ceil() as usize).max(1);
        let mut bb = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for k in 0..=steps {
            let deg = sa + dir * delta * (k as f64) / (steps as f64);
            let t = deg.to_radians();
            let x = cx + r * t.cos();
            let y = cym + r * t.sin();
            bb[0] = bb[0].min(x);
            bb[1] = bb[1].min(y);
            bb[2] = bb[2].max(x);
            bb[3] = bb[3].max(y);
        }
        bb
    }

    #[test]
    fn norm_angle_wraps_negative_and_positive() {
        assert_eq!(norm_angle(-1.0), 359.0);
        assert_eq!(norm_angle(361.0), 1.0);
        assert!((norm_angle(720.0) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn fmt_num_into_keeps_six_places_and_trims() {
        let mut s = String::new();
        fmt_num_into(&mut s, 14.9);
        assert_eq!(s, "14.9");
        s.clear();
        fmt_num_into(&mut s, 14.916667);
        assert_eq!(s, "14.916667");
        s.clear();
        fmt_num_into(&mut s, 0.022666666);
        assert_eq!(s, "0.022667");
        s.clear();
        fmt_num_into(&mut s, 42.0);
        assert_eq!(s, "42");
        s.clear();
        fmt_num_into(&mut s, f64::NAN);
        assert_eq!(s, "0");
    }

    #[test]
    fn arc_bbox_disambiguates_semicircle() {
        let s = (0.0, -1.0);
        let e = (0.0, 1.0);
        let arc = ArcEnvelope::new(s, e, (0.0, 0.0), 1.0);
        let (b0, _) = arc.candidate(0);
        let (b1, _) = arc.candidate(1);
        assert!(bbox_l1(b0, [-1.0, -1.0, 0.0, 1.0]) < 1e-9);
        assert!(bbox_l1(b1, [0.0, -1.0, 1.0, 1.0]) < 1e-9);
    }

    #[test]
    fn arc_delta_marks_large_arc() {
        let s = (1.0, 0.0);
        let e = (0.0, -1.0);
        let arc = ArcEnvelope::new(s, e, (0.0, 0.0), 1.0);
        let (_, d0) = arc.candidate(0);
        let (_, d1) = arc.candidate(1);
        assert!((d0 - 90.0).abs() < 1e-9);
        assert!((d1 - 270.0).abs() < 1e-9);
    }

    #[test]
    fn direction_bit_overrides_a_bbox_tie() {
        // A half-circle: both sweep candidates have the same L1 error against
        // a symmetric bbox, so the old rule always picked sweep=0. The BRD
        // direction bit must win regardless.
        let arc = ArcEnvelope::new((0.0, -1.0), (0.0, 1.0), (0.0, 0.0), 1.0);
        let target = [-1.0, -1.0, 1.0, 1.0];
        let (_, cw, _, _) = arc.flags(target, 0x40);
        let (_, ccw, _, _) = arc.flags(target, 0x00);
        assert_eq!(cw, 1, "0x40 = CLOCKWISE = SVG sweep 1");
        assert_eq!(ccw, 0, "0x00 = COUNTERCLOCKWISE = SVG sweep 0");
        // Unknown direction falls back to the old bbox rule rather than panic.
        let (_, fallback, _, _) = arc.flags(target, 0x7f);
        assert!(fallback == 0 || fallback == 1);
    }

    #[test]
    fn arc_candidate_bbox_tightly_covers_dense_sampling() {
        // Property: the analytic bbox (interval endpoints + axis extrema)
        // must (a) contain every densely sampled arc point and (b) not be
        // loose by more than the sampling resolution. This is the core
        // geometric claim behind sweep disambiguation, checked against an
        // independent oracle instead of hand-picked examples.
        let mut rng = Lcg(0xA1_60B_00D);
        for _ in 0..200 {
            let r = rng.range(0.5, 40.0);
            let cx = rng.range(-30.0, 30.0);
            let cy = rng.range(-30.0, 30.0);
            // Build an arc from two angles strictly apart so delta is well
            // defined; radius/centre need not match the chord exactly — the
            // bbox is a function of (sa, ea, r, centre) alone.
            let sa = rng.range(0.0, 360.0);
            let ea = norm_angle(sa + rng.range(1.0, 359.0));
            let start = (
                cx + r * sa.to_radians().cos(),
                cy + r * sa.to_radians().sin(),
            );
            let end = (
                cx + r * ea.to_radians().cos(),
                cy + r * ea.to_radians().sin(),
            );
            let arc = ArcEnvelope::new(start, end, (cx, cy), r);
            let tol = r * (1.0 - 0.05_f64.to_radians().cos()) + 1e-6;
            for sweep in [0u8, 1u8] {
                let (bbox, delta) = arc.candidate(sweep);
                let dense = dense_arc_bbox(cx, cy, r, arc.sa, delta, sweep);
                // (a) analytic bbox covers the sampled points.
                assert!(
                    bbox[0] <= dense[0] + tol
                        && bbox[1] <= dense[1] + tol
                        && bbox[2] >= dense[2] - tol
                        && bbox[3] >= dense[3] - tol,
                    "analytic bbox {bbox:?} failed to cover dense {dense:?} (tol {tol})"
                );
                // (b) not looser than the sampling resolution (tightness).
                assert!(
                    bbox[0] >= dense[0] - tol
                        && bbox[1] >= dense[1] - tol
                        && bbox[2] <= dense[2] + tol
                        && bbox[3] <= dense[3] + tol,
                    "analytic bbox {bbox:?} too loose vs dense {dense:?} (tol {tol})"
                );
            }
        }
    }

    #[test]
    fn arc_sweep_deltas_are_complementary() {
        // Property: the two sweep directions partition the circle, so their
        // deltas sum to 360 for any non-degenerate (sa != ea) arc.
        let mut rng = Lcg(0xC0_FF_EE);
        for _ in 0..200 {
            let sa = rng.range(0.0, 360.0);
            let ea = norm_angle(sa + rng.range(0.5, 359.5));
            // Endpoints on a unit circle centred at 0 give exactly sa/ea.
            let arc = ArcEnvelope::new(
                (sa.to_radians().cos(), sa.to_radians().sin()),
                (ea.to_radians().cos(), ea.to_radians().sin()),
                (0.0, 0.0),
                1.0,
            );
            let (_, d0) = arc.candidate(0);
            let (_, d1) = arc.candidate(1);
            assert!(
                (d0 + d1 - 360.0).abs() < 1e-9,
                "d0={d0} d1={d1} sa={sa} ea={ea}"
            );
        }
    }
}
