use std::process::Command;

fn formatted(source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let path = project.path().join("a.md");
    std::fs::write(&path, source).unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache", "a.md"])
            .current_dir(project.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{source:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        runs.push(std::fs::read_to_string(&path).unwrap());
    }
    assert_eq!(runs[0], runs[1], "second run of {source:?}");
    runs.swap_remove(0)
}

#[test]
fn data_between_template_tags_keeps_its_indentation() {
    for body in [
        "name:\n  description: >\n    A *name*.\n  required: true\n",
        "\nname:\n  type: string\n\n  keys:\n    a:\n      type: list\n\n\nb:\n  type: x\n",
        "- title: A\n  content: |\n\n    1. a\n\n       - b\n",
        "Add a sensor:\n  description: \"Reads `a`\n    and `b`.\"\n",
        "action: |\n  data:\n    text: >\n      {% if a %}\n        b\n      {% endif %}\n",
        "filter: '{{ a }}'\noutput: \"       a        \"\n",
        "\"a b\":\n  c: |-\n    d\n",
    ] {
        for (open, close) in [
            ("{% settings %}", "{% endsettings %}"),
            ("{%- settings a=\"b\" -%}", "{%- endsettings -%}"),
        ] {
            let text = format!("*x*\n\n{open}\n{body}{close}\n\n*y*\n");
            let expected = format!("_x_\n\n{open}\n{body}{close}\n\n_y_\n");
            assert_eq!(formatted(&text), expected);
        }
    }
}

#[test]
fn data_between_template_tags_moves_with_the_item_around_it() {
    assert_eq!(
        formatted("*  a\n\n   {% settings %}\n   b:\n     c: d\n   {% endsettings %}\n\n*  e\n"),
        "- a\n\n  {% settings %}\n  b:\n    c: d\n  {% endsettings %}\n\n- e\n"
    );
}

#[test]
fn text_between_template_tags_is_formatted() {
    for (source, expected) in [
        (
            "{% note %}\nUse one of:\n* a\n* b\n{% endnote %}\n",
            "{% note %}\nUse one of:\n\n- a\n- b\n{% endnote %}\n",
        ),
        (
            "{% note %}\n\nNote: *a* b\n  c\n\n{% endnote %}\n",
            "{% note %}\n\nNote: _a_ b\nc\n\n{% endnote %}\n",
        ),
        (
            "{% settings %}\n\na:\n  *b*: c\n",
            "{% settings %}\n\na:\n_b_: c\n",
        ),
    ] {
        assert_eq!(formatted(source), expected, "{source:?}");
    }
}

#[test]
fn a_blank_line_of_a_quote_beside_a_template_tag_stays() {
    for source in [
        "> a\n{%- if b %}\n>\n> c\n{% endif %}\n>\n> d\n",
        "- > a\n  >\n  {% if b %}\n  > c\n  {% endif %}\n",
        "> a\n{: .b }\n>\n> c\n",
        "> a\n{% b %}\n> >\n{% c %}\n> d\n",
        "> a\n{% if b %}\n> c\n{% endif %}\n",
    ] {
        assert_eq!(formatted(source), source);
    }
}
