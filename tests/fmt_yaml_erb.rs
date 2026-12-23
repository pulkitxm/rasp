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
            let printed = String::from_utf8_lossy(&output.stderr).into_owned()
                + &String::from_utf8_lossy(&output.stdout);
            assert!(
                printed.contains("database.yml is completed by ERB, so it was left unformatted"),
                "{printed}"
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
fn broken_yaml_without_erb_is_an_error() {
    let (output, text) = rasp("a: b\n c: d\n", &[]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(text, "a: b\n c: d\n");
}

#[test]
fn templates_with_generated_entries_stay_as_written() {
    for source in [
        "<% 3.times do |n| %>\nuser_<%= n %>:\n  name:   x\n<% end %>\n",
        "defaults:   &defaults\n  <%= adapter %>\nproduction:\n  <<: *defaults\n",
        "a:\r\n<% if x %>\r\n  b:   1\r\n<% else %>\r\n  b:   2\r\n<% end %>\r\n",
        "\u{feff}a:\n<% if x %>\n  b:   1\n<% end %>",
        "\u{feff}<%= adapter %>\nb:    1\n",
        "a:\n  <%= foo(x,\n    y) %>\n",
        "list:\n  <%= items.map { |i|\n    i\n  }.join %>\n",
        "key:\n  <% 1 -%>\n  - 1\n",
    ] {
        for args in [[].as_slice(), &["--check"]] {
            let (output, text) = rasp(source, args);
            assert!(output.status.success(), "{source:?} {args:?} {output:?}");
            assert_eq!(text, source, "{args:?}");
        }
    }
}

#[test]
fn broken_yaml_beside_erb_is_still_an_error() {
    for source in [
        "a: <%= x %>\nb: c\n d: e\n",
        "<% if x %>\na:\n  - b\n c: d\n<% end %>\n",
        "a: [<%= x %>\n",
        "a: b\n c: d\n# <% x\n",
    ] {
        let (output, text) = rasp(source, &[]);
        assert_eq!(output.status.code(), Some(2), "{source:?} {output:?}");
        assert_eq!(text, source);
    }
}

#[test]
fn an_output_line_that_stays_in_place_does_not_stop_the_formatting() {
    let source = "env:   {A:    1}\nrun: |\n  cat <<EOF\n  <%= body %>\n  EOF\n";
    let (output, text) = rasp(source, &[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        text,
        "env: { A: 1 }\nrun: |\n  cat <<EOF\n  <%= body %>\n  EOF\n"
    );
}
