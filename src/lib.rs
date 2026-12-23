//! A paternity test for code.
//!
//! The engine does no I/O. Callers hand it the bytes of two projects and get a report back.

pub mod args;
pub mod calibration;
pub mod compare;
pub mod excerpt;
pub mod json;
pub mod lang;
pub mod lex;
pub mod markdown;
pub mod marks;
pub mod number;
pub mod origin;
pub mod phrase;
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
pub mod words;
