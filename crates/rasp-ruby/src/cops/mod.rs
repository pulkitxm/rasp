mod layout;
mod names;
mod shared;

use crate::cop::CopDef;
use crate::directive::Registry;

#[derive(Clone, Copy, Debug)]
pub struct AllCops;

impl Registry for AllCops {
    fn names(&self) -> &[&'static str] {
        names::NAMES
    }
}

pub fn ported() -> impl Iterator<Item = &'static CopDef> {
    layout::COPS.iter().copied().filter(|cop| cop.ported)
}
