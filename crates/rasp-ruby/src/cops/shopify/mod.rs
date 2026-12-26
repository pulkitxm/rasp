mod no_return_in_memoization;
mod proc_case_when;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[&no_return_in_memoization::COP, &proc_case_when::COP];
