use std::process::{Command, Output};

const ERB_VALUE: &str =
    "one:\n  fields:   <%= { indexed_by: :all, sorted_by: :newest }.to_json %>\n";
const ERB: &str = "production:\n<% if ENV[\"DATABASE_URL\"] %>\n  url:   <%= ENV[\"DATABASE_URL\"] %>\n<% else %>\n  database:   app\n<% end %>\n";

fn rasp(source: &str, args: &[&str]) -> (Output, String) {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("database.yml");
    std::fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache"])
        .args(args)
        .arg("database.yml")
        .current_dir(project.path())
        .output()
        .unwrap();
    (output, std::fs::read_to_string(&path).unwrap())
}

#[test]
fn yaml_that_erb_completes_stays_as_written() {
    for source in [ERB, ERB_VALUE] {
        for args in [[].as_slice(), &["--check"]] {
            let (output, text) = rasp(source, args);
            assert!(output.status.success(), "{args:?} {output:?}");
            assert_eq!(text, source, "{args:?}");
            let shown = String::from_utf8_lossy(&output.stderr);
            assert!(
                shown.contains("database.yml was left unformatted: it is no YAML before its <% %> tags run: Syntax error: "),
                "{args:?} {shown}"
            );
        }
    }
}

#[test]
fn yaml_with_erb_values_is_formatted() {
    let (output, text) = rasp("a:   <%= x %>\nb:    1\n", &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(text, "a: <%= x %>\nb: 1\n");
}

#[test]
fn broken_yaml_with_a_tag_only_in_a_comment_is_an_error() {
    for source in [
        "# <%= x %>\na: [1, 2\nb: x\n",
        "a: b # <% y %>\n c: d\n",
        "a: \"b\" # see <% %>\n c: d\n",
        "a: b\n c: d # <%\n",
    ] {
        for args in [[].as_slice(), &["--check"]] {
            let (output, text) = rasp(source, args);
            assert_eq!(output.status.code(), Some(2), "{args:?} {output:?}");
            assert_eq!(text, source);
        }
    }
}

#[test]
fn a_hash_in_a_string_starts_no_comment() {
    let source = "a: \"b # <%= x %>\"\n c: <%= y %>\n";
    let (output, text) = rasp(source, &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(text, source);
    assert!(String::from_utf8_lossy(&output.stderr).contains("left unformatted"));
}

#[test]
fn broken_yaml_without_erb_is_an_error() {
    let (output, text) = rasp("a: b\n c: d\n", &[]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(text, "a: b\n c: d\n");
}
