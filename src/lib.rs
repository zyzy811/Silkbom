// Silkbom: BoardIR faithful core, IBOM v1 projection, Allegro BRD parser.
// GPL-3.0-only. Part of the Silkbom project.
// BoardIR v1 retired; only semantic version 1.0.0 is accepted.
// Archived mapper/config live outside the build root; no legacy source under src/.

pub mod artifact;
pub mod brd_version;
pub mod byte_reader;
pub(crate) mod diagnostics;
pub mod error;
pub mod field_reader;
pub mod format;
pub(crate) mod geometry;
pub mod hash;
pub mod html;
pub mod ibom;
pub mod ir;
pub mod layer_semantics;
pub mod log_level;
pub mod manifest;
pub mod mapper;
pub mod model;
pub mod pipeline;
pub mod probe;
pub mod scanner;
pub mod schema_version;
pub mod stroke_font;
pub mod version;
