#![allow(clippy::unwrap_used)]

use rasp_cfamily::budget::Limits;
use rasp_cfamily::safe::format;
use std::fmt::Write as _;
use std::path::Path;

#[test]
fn a_table_of_macro_calls_needs_little_memory_for_each_call() {
    let mut code = String::from("const point table[] = {\n S(1, 2, 3)\n");
    for row in 0_u32..1000 {
        let words: Vec<String> = (1..=16)
            .map(|word| format!("{:08x}", row.wrapping_add(word).wrapping_mul(0x9E37_79B1)))
            .collect();
        writeln!(code, ",S({})", words.join(",")).unwrap();
    }
    code.push_str("};\n");
    let limits = Limits {
        memory: Some(82),
        ..Limits::default()
    };
    let result = format(Path::new("table.c"), &code, limits);
    assert!(result.is_ok(), "{result:?}");
}
