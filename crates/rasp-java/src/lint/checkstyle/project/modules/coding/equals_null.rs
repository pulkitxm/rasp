use std::collections::HashMap;
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::unwrapped;

pub(super) fn equals_avoid_null(_: &mut Options<'_>) -> Check {
    Box::new(|_, _| {})
}
