use std::collections::{BTreeMap, BTreeSet};
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::super::super::pattern::Pattern;
use super::super::super::source::Source;
use super::TYPES;

pub(super) fn hidden_field(_: &mut Options<'_>) -> Check {
    Box::new(|_, _| {})
}
