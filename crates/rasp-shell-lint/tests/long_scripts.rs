#![expect(clippy::unwrap_used, reason = "tests stop at the first failure")]

use rasp_shell_lint::{Files, Settings, Unread, check};

struct NoFiles;

impl Files for NoFiles {
    fn read(&self, _path: &str, _external: bool) -> Result<String, Unread> {
        Err(Unread::NotGiven)
    }
}

const TIMES: usize = 4000;

fn found(code: u16, before: &str, line: &dyn Fn(usize) -> String, after: &str) -> usize {
    let mut script = format!("#!/bin/bash\n{before}");
    script.extend((0..TIMES).map(line));
    script.push_str(after);
    let report = check("long.sh", &script, &Settings::default(), &NoFiles).unwrap();
    assert!(report.followed_flow, "{before}{}", line(0));
    let findings = report.findings.iter();
    findings.filter(|finding| finding.code == code).count()
}

#[test]
fn a_script_of_many_lines_is_checked_in_a_time_that_fits_its_length() {
    let function = |at| format!("f{at}() {{ echo \"$1\"; }}\nf{at}\n");
    assert_eq!(found(2120, "", &function, ""), TIMES);
    let branch = |at| format!("a{at}) b=1 ;;\n");
    let start = "case \"$1\" in\n";
    assert_eq!(found(2221, start, &branch, "a7) b=2 ;;\nesac\n"), 1);
    let comment = |at| format!("# shellcheck disable=SC2154\necho $a{at}\n");
    assert_eq!(found(2086, "", &comment, ""), TIMES);
    let name = |at| format!("a{at}=1 ");
    assert_eq!(found(2318, "declare ", &name, "b=\"$a5\"\n"), 1);
    let source = |_| "while read -r a; do echo \"$a\"; done < x\n".to_owned();
    assert_eq!(found(2094, "", &source, "sort x > x\n"), 2);
    let end = |_| "exit 1\n".to_owned();
    assert_eq!(found(2317, "", &end, ""), TIMES - 1);
}
