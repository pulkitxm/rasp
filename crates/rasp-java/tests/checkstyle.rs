use std::collections::BTreeSet;
use std::path::Path;

use rasp_java::lint::checkstyle;

#[test]
fn findings_are_those_of_the_official_tool() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/checkstyle");
    let mut files = 0;
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir(folder).expect("the folder of the cases") {
        let path = entry.expect("a case").path();
        if path.extension().is_none_or(|extension| extension != "java") {
            continue;
        }
        files += 1;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name");
        let source = std::fs::read_to_string(&path).expect("the source of the case");
        let expected = std::fs::read_to_string(path.with_extension("txt")).expect("the findings");
        let expected: BTreeSet<String> = expected.lines().map(str::to_owned).collect();
        let found: BTreeSet<String> = checkstyle::check(&format!("cases/{name}"), &source)
            .expect("the case parses")
            .iter()
            .map(|found| {
                format!(
                    "{} {} {}",
                    found.line,
                    found.column.unwrap_or(0),
                    found.rule
                )
            })
            .collect();
        wrong.extend(
            expected
                .difference(&found)
                .map(|line| format!("{name}: missing {line}")),
        );
        wrong.extend(
            found
                .difference(&expected)
                .map(|line| format!("{name}: extra {line}")),
        );
    }
    assert!(files > 15, "only {files} cases");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
