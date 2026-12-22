/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod antlr;
mod assign;
mod ast;
mod build;
mod catalog;
mod checker;
mod compile;
pub(super) mod globals;
mod grammar;
mod library;
mod literals;
mod parse;
mod scope;
mod signatures;
mod time;
mod token;
mod tree;
mod types;
mod unescape;

pub(super) use compile::Engine;
pub(super) use scope::Provider;
pub(super) use types::{Kind, Type};
