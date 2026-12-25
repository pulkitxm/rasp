mod department_name;

use crate::cop::CopDef;

pub static COPS: &[&CopDef] = &[&department_name::COP];
