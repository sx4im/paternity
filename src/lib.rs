//! A paternity test for code.
//!
//! The engine does no I/O. Callers hand it the bytes of two projects and get a report back.

pub mod compare;
pub mod lang;
pub mod lex;
pub mod marks;
pub mod number;
pub mod phrase;
pub mod project;
pub mod roles;
pub mod segment;
pub mod shape;
pub mod words;
