//! Split-out field accessors: net_name, net_via_x04, via_regular_width, via_drill_diameter, seg_to_j, copper_layer_name.
//! Methods are `pub(super)` only within `field_reader`; public API is unchanged.

use super::{board_coord, cadence_double_from_words, nm, nm2, FieldReader};

/// Four raw BRD endpoint words -> BoardIR start/end points. Mirrors the
/// `x()`/`y()` pair: scale every word, and negate Y because Allegro's Y grows
/// downward while BoardIR/HTML Y grows upward. Pure so endpoint orientation
/// can be tested without constructing a full BRD object table.
fn endpoint_points(raw: [i32; 4], scale: f64) -> ([f64; 2], [f64; 2]) {
    (
        [
            board_coord(raw[0], scale, false),
            board_coord(raw[1], scale, true),
        ],
        [
            board_coord(raw[2], scale, false),
            board_coord(raw[3], scale, true),
        ],
    )
}

/// Arc center/radius as C++ `seg_to_j` emits them: decode the CadenceDouble,
/// truncate toward zero into `i32`, then apply the same unit scale (Y negated).
/// Kept pure so the truncation/scale contract is testable independently of
/// byte offsets.
fn cadence_coord(hi: u32, lo: u32, scale: f64, flip_y: bool) -> f64 {
    board_coord(cadence_double_from_words(hi, lo) as i32, scale, flip_y)
}

impl<'a> FieldReader<'a> {
    /// Net name by x1B key: net_name string ref -> string table.
    pub(super) fn net_name(&self, k1b: u32) -> String {
        if !self.is_type(k1b, 0x1B) {
            return String::new();
        }
        let o = match self.off(k1b) {
            Some(v) => v,
            None => return String::new(),
        };
        let sref = self.u32(o + self.offs.t1b_netname);
        self.string(sref).unwrap_or("").to_owned()
    }

    /// Resolve the net attached to a pin/line via its ptr1 -> x04 -> ptr1 -> x1B.
    pub(super) fn net_via_x04(&self, ptr1: u32) -> String {
        if !self.is_type(ptr1, 0x04) {
            return String::new();
        }
        let o = match self.off(ptr1) {
            Some(v) => v,
            None => return String::new(),
        };
        let k1b = self.u32(o + self.offs.x04_ptr1);
        self.net_name(k1b)
    }

    /// exportJson reports a via's copper width from the padstack REGULAR pad,
    /// not from x33's axis-aligned bbox (thermal/anti-pad) or symbol size.
    /// In the kA172 t13 layout the padstack-level regular pad is parts[3];
    /// the same value repeats in each layer group, parts[21+layer*4+2].
    pub(super) fn via_regular_width(&self, o1c: usize) -> f64 {
        let o = o1c + self.offs.t1c_fixed + 3 * self.offs.t13_size + self.offs.t13_w;
        self.len(self.u32(o) as i32)
    }

    /// Drill (hole) diameter of a via's padstack, read from the same x1C
    /// `t1c_drillsize` field `parse_padstack` uses. Returns `None` when the
    /// field is zero (SMD-pad-style via definition with no hole). Kept
    /// separate from the padstack path because vias only need the diameter,
    /// not the full Drill envelope.
    pub(super) fn via_drill_diameter(&self, o1c: usize) -> Option<f64> {
        let d = self.len(self.u32(o1c + self.offs.t1c_drillsize) as i32);
        if d > 0.0 {
            Some(d)
        } else {
            None
        }
    }

    /// Segment object (x15/x16/x17/x01) -> v2 segment JSON. Returns None if k
    /// is not a registered segment type. Mirrors C++ seg_to_j().
    pub(super) fn seg_to_j(&self, k: u32, include_arc: bool) -> Option<(crate::ir::Track, u32)> {
        let t = self.ty(k)?;
        let o = self.off(k)?;
        let seg = match t {
            0x15..=0x17 => {
                let (start, end) = endpoint_points(
                    [
                        self.i32(o + self.offs.t15_coords),
                        self.i32(o + self.offs.t15_coords + 4),
                        self.i32(o + self.offs.t15_coords + 8),
                        self.i32(o + self.offs.t15_coords + 12),
                    ],
                    self.scale,
                );
                crate::ir::Track::Segment {
                    net: None,
                    start: nm2(start),
                    end: nm2(end),
                    width: Some(nm(self.len(self.i32(o + self.offs.t15_width)))),
                }
            }
            0x01 if include_arc => {
                // C++ seg_to_j reads center x/y and radius as CadenceDouble,
                // i.e. (int32_t)(double) of a word-swapped double. Reading
                // these three as plain i32 yields only the high word and
                // produced ~275000mm garbage on boards that actually carry
                // x01 arcs (beaglebone_ai64, lay_35104_b).
                let (start, end) = endpoint_points(
                    [
                        self.i32(o + self.offs.t01_coords),
                        self.i32(o + self.offs.t01_coords + 4),
                        self.i32(o + self.offs.t01_coords + 8),
                        self.i32(o + self.offs.t01_coords + 12),
                    ],
                    self.scale,
                );
                crate::ir::Track::Arc {
                    net: None,
                    start: nm2(start),
                    end: nm2(end),
                    center: nm2([
                        cadence_coord(
                            self.u32(o + self.offs.t01_x),
                            self.u32(o + self.offs.t01_x + 4),
                            self.scale,
                            false,
                        ),
                        cadence_coord(
                            self.u32(o + self.offs.t01_y),
                            self.u32(o + self.offs.t01_y + 4),
                            self.scale,
                            true,
                        ),
                    ]),
                    radius: nm(cadence_coord(
                        self.u32(o + self.offs.t01_r),
                        self.u32(o + self.offs.t01_r + 4),
                        self.scale,
                        false,
                    )),
                    startangle: None,
                    endangle: None,
                    width: Some(nm(self.len(self.i32(o + self.offs.t01_width)))),
                }
            }
            _ => return None,
        };
        let next = if t == 0x01 {
            self.u32(o + self.offs.t01_next)
        } else {
            self.u32(o + self.offs.t15_next)
        };
        Some((seg, next))
    }

    pub(super) fn copper_layer_name(layer: u8, n: u8) -> String {
        if layer == 0 {
            "F.Cu".to_owned()
        // Widen before adding: `layer + 1` overflowed u8 at layer 255 and
        // panicked in debug builds. Real BRD layer codes never reach 255, so
        // all valid inputs keep the exact same result; only the invalid code
        // now folds to B.Cu instead of crashing the parser.
        } else if u16::from(layer) + 1 >= u16::from(n) {
            "B.Cu".to_owned()
        } else {
            format!("In{}.Cu", layer)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{cadence_coord, endpoint_points, FieldReader};

    #[test]
    fn endpoint_points_scale_x_and_negate_y() {
        // BRD stores Y growing down; BoardIR/HTML grows up. Start and end must
        // both get the same orientation, and scale applies to each word.
        let (start, end) = endpoint_points([100, 200, -300, 400], 0.5);
        assert_eq!(start, [50.0, -100.0]);
        assert_eq!(end, [-150.0, -200.0]);
        let (zero, zero_end) = endpoint_points([0, 0, 0, 0], 25.4);
        assert_eq!(zero, [0.0, 0.0]);
        assert_eq!(zero_end, [0.0, 0.0]);
    }

    #[test]
    fn cadence_coord_truncates_toward_zero_then_scales() {
        // C++ seg_to_j casts the decoded double to int32_t before scaling:
        // 1.9 -> 1, -1.9 -> -1 (truncation, not rounding). Center X is kept
        // positive, center Y negated, radius always positive.
        let one = f64::to_bits(1.9);
        let neg = f64::to_bits(-1.9);
        let (oh, ol) = ((one >> 32) as u32, one as u32);
        let (nh, nl) = ((neg >> 32) as u32, neg as u32);
        assert_eq!(cadence_coord(oh, ol, 2.0, false), 2.0);
        assert_eq!(cadence_coord(oh, ol, 2.0, true), -2.0);
        assert_eq!(cadence_coord(nh, nl, 2.0, false), -2.0);
        assert_eq!(cadence_coord(nh, nl, 2.0, true), 2.0);
    }

    #[test]
    fn copper_layer_names_cover_front_inner_and_back() {
        assert_eq!(FieldReader::copper_layer_name(0, 4), "F.Cu");
        assert_eq!(FieldReader::copper_layer_name(1, 4), "In1.Cu");
        assert_eq!(FieldReader::copper_layer_name(3, 4), "B.Cu");
        assert_eq!(FieldReader::copper_layer_name(1, 2), "B.Cu");
        assert_eq!(FieldReader::copper_layer_name(254, 2), "B.Cu");
    }

    #[test]
    fn copper_layer_name_max_code_does_not_overflow_debug_builds() {
        // layer=255 would overflow `layer + 1` under u8; widen to u16 keeps
        // valid-input behaviour identical while folding the invalid code.
        assert_eq!(FieldReader::copper_layer_name(255, 2), "B.Cu");
        assert_eq!(FieldReader::copper_layer_name(255, 255), "B.Cu");
    }
}
