use std::path::Path;

use rasp_java::lint::checkstyle;

#[path = "support/counts.rs"]
mod counts;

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
        let found: Vec<String> = checkstyle::check(&format!("cases/{name}"), &source)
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
        let found = found.iter().map(String::as_str);
        wrong.extend(counts::differences(name, found, expected.lines()));
    }
    assert!(files > 15, "only {files} cases");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
