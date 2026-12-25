mod block_single_line_braces;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[&block_single_line_braces::COP];
