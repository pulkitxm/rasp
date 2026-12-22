/*!
Derived from the Go runtime of ANTLR, changed and rewritten in Rust.
Copyright (c) 2012-2023 The ANTLR Project.
Licensed under the BSD 3-Clause License, see LICENSE-BSD-3-CLAUSE and NOTICE.
*/

mod atn;
mod closure;
mod configs;
mod contexts;
mod intervals;
mod predict;
mod recover;
mod table;

pub(super) use predict::Predictor;
pub(super) use recover::{Failure, Input, Recognizer, Stop, Syntax, Token};

pub(super) const EOF: i32 = -1;
const EPSILON: i32 = -2;
