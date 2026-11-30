//! Allegro 17.2 layer semantics: the missing first-class dimension.
//!
//! The old parser grouped x30 text graphics by a *single* hardcoded byte
//! (`layer`), which is only the **subclass** code. It silently mixed REF DES
//! (real component designators) with DEVICE TYPE / MANUFACTURING (part-number
//! strings) and PIN_NUMBER (pin labels) into one "silkscreen" bucket, so the
//! IBOM viewer painted model numbers onto the board. It also mapped F/B
//! backwards (see `subclass_face`).
//!
//! Allegro identifies a graphic by three independent dimensions:
//!   - `class`    (x30.subtype)  : REF DES / DEVICE TYPE / MANUFACTURING / ...
//!   - `subclass` (x30.layer)    : SILKSCREEN_TOP / ASSEMBLY_BOTTOM / ...
//!   - `face`     (derived from the subclass name's _TOP/_BOTTOM suffix)
//!
//! The numeric codes below are established from `extracta` ASCII output on
//! several independent 17.2 boards where extracta emits the *text*
//! CLASS/SUBCLASS alongside the same graphic. See
//! docs/ALLEGRO_SKILL_REFERENCE.md §13.

/// x30.subtype -> Allegro class text. Stable across all four 17.2 samples.
pub fn class_name(subtype: u8) -> &'static str {
    match subtype {
        13 => "REF DES",
        3 => "DEVICE TYPE",
        2 => "COMPONENT VALUE",
        7 => "MANUFACTURING",
        9 => "PACKAGE GEOMETRY",
        4 => "DRAWING FORMAT",
        1 => "BOARD GEOMETRY",
        // Component metadata classes: TOLERANCE / USER PART NUMBER are
        // assembly-layer properties of a footprint (e.g. `TOL`, `PART#`,
        // `SPC`/`SPS`/`TSLKC`/`BSLKC`), never design labels. Established from
        // extracta ASCII class text on the primary 17.2 sample; they stay
        // unprojected by design (see pitfalls.md §58).
        16 => "TOLERANCE",
        17 => "USER PART NUMBER",
        _ => "UNKNOWN",
    }
}

/// x30.layer (subclass code) -> Allegro subclass text + face.
/// Face comes from the subclass name, never guessed from text content.
pub fn subclass_info(layer: u8) -> (&'static str, &'static str) {
    match layer {
        251 => ("SILKSCREEN_TOP", "F"),
        247 => ("SILKSCREEN_TOP", "F"), // alt subclass code seen on other boards
        250 => ("SILKSCREEN_BOTTOM", "B"),
        246 => ("SILKSCREEN_BOTTOM", "B"),
        253 => ("ASSEMBLY_TOP", "F"),
        252 => ("ASSEMBLY_BOTTOM", "B"),
        244 => ("AUTOSILK_TOP", "F"),
        243 => ("AUTOSILK_BOTTOM", "B"),
        249 => ("PIN_NUMBER", ""), // pin labels: class decides, no face
        234 => ("OUTLINE", ""),
        _ => ("UNKNOWN", ""),
    }
}

/// REF DES (class 13) subclasses that carry *real designators* but are not
/// painted on the IBOM canvas by design. `subclass_info()` still reports them
/// as UNKNOWN because the binary codes are class-dependent; extracta ASCII on
/// two 17.2 boards fixes the mapping with 100% unique-text overlap:
///
/// - 0xF8 = DISPLAY_BOTTOM, 0xF9 = DISPLAY_TOP (fmc_tlu_v1f_30)
/// - 0x00 = HIDDEN_SILK_TOP, 0x01 = HIDDEN_SILK_BTM,
///   0x02 = HIDDEN_SILK_BOTTOM (lay_31407_c1)
///
/// DISPLAY layers are on-screen designator copies (the same ref appears on
/// SILKSCREEN_TOP at a different position); HIDDEN_SILK layers are suppressed
/// silkscreen. Neither belongs on the rendered board, so they stay info-level
/// in the IR instead of a delivery-path warning that calls them "unknown".
pub fn refdes_nonprojected_subclass(layer: u8) -> Option<&'static str> {
    match layer {
        0xF8 => Some("DISPLAY_BOTTOM"),
        0xF9 => Some("DISPLAY_TOP"),
        0x00 => Some("HIDDEN_SILK_TOP"),
        0x01 => Some("HIDDEN_SILK_BTM"),
        0x02 => Some("HIDDEN_SILK_BOTTOM"),
        _ => None,
    }
}

/// Whether a graphic is a component designator that IBOM should paint as a
/// `ref:1` label on the board canvas. This is the layer-semantics decision
/// the old code tried to approximate with a refdes string whitelist (which
/// broke on every new project) — now it is a property of the BRD layer table.
pub fn is_refdes(subtype: u8) -> bool {
    subtype == 13
}

/// IBOM projection group (`F.Silkscreen` etc.) from class + subclass code.
/// Only REF DES / DEVICE TYPE on silkscreen/assembly subclasses are drawn;
/// manufacturing/pin-number text is intentionally not projected as silk.
pub fn projection_group(subtype: u8, layer: u8) -> Option<&'static str> {
    if !is_refdes(subtype) {
        return None;
    }
    match layer {
        251 | 247 => Some("F.Silkscreen"),
        250 | 246 => Some("B.Silkscreen"),
        253 => Some("F.Fabrication"),
        252 => Some("B.Fabrication"),
        _ => None,
    }
}

/// IBOM projection group for a graphic *stroke* (x14 line/arc) or *shape*
/// (x28 polygon) given its class + subclass code.
///
/// The subclass byte is **class-dependent** — the same numeric code means
/// different layers per class (KiCad `FORMAT.md` "Subclass Codes", cross-checked
/// against `extracta` and curated x28/x14 object tables):
///
/// - PACKAGE GEOMETRY (9): 247/246 = silkscreen top/bottom, 251/250 = place
///   bound top/bottom (a courtyard, NOT silk), 253/252 = assembly top/bottom.
/// - REF DES (13): 251/250 = silkscreen top/bottom, 253/252 = assembly.
///
/// Unlike [`projection_group`] (x30 text, which is only ever REF DES), a
/// stroke/shape carries no "is this a refdes" decision: every outline on a
/// silkscreen/assembly subclass is drawn. Place-bound (251/250 under class 9),
/// AUTOSILK (244) and PIN_NUMBER (249) stay out, matching the text projection.
///
/// The assembly subclass (253/252) is **class-dependent** too, exactly like
/// silkscreen: `ASSEMBLY_TOP/BOTTOM = 0xFD/0xFC` is only meaningful under
/// PACKAGE_GEOMETRY (9) and the text classes (REF_DES 13, COMPONENT_VALUE 2,
/// DEVICE_TYPE 3). The same numeric code is a *different* layer in every other
/// class — BOARD_GEOMETRY 253 = design outline, DRAWING_FORMAT 253 = drawing
/// sheet frame, MANUFACTURING 253 = photoplot outline. Mapping 253/252 to
/// fabrication unconditionally was painting the drawing frame and board-design
/// outline as assembly strokes on F.Fabrication).
pub fn graphic_group(subtype: u8, layer: u8) -> Option<&'static str> {
    match (subtype, layer) {
        (9, 253) | (13, 253) => Some("F.Fabrication"),
        (9, 252) | (13, 252) => Some("B.Fabrication"),
        (9, 247) => Some("F.Silkscreen"),
        (9, 246) => Some("B.Silkscreen"),
        (13, 251) => Some("F.Silkscreen"),
        (13, 250) => Some("B.Silkscreen"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refdes_is_class_13_not_a_string_guess() {
        assert!(is_refdes(13));
        assert!(!is_refdes(3)); // DEVICE TYPE -> model number
        assert!(!is_refdes(7)); // MANUFACTURING -> autosilk part number
        assert!(!is_refdes(9)); // PIN_NUMBER
    }

    #[test]
    fn face_comes_from_subclass_not_the_old_backwards_table() {
        // The hardcoded table said 251|253 -> B.Silkscreen; extracta proves
        // both are _TOP (front). Likewise 250|252 are _BOTTOM.
        assert_eq!(subclass_info(251).1, "F");
        assert_eq!(subclass_info(253).1, "F");
        assert_eq!(subclass_info(250).1, "B");
        assert_eq!(subclass_info(252).1, "B");
    }

    #[test]
    fn only_refdes_reaches_the_projection() {
        assert_eq!(projection_group(13, 251), Some("F.Silkscreen"));
        assert_eq!(projection_group(13, 250), Some("B.Silkscreen"));
        assert_eq!(projection_group(3, 251), None); // DEVICE TYPE on same layer
        assert_eq!(projection_group(7, 244), None); // autosilk model text
        assert_eq!(projection_group(9, 249), None); // pin numbers
    }

    #[test]
    fn class_names_match_extracta_text() {
        assert_eq!(class_name(13), "REF DES");
        assert_eq!(class_name(3), "DEVICE TYPE");
        assert_eq!(class_name(7), "MANUFACTURING");
        assert_eq!(class_name(9), "PACKAGE GEOMETRY");
        // Component metadata, verified against extracta ASCII class text.
        assert_eq!(class_name(16), "TOLERANCE");
        assert_eq!(class_name(17), "USER PART NUMBER");
    }

    #[test]
    fn refdes_display_and_hidden_silk_subclasses_are_known() {
        // extracta-verified on fmc_tlu_v1f_30 / lay_31407_c1, 100% unique-text
        // overlap; these are intentional non-projected designator layers.
        assert_eq!(refdes_nonprojected_subclass(0xF8), Some("DISPLAY_BOTTOM"));
        assert_eq!(refdes_nonprojected_subclass(0xF9), Some("DISPLAY_TOP"));
        assert_eq!(refdes_nonprojected_subclass(0x00), Some("HIDDEN_SILK_TOP"));
        assert_eq!(refdes_nonprojected_subclass(0x01), Some("HIDDEN_SILK_BTM"));
        assert_eq!(
            refdes_nonprojected_subclass(0x02),
            Some("HIDDEN_SILK_BOTTOM")
        );
        // 0xFB = SILKSCREEN_TOP is a projected layer, not in this table.
        assert_eq!(refdes_nonprojected_subclass(0xFB), None);
    }

    #[test]
    fn subclass_is_class_dependent() {
        // PACKAGE GEOMETRY silk uses 247/246; REF DES silk uses 251/250.
        assert_eq!(graphic_group(9, 247), Some("F.Silkscreen"));
        assert_eq!(graphic_group(9, 246), Some("B.Silkscreen"));
        assert_eq!(graphic_group(13, 251), Some("F.Silkscreen"));
        assert_eq!(graphic_group(13, 250), Some("B.Silkscreen"));
        // Place bound (251/250 under class 9) is a courtyard, NOT silk.
        assert_eq!(graphic_group(9, 251), None);
        assert_eq!(graphic_group(9, 250), None);
        // Assembly codes are universal.
        assert_eq!(graphic_group(9, 253), Some("F.Fabrication"));
        assert_eq!(graphic_group(9, 252), Some("B.Fabrication"));
        assert_eq!(graphic_group(13, 253), Some("F.Fabrication"));
        assert_eq!(graphic_group(13, 252), Some("B.Fabrication"));
        // Assembly subclass is class-dependent too: the same 253 means design
        // outline / drawing frame / photoplot outline in these classes, not
        // assembly, so they must NOT reach the fabrication projection.
        assert_eq!(graphic_group(1, 253), None); // BOARD_GEOMETRY design outline
        assert_eq!(graphic_group(4, 253), None); // DRAWING_FORMAT sheet frame
        assert_eq!(graphic_group(7, 253), None); // MANUFACTURING photoplot outline
    }
}
