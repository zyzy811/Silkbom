//! Split-out field accessors: read_t13, figure_shape, pad_svgpath, parse_padstack, refdes, component_values, component_side.
//! Methods are `pub(super)` only within `field_reader`; public API is unchanged.

use std::collections::{HashMap, HashSet};

use super::{nm, nm2, BoundElem, FieldReader};
use crate::brd_version::{
    T03_HDR1_COMP_VALUE, T1C_ANTIPAD_COMPONENT, T1C_FLAG_PLATED, T1C_PAD_COMPONENT,
    T1C_THERMAL_COMPONENT,
};
use crate::byte_reader::u8_at;
use crate::geometry::fmt_nm;
use crate::ir::Diagnostic;
use crate::model::{BboxInput, BboxSource, Pad, Padstack};

/// x03 field subtype codes whose payload is a plain string in Allegro BRD.
/// VALUE is reached through x06 -> x03 -> x07; only these subtypes carry the
/// human-readable field text. Other subtypes may still be x03 objects but
/// must never be decoded as a component VALUE.
fn x03_string_subtype(sub: u8) -> bool {
    matches!(sub, 0x68 | 0x6B | 0x6D | 0x6E | 0x6F | 0x71 | 0x73 | 0x78)
}

/// True when an x03 field is the component VALUE field (`m_Hdr1 == 0x0002`)
/// and its payload is one of the string subtypes. Kept pure so the EDA field
/// contract can be tested without a synthetic BRD.
fn is_component_value_field(hdr1: u16, sub: u8) -> bool {
    hdr1 == T03_HDR1_COMP_VALUE && x03_string_subtype(sub)
}

/// x1C PadType classification. SmtPin(2) and HoleB(10) are single-sided SMD
/// in official exportJson; every other observed code stays through-hole.
fn pad_type_from_code(code: u8) -> crate::model::PadType {
    if code == 2 || code == 10 {
        crate::model::PadType::Smd
    } else {
        crate::model::PadType::Th
    }
}

/// Build the drill envelope from already-scaled fields. Allegro stores
/// `(primary, secondary)`, so a slot's aspect is matched to the copper pad;
/// a zero drill size means no hole. Pure helper for board-free tests.
fn drill_from_scaled(
    has_slot: bool,
    slot_w: f64,
    slot_h: f64,
    drill_size: f64,
    pad_size: [f64; 2],
) -> Option<crate::model::Drill> {
    use crate::model::{Drill, DrillShape};
    if has_slot {
        let (mut w, mut h) = (slot_w, slot_h);
        if (pad_size[1] > pad_size[0]) != (h > w) {
            std::mem::swap(&mut w, &mut h);
        }
        Some(Drill {
            diameter: Some(nm(w.min(h))),
            shape: DrillShape::Oval,
            size: Some(nm2([w, h])),
        })
    } else if drill_size > 0.0 {
        Some(Drill {
            diameter: Some(nm(drill_size)),
            shape: DrillShape::Circle,
            size: Some(nm2([drill_size, 0.0])),
        })
    } else {
        None
    }
}

/// Thermal-relief gap = (anti-pad width - copper width) / 2, only when a
/// relief figure exists and the anti-pad is wider than the copper.
fn thermal_gap_from(
    anti_pad_size: Option<[f64; 2]>,
    copper_width: f64,
    therm_code: u16,
) -> Option<crate::format::Nm> {
    if therm_code == 0 {
        return None;
    }
    anti_pad_size.and_then(|[w, _]| {
        let gap = (w - copper_width) / 2.0;
        (gap > 0.0).then(|| nm(gap))
    })
}

/// Midpoint of an x32 pad bbox, in raw BRD coordinates. The caller converts
/// to IR units; truncation to i32 is intentionally preserved from the original
/// field reader so golden coordinates stay byte-identical.
fn pad_bbox_center(bx0: i32, by0: i32, bx1: i32, by1: i32) -> (f64, f64) {
    (
        (bx0 as f64 + bx1 as f64) / 2.0,
        (by0 as f64 + by1 as f64) / 2.0,
    )
}

/// F/B layer letter for a placed instance. BRD layer 1 is the back side.
fn pad_side_layer(layer: u8) -> &'static str {
    if layer == 1 {
        "B"
    } else {
        "F"
    }
}

impl<'a> FieldReader<'a> {
    /// Read every x32 pin of one placed x2D instance. Padstack definitions are
    /// shared per x1C key so a large component parses each padstack once.
    pub(super) fn collect_instance_pads(
        &self,
        o2d: usize,
        layer: u8,
        padstacks: &mut Vec<Padstack>,
        padstack_id: &mut HashMap<u32, String>,
        default_padstack_id: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Vec<Pad> {
        let mut pads: Vec<Pad> = Vec::new();
        let pad_head = self.u32(o2d + self.offs.t2d_firstpad);
        let pin_keys = self.walk_list(pad_head, self.offs.t32_next, 0x32);
        for &k32 in &pin_keys {
            let o32 = match self.off(k32) {
                Some(v) => v,
                None => continue,
            };
            let ptr5 = self.u32(o32 + self.offs.t32_ptr5);
            let ptr1 = self.u32(o32 + self.offs.t32_ptr1);
            let mut pin_num = String::new();
            // Pad center is the MIDPOINT of the x32 bbox. x32.coords
            // holds (x0,y0,x1,y1) of the actual placed pad; the old code
            // took coords[0..1] (the top-left corner). Verified against
            // official exportJson on C28/C76/U40 (including 90-rotated
            // symbols where symbol+x0D is wrong): midpoint matches all.
            let bx0 = self.i32(o32 + self.offs.t32_coords);
            let by0 = self.i32(o32 + self.offs.t32_coords + 4);
            let bx1 = self.i32(o32 + self.offs.t32_coords + 8);
            let by1 = self.i32(o32 + self.offs.t32_coords + 12);
            let (cx, cy) = pad_bbox_center(bx0, by0, bx1, by1);
            let pos = [self.x(cx as i32), self.y(cy as i32)];
            let mut rot_milli: u32 = 0;

            let padstack_ref = if let Some(od) = self.typed_off(ptr5, 0x0D) {
                let sref = self.u32(od + self.offs.x0d_strptr);
                pin_num = self.string(sref).unwrap_or("").to_owned();
                rot_milli = self.u32(od + self.offs.x0d_rot);
                let pad_ptr = self.u32(od + self.offs.x0d_padptr);
                if let Some(o1c) = self.typed_off(pad_ptr, 0x1C) {
                    match padstack_id.get(&pad_ptr) {
                        Some(id) => id.clone(),
                        None => {
                            let ps = self.parse_padstack(o1c, pad_ptr, &mut *diagnostics);
                            let id = ps.id.clone();
                            padstacks.push(ps);
                            padstack_id.insert(pad_ptr, id.clone());
                            id
                        }
                    }
                } else {
                    default_padstack_id.to_owned()
                }
            } else {
                default_padstack_id.to_owned()
            };

            let net = self.net_via_x04(ptr1);
            let is_pin1 = pin_num == "1";
            let pad = Pad {
                number: pin_num,
                pos: nm2(pos),
                // Native BRD pad angle (+φ); the absolute-angle projection
                // consumes this directly. See mapper::absolute_pad_angle.
                rotation_deg: rot_milli as f64 / 1000.0,
                layers: vec![pad_side_layer(layer).to_owned()],
                is_pin1,
                net,
                padstack: padstack_ref,
            };
            pads.push(pad);
        }
        pads
    }

    /// Resolve one canonical footprint boundary: real PLACE_BOUND, placed-pad
    /// envelope, then x2B symbol bounds for padless footprints.
    pub(super) fn select_footprint_bbox(
        &self,
        os: usize,
        place_bound: Option<&Vec<BoundElem>>,
        center: [f64; 2],
        rotation_deg: f64,
        pads: &[Pad],
        padstacks: &[Padstack],
    ) -> (BboxInput, BboxSource) {
        let (bbox, bbox_source) = match place_bound {
            Some(geom) => (
                Self::local_bound(geom, center, rotation_deg),
                BboxSource::PlaceBound,
            ),
            None => self
                .pad_envelope_bbox(pads, padstacks, center, rotation_deg)
                .map(|b| (b, BboxSource::PadEnvelope))
                .unwrap_or_else(|| {
                    (
                        BboxInput {
                            min: nm2([
                                self.x(self.i32(os + self.offs.t2b_coords)),
                                self.y(self.i32(os + self.offs.t2b_coords + 4)),
                            ]),
                            max: nm2([
                                self.x(self.i32(os + self.offs.t2b_coords + 8)),
                                self.y(self.i32(os + self.offs.t2b_coords + 12)),
                            ]),
                        },
                        BboxSource::SymbolBounds,
                    )
                }),
        };
        (bbox, bbox_source)
    }

    /// Read a t13 padstack-component slot's (figure code, width, height) with
    /// the shared bounds guard. Returns (0, 0, 0) when the slot runs past the
    /// buffer.
    pub(super) fn read_t13(&self, po: usize) -> (u16, i32, i32) {
        if po + self.offs.t13_h + 4 <= self.buf.len() {
            (
                self.u16(po + self.offs.t13_t),
                self.i32(po + self.offs.t13_w),
                self.i32(po + self.offs.t13_h),
            )
        } else {
            (0, 0, 0)
        }
    }

    /// Figure codes from OpenAllegroParser `Figure.hpp:16-36` (the authoritative
    /// Cadence padstack figure enum). The old heuristic (5→circle, 6→oval,
    /// 11→roundrect, 23→octagon) was shifted by one and rendered C28's RECTANGLE
    /// (code 6) as a rounded oval. These are the *binary* figure codes; the
    /// KiCad-spec figure codes are a different layer and are not reused here.
    pub(super) fn figure_shape(code: u16) -> crate::model::PadShape {
        use crate::model::PadShape;
        match code {
            2 => PadShape::Circle,       // CIRCLE
            3 => PadShape::Octagon,      // OCTAGON
            5 => PadShape::Rect,         // SQUARE
            6 => PadShape::Rect,         // RECTANGLE  (C28 — the rounded-pad bug)
            11 | 12 => PadShape::Oval,   // OBLONG X / Y
            22 | 23 => PadShape::Custom, // SHAPE_SYMBOL / FLASH (real outline)
            27 => PadShape::Roundrect,   // ROUNDED_RECTANGLE
            28 => PadShape::Chamfrect,   // CHAMFERED_RECTANGLE
            30 => PadShape::Custom,      // NSIDED_POLYGON
            _ => PadShape::Rect,
        }
    }

    /// Local pad figure path in the same units as the IR. exportJson emits a
    /// `figureToSvgPath()` for square/rect/octagon/oblong figures; rectangle
    /// and oblong paths follow directly from the structural pad size, so no
    /// shape heuristic or sample-specific template is involved.
    pub(super) fn pad_svgpath(&self, code: u16, raw_w: i32, raw_h: i32) -> Option<String> {
        if raw_w <= 0 || raw_h <= 0 {
            return None;
        }
        let (w, h) = (self.len(raw_w), self.len(raw_h));
        let (hx, hy) = (w / 2.0, h / 2.0);
        let n = fmt_nm;
        match code {
            3 | 5 | 6 => Some(format!(
                "M {n0} {n1} L {n2} {n1} L {n2} {n3} L {n0} {n3} L {n0} {n1} Z",
                n0 = n(hx),
                n1 = n(-hy),
                n2 = n(-hx),
                n3 = n(hy),
            )),
            // Oblong `size` is the full envelope; the straight segment runs
            // between arc centres, so its half-length is (w-h)/2 (official
            // figureToSvgPath geometry), not w/2.
            11 | 12 if w >= h => Some(format!(
                "M {n0} {n1} L {n2} {n1} A {r} {r} 0 0 0 {n2} {n3} L {n0} {n3} A {r} {r} 0 0 0 {n0} {n1} Z",
                n0 = n((w - h) / 2.0),
                n1 = n(-h / 2.0),
                n2 = n((h - w) / 2.0),
                n3 = n(h / 2.0),
                r = n(h / 2.0),
            )),
            11 | 12 => Some(format!(
                "M {n0} {n1} L {n0} {n2} A {r} {r} 0 0 0 {n3} {n2} L {n3} {n1} A {r} {r} 0 0 0 {n0} {n1} Z",
                n0 = n(w / 2.0),
                n1 = n((h - w) / 2.0),
                n2 = n((w - h) / 2.0),
                n3 = n(-w / 2.0),
                r = n(w / 2.0),
            )),
            _ => None,
        }
    }

    /// Recover a custom pad outline from the BRD object table (pure BRD, no
    /// external `.pad`/`.ssm` and no official exportJson).
    ///
    /// A figure-22/23/30 (SHAPE_SYMBOL/FLASH/NSIDED) PAD slot has no vertices
    /// inline: its slot `@36` (one `t13_size` past the slot start) is a key to
    /// an `x28` shape object whose `first_segment_ptr` chain holds the real
    /// outline. We verified on two boards that (a) the linked x28 bbox matches
    /// the PAD slot w/h, and (b) its vertices are stored relative to the pad
    /// centre (bbox centre == 0), so the shared zone-segment walker can emit a
    /// local svgpath directly. If either the link or the bbox is wrong, return
    /// `None` so the caller keeps the size-faithful rect fallback.
    pub(super) fn custom_pad_svgpath(
        &self,
        o1c: usize,
        code: u16,
        raw_w: i32,
        raw_h: i32,
    ) -> Option<String> {
        if !matches!(code, 22 | 23 | 30) || raw_w <= 0 || raw_h <= 0 {
            return None;
        }
        let po = o1c
            + self.offs.t1c_fixed
            + (self.offs.t1c_fixed_components + T1C_PAD_COMPONENT) * self.offs.t13_size;
        let shape_key = self.u32(po + self.offs.t13_size);
        let (sty, so) = *self.table.objects.get(&shape_key)?;
        if sty != 0x28 {
            return None;
        }
        // bbox guard: x28 coords are the four i32 corners at `t28_coords`.
        let bx0 = self.i32(so + self.offs.t28_coords);
        let by0 = self.i32(so + self.offs.t28_coords + 4);
        let bx1 = self.i32(so + self.offs.t28_coords + 8);
        let by1 = self.i32(so + self.offs.t28_coords + 12);
        let (bw, bh) = ((bx1 - bx0).unsigned_abs(), (by1 - by0).unsigned_abs());
        let (w, h) = (raw_w.unsigned_abs(), raw_h.unsigned_abs());
        // Tolerate 1 raw unit (rounding in the stored bbox) and either axis order.
        let near = |a: u32, b: u32| a.abs_diff(b) <= 1;
        if !((near(bw, w) && near(bh, h)) || (near(bw, h) && near(bh, w))) {
            return None;
        }
        let firstseg = self.u32(so + self.offs.t28_firstseg);
        let mut stats = (0usize, 0usize);
        self.walk_zone_segments(firstseg, &mut stats)
    }

    /// x1C header classification: pad type and plating evidence. Kept as a
    /// separate read so the per-pad caller never re-decodes the flags byte.
    fn padstack_type(&self, o1c: usize) -> (crate::model::PadType, bool) {
        let pinfo = u8_at(&self.buf, o1c + self.offs.t1c_padinfo);
        // V17x x1C flags byte at +30: FLAG_PLATED (0x20) marks a plated hole.
        // Kept as BoardIR evidence only; mount classification (DIP vs SMT)
        // consumes it, while the IBOM pad mapping stays pad_type-driven.
        let flags = u8_at(&self.buf, o1c + self.offs.t1c_flags);
        // x1C PadType (types.h): 0=ThroughVia, 1=Via, 2=SmtPin, 4=Slot,
        // 8=HoleA, 10=HoleB. Official exportJson treats both SmtPin(2) and
        // HoleB(10) as single-sided SMD pads -- verified on C1/L1/C181/C192/
        // U26 (type=10, official smd, no back copy). ThroughVia/Via/Slot
        // (0/1/4) stay through: C193/C2/J2/U40 all expand to F-th + B-smd.
        (
            pad_type_from_code(pinfo & 0x0F),
            flags & T1C_FLAG_PLATED != 0,
        )
    }

    /// PAD slot (first copper layer, component slot 2) figure and size.
    /// KiCad's importer defines 21 fixed technical slots followed by four
    /// slots per copper layer; the old "smallest positive area" heuristic
    /// picked solder-mask/antipad parts (C193: 1.5 mm instead of official
    /// 1.6 mm), so the figure now comes from that fixed slot only.
    /// Mounting holes store a zero-sized copper pad there; keep the zero
    /// faithfully rather than substituting a default square.
    fn padstack_figure(&self, o1c: usize) -> (u16, i32, i32, crate::model::PadShape, (f64, f64)) {
        let po = o1c
            + self.offs.t1c_fixed
            + (self.offs.t1c_fixed_components + T1C_PAD_COMPONENT) * self.offs.t13_size;
        let (code, raw_w, raw_h) = self.read_t13(po);
        let shape = Self::figure_shape(code);
        let size = if raw_w > 0 && raw_h > 0 {
            (self.len(raw_w), self.len(raw_h))
        } else {
            (0.0, 0.0)
        };
        (code, raw_w, raw_h, shape, size)
    }

    /// Drill envelope from V17x header fields (not t13 x2/x3), with the
    /// through-hole-without-slot fallback. The fallback deliberately skips
    /// zero-sized NPTH pads: official exportJson emits 0×0 copper there too.
    fn padstack_drill(
        &self,
        o1c: usize,
        key: u32,
        pad_type: crate::model::PadType,
        size: (f64, f64),
        diags: &mut Vec<crate::ir::Diagnostic>,
    ) -> Option<crate::model::Drill> {
        let slot_y = self.u32(o1c + self.offs.t1c_sloty);
        // KiCad: Allegro stores (primary, secondary), not (X, Y). The pure
        // helper matches the drill aspect ratio to the copper pad aspect.
        let mut drill = drill_from_scaled(
            slot_y > 0,
            self.len(self.u32(o1c + self.offs.t1c_slotx) as i32),
            self.len(slot_y as i32),
            self.len(self.u32(o1c + self.offs.t1c_drillsize) as i32),
            size.into(),
        );
        if pad_type == crate::model::PadType::Th && drill.is_none() && size.0 > 0.0 && size.1 > 0.0
        {
            let d = size.0.min(size.1) * 0.5;
            drill = Some(crate::model::Drill {
                diameter: Some(nm(d)),
                shape: crate::model::DrillShape::Circle,
                size: Some(nm2([d, 0.0])),
            });
            diags.push(crate::ir::Diagnostic {
                severity: "warning".to_owned(),
                code: "W-X1C-DRILL-MISSING".to_owned(),
                message: format!(
                    "padstack ps_{key} is through-hole but x1C has no drill; \
                     emitting a degenerate circle"
                ),
            });
        }
        drill
    }

    /// Anti-pad (slot 0) and thermal-relief (slot 1) of the first copper
    /// layer's 4-slot group. Both are meaningful for through-hole padstacks:
    /// the anti-pad is the larger keep-out envelope, the thermal relief is a
    /// spoke/cross whose gap equals the anti-pad-to-pad clearance.
    fn padstack_thermal(
        &self,
        o1c: usize,
        copper_width: f64,
    ) -> (Option<[crate::format::Nm; 2]>, Option<crate::format::Nm>) {
        let anti_po = o1c
            + self.offs.t1c_fixed
            + (self.offs.t1c_fixed_components + T1C_ANTIPAD_COMPONENT) * self.offs.t13_size;
        let (anti_code, anti_w, anti_h) = self.read_t13(anti_po);
        let therm_po = anti_po + T1C_THERMAL_COMPONENT * self.offs.t13_size;
        let (therm_code, _, _) = self.read_t13(therm_po);
        let anti_raw = if anti_code != 0 && anti_w > 0 && anti_h > 0 {
            Some([self.len(anti_w), self.len(anti_h)])
        } else {
            None
        };
        // Thermal gap = (anti_pad_w - pad_w) / 2 (KiCad allegro_builder.cpp:2803).
        (
            anti_raw.map(nm2),
            thermal_gap_from(anti_raw, copper_width, therm_code),
        )
    }

    /// Read the x1C padstack definition into a first-class [`Padstack`] (schema
    /// v3). Consolidates the pad figure, drill envelope and pad type (th/smd)
    /// so the per-pad loop only references it instead of re-parsing the same
    /// x1C for every pad that shares it.
    pub(super) fn parse_padstack(
        &self,
        o1c: usize,
        key: u32,
        diags: &mut Vec<crate::ir::Diagnostic>,
    ) -> crate::model::Padstack {
        let (pad_type, plated) = self.padstack_type(o1c);
        let (code, raw_w, raw_h, shape, size) = self.padstack_figure(o1c);
        let drill = self.padstack_drill(o1c, key, pad_type, size, diags);
        // Standard figures come from the structural pad size; custom figures
        // (22/23/30) carry no inline vertices, so recover the real outline from
        // the linked x28 segment chain in the BRD object table. Failure keeps
        // `None` and the mapper's rect fallback stays in force.
        let svgpath = self
            .pad_svgpath(code, raw_w, raw_h)
            .or_else(|| self.custom_pad_svgpath(o1c, code, raw_w, raw_h));
        let (anti_pad_size, thermal_gap) = self.padstack_thermal(o1c, size.0);

        crate::model::Padstack {
            id: format!("ps_{}", key),
            shape,
            size: nm2([size.0, size.1]),
            pad_type,
            plated,
            drill,
            svgpath,
            anti_pad_size,
            thermal_gap,
        }
    }

    /// refdes of an x2D instance: x2D.inst_ref -> x07.refdes_string_ref -> string.
    pub(super) fn refdes(&self, k2d: u32) -> Option<String> {
        if !self.is_type(k2d, 0x2D) {
            return None;
        }
        let o2d = self.off(k2d)?;
        let inst_ref = self.u32(o2d + self.offs.t2d_instref);
        if !self.is_type(inst_ref, 0x07) {
            return None;
        }
        let o07 = self.off(inst_ref)?;
        let sref = self.u32(o07 + self.offs.t07_refstr);
        self.string(sref).map(|s| s.to_owned())
    }

    /// Official exportJson `components[].val` is the x03 field whose `m_Hdr1`
    /// is 0x0002 on the x06 component definition. x06 reaches every member
    /// instance through its x07 chain, so no refdes/character heuristic is
    /// needed to associate a VALUE with a placed component.
    pub(super) fn component_values(&self) -> HashMap<String, String> {
        let mut x06_keys: Vec<u32> = self
            .table
            .objects
            .iter()
            .filter_map(|(&k, &(t, _))| (t == 0x06).then_some(k))
            .collect();
        x06_keys.sort_unstable();

        let mut values = HashMap::new();
        for k06 in x06_keys {
            let Some(o06) = self.off(k06) else { continue };
            let mut k = self.u32(o06 + self.offs.t06_fields);
            let mut seen = HashSet::new();
            let mut value = None;
            while k != 0 && seen.insert(k) {
                let Some(o) = self.typed_off(k, 0x03) else {
                    break;
                };
                let hdr1 = self.u16(o + self.offs.t03_hdr1);
                let sub = u8_at(&self.buf, o + self.offs.t03_subtype);
                let size = self.u16(o + self.offs.t03_size) as usize;
                if is_component_value_field(hdr1, sub) {
                    value = Some(self.fixed_text(o + self.offs.t03_substruct, size));
                }
                k = self.u32(o + self.offs.t03_next);
            }
            let Some(value) = value else { continue };

            let mut k07 = self.u32(o06 + self.offs.t06_firstinst);
            let mut seen07 = HashSet::new();
            while k07 != 0 && seen07.insert(k07) {
                let Some(o07) = self.typed_off(k07, 0x07) else {
                    break;
                };
                if let Some(refdes) = self.string(self.u32(o07 + self.offs.t07_refstr)) {
                    values.insert(refdes.to_owned(), value.clone());
                }
                k07 = self.u32(o07 + self.offs.t07_next);
            }
        }
        values
    }

    pub(super) fn component_side(layer: u8) -> &'static str {
        if layer == 1 {
            "Back"
        } else {
            "Front"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        drill_from_scaled, is_component_value_field, pad_bbox_center, pad_side_layer,
        pad_type_from_code, thermal_gap_from,
    };
    use crate::format::Nm;
    use crate::model::{DrillShape, PadType};

    #[test]
    fn pad_bbox_center_uses_midpoint_without_rounding() {
        assert_eq!(pad_bbox_center(10, 20, 30, 40), (20.0, 30.0));
        assert_eq!(pad_bbox_center(-5, -7, 5, 7), (0.0, 0.0));
        // Odd spans stay half-unit; the caller truncates once to i32, as before.
        assert_eq!(pad_bbox_center(0, 0, 3, 9), (1.5, 4.5));
    }

    #[test]
    fn pad_side_layer_maps_back_only_from_layer_one() {
        assert_eq!(pad_side_layer(1), "B");
        assert_eq!(pad_side_layer(0), "F");
        assert_eq!(pad_side_layer(2), "F");
        assert_eq!(pad_side_layer(255), "F");
    }

    #[test]
    fn pad_type_codes_split_smd_from_through_hole() {
        assert_eq!(pad_type_from_code(2), PadType::Smd);
        assert_eq!(pad_type_from_code(10), PadType::Smd);
        assert_eq!(pad_type_from_code(0), PadType::Th);
        assert_eq!(pad_type_from_code(4), PadType::Th);
    }

    #[test]
    fn drill_envelope_matches_pad_aspect_or_falls_back_to_circle() {
        let oval = drill_from_scaled(true, 1.0, 2.0, 0.0, [1.0, 4.0]).unwrap();
        assert_eq!(oval.shape, DrillShape::Oval);
        assert_eq!(oval.size, Some([Nm::new(1), Nm::new(2)]));
        assert_eq!(oval.diameter, Some(Nm::new(1)));
        // Allegro stores (primary, secondary); a reversed slot is swapped.
        let swapped = drill_from_scaled(true, 2.0, 1.0, 0.0, [1.0, 4.0]).unwrap();
        assert_eq!(swapped.size, Some([Nm::new(1), Nm::new(2)]));

        let round = drill_from_scaled(false, 0.0, 0.0, 0.8, [1.0, 1.0]).unwrap();
        assert_eq!(round.shape, DrillShape::Circle);
        assert_eq!(round.size, Some([Nm::new(1), Nm::ZERO]));
        assert!(drill_from_scaled(false, 0.0, 0.0, 0.0, [1.0, 1.0]).is_none());
    }

    #[test]
    fn component_value_field_requires_both_header_and_string_subtype() {
        // All eight x03 string subtypes are valid VALUE payloads; the other
        // observed x03 subtypes and non-VALUE headers must be rejected.
        for sub in [0x68, 0x6B, 0x6D, 0x6E, 0x6F, 0x71, 0x73, 0x78] {
            assert!(is_component_value_field(0x0002, sub), "subtype {sub:#x}");
            assert!(!is_component_value_field(0x0000, sub), "subtype {sub:#x}");
        }
        for sub in [0x00, 0x01, 0x02, 0x64, 0x67, 0x7A, 0xFF] {
            assert!(!is_component_value_field(0x0002, sub), "subtype {sub:#x}");
        }
    }

    #[test]
    fn thermal_gap_needs_relief_and_wider_anti_pad() {
        assert_eq!(
            thermal_gap_from(Some([4.0, 4.0]), 1.0, 22),
            Some(Nm::new(2))
        );
        assert_eq!(thermal_gap_from(Some([4.0, 4.0]), 1.0, 0), None);
        assert_eq!(thermal_gap_from(None, 1.0, 22), None);
        assert_eq!(thermal_gap_from(Some([1.0, 1.0]), 1.0, 22), None);
    }
}
