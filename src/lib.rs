//! A paternity test for code.
//!
//! The engine does no I/O. Callers hand it the bytes of two projects and get a report back.

/// Ends every report.
pub const DISCLAIMER: &str = "This measures similarity. It can't tell who read what, and it isn't legal advice.";
/// Stands at the start of every report, so that a report is recognised.
pub const MADE_WITH: &str = concat!("Made with paternity ", env!("CARGO_PKG_VERSION"));

pub mod args;
pub mod calibration;
pub mod compare;
pub mod excerpt;
pub mod history;
pub mod html;
pub mod json;
pub mod lang;
pub mod left_out;
pub mod lex;
pub mod lineup;
pub mod markdown;
pub mod marks;
pub mod number;
pub mod origin;
pub mod phrase;
pub mod picture;
pub mod project;
pub mod rarity;
pub mod report;
pub mod roles;
pub mod score;
pub mod segment;
pub mod session;
pub mod shape;
pub mod source;
pub mod term;
pub mod versions;
pub mod words;
