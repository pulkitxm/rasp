use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::Source;
use super::{Import, imports, utf16_order};
use crate::lint::checkstyle::tree::Kind;
use std::cmp::Ordering;
use std::collections::HashSet;

pub(super) fn build(_: &mut Options<'_>) -> Check {
    Box::new(|_, _| {})
}
