use std::process::Command;

fn formatted(source: &str) -> String {
    formatted_with(None, source)
}

fn formatted_with(config: Option<(&str, &str)>, source: &str) -> String {
    let project = tempfile::tempdir().unwrap();
    let docs = project.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    if let Some((name, text)) = config {
        std::fs::write(project.path().join(name), text).unwrap();
    }
    let path = docs.join("a.md");
    std::fs::write(&path, source).unwrap();
    let mut runs = Vec::new();
    for _ in 0..2 {
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache", "docs/a.md"])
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

const CODE: &str = "func  main() {\n    x := *a*  * b_c_d\n\n* one\n        y()\n\n\n    # note\n}";

const TAGS: [(&str, &str); 10] = [
    ("{{< highlight go >}}", "{{< /highlight >}}"),
    (
        "{{< highlight go \"linenos=table\" >}}",
        "{{</ highlight >}}",
    ),
    ("{{% highlight go %}}", "{{% /highlight %}}"),
    ("{% highlight go %}", "{% endhighlight %}"),
    ("{%- highlight go -%}", "{%- endhighlight -%}"),
    ("{% codeblock lang:go %}", "{% endcodeblock %}"),
    ("{{< code-toggle file=a_b.md >}}", "{{< /code-toggle >}}"),
    ("{{< docs/tab \"a\" >}}", "{{< /docs/tab >}}"),
    ("{{</* highlight go */>}}", "{{</* /highlight */>}}"),
    (
        "{{</* code-toggle file=a_b.md */>}}",
        "{{</* /code-toggle */>}}",
    ),
];

#[test]
fn the_code_between_highlight_tags_stays_as_written() {
    for (open, close) in TAGS {
        let block = format!("{open}\n{CODE}\n{close}\n");
        assert_eq!(formatted(&block), block);
        assert_eq!(
            formatted(&format!("* a\n* b\n\n{block}\n\n* c\n")),
            format!("- a\n- b\n\n{block}\n- c\n")
        );
        assert_eq!(
            formatted(&format!("Some *text*:\n\n{block}")),
            format!("Some _text_:\n\n{block}")
        );
        assert_eq!(
            formatted(&format!("Some text:\n{block}")),
            format!("Some text:\n{block}")
        );
    }
}

#[test]
fn code_in_a_list_item_stays_as_written() {
    let source = "- one\n\n  {{< highlight sh >}}\n  if  a; then\n      b\n  fi\n  {{< /highlight >}}\n\n- two\n";
    assert_eq!(formatted(source), source);
}

#[test]
fn other_tags_and_open_ones_are_formatted_as_before() {
    assert_eq!(
        formatted("{{% note %}}\n*a*\n\n* b\n{{% /note %}}\n"),
        "{{% note %}}\n_a_\n\n- b\n{{% /note %}}\n"
    );
    assert_eq!(
        formatted("{{< img a.png >}}\n\n* b\n\n{{< img />}}\n\n* c\n\n{{< /img >}}\n"),
        "{{< img a.png >}}\n\n* b\n\n{{< img />}}\n\n* c\n\n{{< /img >}}\n"
    );
    assert_eq!(
        formatted("{{< img />}}\n\n* c\n\n{{< /img >}}\n"),
        "{{< img />}}\n\n- c\n\n{{< /img >}}\n"
    );
    assert_eq!(
        formatted("{{< img a.png >}}\n{{< key >}}\n*b*\n{{< /key >}}\n"),
        "{{< img a.png >}}\n{{< key >}}\n*b*\n{{< /key >}}\n"
    );
    assert_eq!(
        formatted("{{< key >}}a{{< /key >}} *b*\n\n* c\n"),
        "{{< key >}}a{{< /key >}} _b_\n\n- c\n"
    );
    assert_eq!(
        formatted("{{< highlight go >}}\n\n* b\n"),
        "{{< highlight go >}}\n\n- b\n"
    );
    assert_eq!(
        formatted("```text\n{{< highlight go >}}\n```\n\n* b\n\n{{< /highlight >}}\n"),
        "```text\n{{< highlight go >}}\n```\n\n- b\n\n{{< /highlight >}}\n"
    );
}

#[test]
fn tags_move_with_their_list_item() {
    let source = "* a\n\n  - b\n\n    {{< note >}}\n    c  d\n      e\n    {{< /note >}}\n\n    {{< tip >}}\n    f\n    {{< /tip >}}\n\n* g\n";
    assert_eq!(formatted(source), source.replace("* ", "- "));
    let four = "- a\n\n    - b\n\n        {{< note >}}\n        c  d\n          e\n        {{< /note >}}\n\n        {{< tip >}}\n        f\n        {{< /tip >}}\n\n- g\n";
    for config in [
        ("mkdocs.yml", "site_name: Demo\n"),
        (".prettierrc", "tabWidth: 4\n"),
    ] {
        assert_eq!(formatted_with(Some(config), source), four, "{config:?}");
        assert_eq!(formatted_with(Some(config), four), four, "{config:?}");
    }
    let wide = "*   {{< note >}}\n    a\n      b\n    {{< /note >}}\n\n- [ ] {{< tip >}}\n    c\n  {{< /tip >}}\n";
    assert_eq!(
        formatted(wide),
        "- {{< note >}}\n  a\n    b\n  {{< /note >}}\n\n* [ ] {{< tip >}}\n    c\n  {{< /tip >}}\n"
    );
}

#[test]
fn the_body_of_a_myst_directive_stays_as_written_unless_it_is_markdown() {
    for source in [
        ":::{code-block} yaml\n:name: x\n\na:\n  b:\n  - c\n    *d* __e__\n---\n# f\n:::\n",
        ":::{code} yaml\na:\n  b: 1\n---\nc:\n  d: 2\n:::\n",
        "::: {toctree}\n:glob:\n\n*\na/*\n:::\n",
        ":::{math}\na_1 *b* \\\\\n  c\n:::\n",
        ":::{image} a.png\n:alt: a *b* c\n:::\n",
        "- a\n\n  :::{code} py\n  if a:\n\n      *b()\n  :::\n",
        "> :::{code} py\n> if a:\n>     *b()\n> :::\n",
        ":::::{tab-set}\n::::{tab-item} A\n:::{code-block} sh\na \\\n  b *c*\n:::\n::::\n:::::\n",
        "::::{tab-item} A\n:::{code} yaml\na:\n- b:\n    c: *d\n:::\n::::\n::::{tab-item} B\n:::{code} yaml\na:\n- b:\n    c: *d\n:::\n::::\n",
        "::::{code} md\n:::{code} a\n*b*\n:::\n*c*\n\n\n*d*\n::::\n",
    ] {
        assert_eq!(formatted(source), source);
    }
    for (source, expected) in [
        (
            ":::{note}\n* b\n\n*a*\n:::\n",
            ":::{note}\n- b\n\n_a_\n:::\n",
        ),
        (
            "::: {.callout-note}\n*a*\n:::\n",
            "::: {.callout-note}\n_a_\n:::\n",
        ),
        (":::{code}\n*a*\n\n* b\n", ":::{code}\n_a_\n\n- b\n"),
        (
            ":::{code}\n*a*\n:::\n\n*b*\n",
            ":::{code}\n*a*\n:::\n\n_b_\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}
