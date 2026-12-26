#![cfg(feature = "js")]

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

#[test]
fn the_text_between_shortcode_tags_stays_as_written() {
    for (open, close) in [
        ("{{< code-toggle file=a_b.md >}}", "{{< /code-toggle >}}"),
        ("{{< docs/tab \"a\" >}}", "{{</ docs/tab >}}"),
        ("{{<tab \"a{b}\">}}", "{{</tab>}}"),
        ("{{< chart\n  type=\"bar\" >}}", "{{< /chart >}}"),
        ("{{< übersicht >}}", "{{< /übersicht >}}"),
    ] {
        let block = format!("{open}\n{CODE}\n{close}\n");
        assert_eq!(formatted(&block), block);
        assert_eq!(
            formatted(&format!("* a\n* b\n\n{block}\n\n* c\n")),
            format!("- a\n- b\n\n{block}\n- c\n")
        );
        assert_eq!(
            formatted(&format!("Some *text*:\n{block}")),
            format!("Some _text_:\n{block}")
        );
        let windows = block.replace('\n', "\r\n");
        assert_eq!(
            formatted_with(Some((".prettierrc", "endOfLine: auto\n")), &windows),
            windows
        );
    }
}

#[test]
fn tags_that_hold_no_text_are_formatted_as_before() {
    for (source, expected) in [
        (
            "{{% note %}}\n*a*\n\n* b\n{{% /note %}}\n",
            "{{% note %}}\n_a_\n\n- b\n{{% /note %}}\n",
        ),
        (
            "{{< img />}}\n\n* c\n\n{{< /img >}}\n",
            "{{< img />}}\n\n- c\n\n{{< /img >}}\n",
        ),
        (
            "{{< key >}}a{{< /key >}} *b*\n\n* c\n",
            "{{< key >}}a{{< /key >}} _b_\n\n- c\n",
        ),
        ("{{< img a.png >}}\n\n* b\n", "{{< img a.png >}}\n\n- b\n"),
        (
            "{{< img a.png >}}\n\n* b\n\n{{< img >}}\n* c\n{{< /img >}}\n",
            "{{< img a.png >}}\n\n- b\n\n{{< img >}}\n* c\n{{< /img >}}\n",
        ),
        (
            "```text\n{{< tab >}}\n```\n\n* b\n\n{{< /tab >}}\n",
            "```text\n{{< tab >}}\n```\n\n- b\n\n{{< /tab >}}\n",
        ),
        (
            "Write `{{< tab >}}` and\n\n* b\n\n`{{< /tab >}}`\n",
            "Write `{{< tab >}}` and\n\n- b\n\n`{{< /tab >}}`\n",
        ),
        (
            "---\ntitle:   \"{{< tab >}}\"\n---\n\n* b\n\n{{< /tab >}}\n",
            "---\ntitle: \"{{< tab >}}\"\n---\n\n- b\n\n{{< /tab >}}\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}

#[test]
fn a_tag_over_several_lines_stays_a_tag() {
    for tag in [
        "{{< figure\n  src=\"a.png\"\n  alt=\"*b*  c\"\n>}}",
        "{{< figure\n\n  src=\"a.png\" />}}",
        "{{< code\n  src=\"*a*.js\"\n>}}",
    ] {
        assert_eq!(
            formatted(&format!("*a*\n\n{tag}\n\n* b\n")),
            format!("_a_\n\n{tag}\n\n- b\n")
        );
        let inner = tag.replace('\n', "\n    ");
        let moved = tag.replace('\n', "\n  ").replace("\n  \n", "\n\n");
        assert_eq!(
            formatted(&format!("*   {}\n", inner.replace("\n    \n", "\n\n"))),
            format!("- {moved}\n")
        );
    }
}

#[test]
fn nested_tags_belong_to_the_outer_one() {
    let source = "{{< tabs >}}\n* a\n{{< tabs >}}\n* b\n{{< /tabs >}}\n* c\n{{% tab %}}\n{{< highlight go >}}\nx  := 1\n{{< /highlight >}}\n{{% /tab %}}\n{{< /tabs >}}\n";
    assert_eq!(formatted(source), source);
}

#[test]
fn text_between_tags_moves_with_its_list_item() {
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
    assert_eq!(
        formatted("*   {{< note >}}\n    a\n\n      b\n    {{< /note >}}\n"),
        "- {{< note >}}\n  a\n\n    b\n  {{< /note >}}\n"
    );
    for (source, moved) in [
        (
            "- a\n\n  - b\n\n    > {{< note >}}\n    > *a*  b\n    >\n    > {{< /note >}}\n",
            "- a\n\n    - b\n\n        > {{< note >}}\n        > *a*  b\n        >\n        > {{< /note >}}\n",
        ),
        (
            "- a\n\n  - b\n\n    text {{< note >}}\n    *a*  b\n    {{< /note >}} end\n",
            "- a\n\n    - b\n\n        text {{< note >}}\n        *a*  b\n        {{< /note >}} end\n",
        ),
    ] {
        assert_eq!(
            formatted_with(Some((".prettierrc", "tabWidth: 4\n")), source),
            moved
        );
    }
    assert_eq!(
        formatted("*   {{< note >}}\n  a\n{{< /note >}}\n"),
        "- {{< note >}}\n  a\n{{< /note >}}\n"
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
        ":::{glossary}\nTerm one\n  An indented *explanation*\n:::\n",
        "::::{code} md\n:::{code} a\n*b*\n:::\n*c*\n\n\n*d*\n::::\n",
    ] {
        assert_eq!(formatted(source), source);
    }
    for (source, expected) in [
        (
            ":::{note}\n* b\n\n*a*\n:::\n",
            ":::{note}\n\n- b\n\n_a_\n:::\n",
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

#[test]
fn a_kept_directive_in_a_list_indented_with_tabs_moves_as_a_whole() {
    for (source, expected) in [
        (
            "-\ta\n\n\t-\tb\n\n\t\t:::{code} py\n\t\tif a:\n\t\t    *b()\n\t\t:::\n",
            "- a\n\n  - b\n\n    :::{code} py\n    if a:\n        *b()\n    :::\n",
        ),
        (
            "1.\t:::{code} py\n\tif a:\n\t  *b()\n\t:::\n",
            "1. :::{code} py\n   if a:\n     *b()\n   :::\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}

#[test]
fn a_tag_that_is_shown_as_code_opens_and_closes_nothing() {
    for (source, expected) in [
        (
            "- ``{{< tabs >}}`` opens\n- ``{{< /tabs >}}`` closes\n",
            "- `{{< tabs >}}` opens\n- `{{< /tabs >}}` closes\n",
        ),
        (
            "Use ``{{< a >}}`` to open\n\n* b\n\nand ``{{< /a >}}`` to close\n",
            "Use `{{< a >}}` to open\n\n- b\n\nand `{{< /a >}}` to close\n",
        ),
        (
            "- ```\n  {{< a >}}\n  ```\n\n```\n{{< /a >}}\n```\n\n* b\n",
            "- ```\n  {{< a >}}\n  ```\n\n```\n{{< /a >}}\n```\n\n- b\n",
        ),
        (
            "1. ```\n   {{< tabs >}}\n   ```\n\nThen close it.\n\n```\n{{< /tabs >}}\n```\n\n## Next\n\nText.\n",
            "1. ```\n   {{< tabs >}}\n   ```\n\nThen close it.\n\n```\n{{< /tabs >}}\n```\n\n## Next\n\nText.\n",
        ),
        (
            "- *{{< tabs >}}* opens\n- *{{< /tabs >}}* closes\n",
            "- _{{< tabs >}}_ opens\n- _{{< /tabs >}}_ closes\n",
        ),
        (
            "1. {{< tabs >}}: opens\n2. {{< /tabs >}}: closes\n3. x\n",
            "1. {{< tabs >}}: opens\n2. {{< /tabs >}}: closes\n3. x\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
    for before in ["- ```sh\n  x\n  ```\n", "> ```sh\n> x\n", "It\\`s\n"] {
        let block = "{{< a >}}\n*a*  b\n    c\n{{< /a >}}\n";
        let output = formatted(&format!("{before}\n{block}"));
        assert!(output.ends_with(&format!("\n\n{block}")), "{output}");
    }
}

#[test]
fn only_the_quote_markers_of_a_quote_are_left_out_of_a_body() {
    for (source, expected) in [
        (
            "  :::{code} pycon\n>>> print(1)\n  :::\n",
            ":::{code} pycon\n>>> print(1)\n:::\n",
        ),
        (
            "> :::{code} pycon\n>>>> print(1)\n> :::\n",
            "> :::{code} pycon\n> >>> print(1)\n> :::\n",
        ),
        (
            ">:::{code}\n> a\n>   b\n>:::\n",
            "> :::{code}\n> a\n>   b\n> :::\n",
        ),
        (
            ">{{< a >}}\n> a\n>   b\n>{{< /a >}}\n",
            "> {{< a >}}\n> a\n>   b\n> {{< /a >}}\n",
        ),
        (
            "  :::{code} sh\n*a*\n\n* b\n\n> *q*\n> :::\n\n* c\n",
            ":::{code} sh\n_a_\n\n- b\n\n> _q_\n> :::\n\n- c\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}

#[test]
fn a_body_that_moves_behind_another_one_keeps_its_lines() {
    let config = Some((".prettierrc", "proseWrap: never\n"));
    for (source, expected) in [
        (
            "text {{< a >}}\nx\n{{< /a >}}\ntext {{< a >}}\nk:\n  y: 1\n{{< /a >}}\n",
            "text {{< a >}}\nx\n{{< /a >}} text {{< a >}}\nk:\n  y: 1\n{{< /a >}}\n",
        ),
        (
            "- text {{< a >}}\n  x\n  {{< /a >}}\n  text {{< a >}}\n  k:\n    y: 1\n  {{< /a >}}\n",
            "- text {{< a >}}\n  x\n  {{< /a >}} text {{< a >}}\n  k:\n    y: 1\n  {{< /a >}}\n",
        ),
    ] {
        assert_eq!(formatted_with(config, source), expected);
    }
}

#[test]
fn a_tag_line_below_a_list_in_a_kept_directive_stays() {
    for source in [
        ":::{code}\n- *a*\n<br>\n  b\n:::\n",
        ":::{code}\n  - *a*\n<br>\n:::\n",
        "> :::{code}\n>   - *a*\n> <br>\n>\n>     *b*\n> :::\n",
        "- x\n\n  :::{code}\n    - *a*\n  <br>\n  :::\n",
        ":::{code}\n\t- *a*\n<hr>\n:::\n",
        "::::{tab-item} A\n:::{code}\n- *a*\n<br>\n:::\n::::\n",
    ] {
        assert_eq!(formatted(source), source);
    }
    assert_eq!(
        formatted("*   x\n\n    :::{code}\n      - *a*\n    <br>\n    :::\n"),
        "- x\n\n  :::{code}\n    - *a*\n  <br>\n  :::\n"
    );
}

#[test]
fn a_kept_directive_in_a_footnote_stays() {
    for source in [
        "[^1]:\n    :::{code}\n    *a*\n\n      b\n    :::\n\n    _c_\n",
        "[^1]: text\n\n    :::{code} yaml\n    a:\n      - *b\n    :::\n",
    ] {
        assert_eq!(formatted(source), source);
    }
}

#[test]
fn a_definition_and_a_kept_directive_beside_each_other_stay() {
    let source = "term\n: def\n\n  :::{code} py\n  if a:\n      *b()\n  :::\n\n:::{code} py\nif a:\n    *b()\n:::\n\nterm\n: def\n\n  - item\n  <br>\n";
    assert_eq!(formatted(source), source);
}

#[test]
fn a_kept_directive_behind_a_footnote_label_keeps_its_nesting() {
    for (source, expected) in [
        (
            "[^1]: :::{code} py\n    if a:\n      b()\n    :::\n",
            "[^1]:\n    :::{code} py\n    if a:\n      b()\n    :::\n",
        ),
        (
            "[^longer-é]: :::{code} yaml\n    a:\n      b:\n        c: *d*\n    :::\n",
            "[^longer-é]:\n    :::{code} yaml\n    a:\n      b:\n        c: *d*\n    :::\n",
        ),
        (
            "[^1]: - :::{code} py\n      if a:\n        b()\n      :::\n",
            "[^1]:\n    - :::{code} py\n      if a:\n        b()\n      :::\n",
        ),
        (
            "[^1]: {{< a >}}\n    if a:\n      *b*  c\n    {{< /a >}}\n",
            "[^1]: {{< a >}}\n    if a:\n      *b*  c\n    {{< /a >}}\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}

#[test]
fn kept_text_takes_the_line_endings_of_the_file() {
    let unix = "- a\n\n  {{< a >}}\n    *b*\n\n  {{< /a >}}\n\n{% highlight py %}\n  *b*\n{% endhighlight %}\n\n:::{code}\n  *b*\n:::\n";
    let windows = unix.replace('\n', "\r\n");
    for (ending, expected) in [("lf", unix), ("crlf", windows.as_str())] {
        let config = format!("endOfLine: {ending}\n");
        for source in [unix, windows.as_str()] {
            assert_eq!(
                formatted_with(Some((".prettierrc", &config)), source),
                expected
            );
        }
    }
    assert_eq!(formatted(&windows), unix);
}

#[test]
fn text_between_tags_moves_out_of_tabs() {
    for (source, expected) in [
        (
            "-\ta\n\n\t{{< a >}}\n\t  *b*\n\t\t*c*\n\t{{< /a >}}\n",
            "- a\n\n  {{< a >}}\n    *b*\n  \t*c*\n  {{< /a >}}\n",
        ),
        (
            "-\ta\n\n\t-\tb\n\n\t\t{{< a >}}\n\t\tk:\n\t\t  *v*\n\t\t{{< /a >}}\n",
            "- a\n\n  - b\n\n    {{< a >}}\n    k:\n      *v*\n    {{< /a >}}\n",
        ),
        (
            "- a\n\n  {{< a >}}\n\t*b*\n  {{< /a >}}\n",
            "- a\n\n  {{< a >}}\n\t*b*\n  {{< /a >}}\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}

#[test]
fn a_fence_shown_in_a_code_tag_opens_nothing() {
    let source = "{{< highlight md >}}\n~~~\n{{< tabs >}}\n{{< /highlight >}}\n\n{{< toml >}}\n[p]\n  x = *a* * b\n{{< /toml >}}\n\n- b\n\n{{< /tabs >}}\n";
    assert_eq!(formatted(source), source);
}

#[test]
fn the_options_of_a_myst_directive_stay_on_their_lines() {
    for wrap in ["always", "never", "preserve"] {
        let config = format!("proseWrap: {wrap}\n");
        let config = Some((".prettierrc", config.as_str()));
        let long = "word ".repeat(30);
        for source in [
            ":::{figure} a.png\n:alt: *one*  two\n:width: 3\n\nText _a_\n:::\n".to_owned(),
            ":::{note}\n:class: tip\n:name: a\ntext _b_\n:::\n".to_owned(),
            ":::{tab-item} A\n:sync: a\n:::\n".to_owned(),
            format!(":::{{figure}} a.png\n:alt: {long}end\n:nosubs:\n:::\n"),
            "- a\n\n  :::{note}\n  :class: tip\n  :name: a\n\n  - b\n\n  :::\n".to_owned(),
            "> :::{note}\n> :class: tip\n> :name: a\n> :::\n".to_owned(),
            ":::{figure} a.png\n---\nalt: *one*\nwidth: 3\n---\n\nText _a_\n:::\n".to_owned(),
        ] {
            assert_eq!(formatted_with(config, &source), source, "{wrap}");
        }
    }
    assert_eq!(
        formatted_with(
            Some((".prettierrc", "proseWrap: always\n")),
            ":::{note}\ntext *b*\n:class: tip\n:::\n\nx\n:a: b\n"
        ),
        ":::{note}\ntext _b_ :class: tip\n:::\n\nx :a: b\n"
    );
}

#[test]
fn a_pair_that_leaves_its_container_takes_no_text_into_it() {
    for (source, expected) in [
        (
            "1. Step:{{< tab >}}\n   a\n\n{{< /tab >}}\nNext *text* here.\n",
            "1. Step:{{< tab >}}\n   a\n\n{{< /tab >}}\nNext _text_ here.\n",
        ),
        (
            "> Open with {{< note >}}.\n\nClose with {{< /note >}}.\nThis *line* is outside.\n",
            "> Open with {{< note >}}.\n\nClose with {{< /note >}}.\nThis _line_ is outside.\n",
        ),
        (
            "- Open {{< note >}}.\n\nClose {{< /note >}}.\nOutside.\n\n    code\n",
            "- Open {{< note >}}.\n\nClose {{< /note >}}.\nOutside.\n\n    code\n",
        ),
        (
            "- Open {{< note >}}.\n\nClose {{< /note >}}.\n\n    code\n",
            "- Open {{< note >}}.\n\nClose {{< /note >}}.\n\n    code\n",
        ),
        (
            "[^1]: see {{< a >}}\n\ntext {{< /a >}}\nmore\n",
            "[^1]: see {{< a >}}\n\ntext {{< /a >}}\nmore\n",
        ),
        (
            "> [^1]: {{< a >}}\nx {{< /a >}} y\nmore\n",
            "> [^1]: {{< a >}}\n\nx {{< /a >}} y\nmore\n",
        ),
        (
            "1. a {{< x >}}\n\nclose {{< /x >}}\n\n5. b\n6. c\n",
            "1. a {{< x >}}\n\nclose {{< /x >}}\n\n5. b\n6. c\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}

#[test]
fn text_between_tags_on_their_own_lines_needs_no_indent() {
    for source in [
        "1. Do:\n\n   {{< code-toggle >}}\n[params]\n  a = \"*z*\"\n\n[b]\n  c = \"*d*\"\n{{< /code-toggle >}}\n\n2. next\n",
        "1. Do:\n   {{< x >}}\na: \"*b*\"\n    c\n{{< /x >}}\n2. next\n",
        "- {{< a >}}\n  x:\n\n y\n  {{< /a >}}\n\n* c\n",
    ] {
        assert_eq!(formatted(source), source);
    }
}

#[test]
fn text_between_tags_moves_with_the_mark_of_its_quote() {
    assert_eq!(
        formatted(
            "+  a\n\n   > 1) {{< tab >}}\n   >    x\n   >      y\n   >    {{< /tab >}}\n   > 1) b\n"
        ),
        "- a\n\n  > 1.  {{< tab >}}\n  >     x\n  >       y\n  >     {{< /tab >}}\n  > 1.  b\n"
    );
}

#[test]
fn text_between_tags_in_a_footnote_stays_in_it() {
    for (source, expected) in [
        (
            "[^1]:\n    {{< tab >}}\n    a:\n      b\n\n      c\n    {{< /tab >}}\n\n    more\n",
            "[^1]: {{< tab >}}\n    a:\n      b\n\n      c\n    {{< /tab >}}\n\n    more\n",
        ),
        (
            "[^1]:\n    - {{< tab >}}\n      a:\n        b\n      {{< /tab >}}\n",
            "[^1]: - {{< tab >}}\n      a:\n        b\n      {{< /tab >}}\n",
        ),
        (
            "[^1]: > {{< tab >}}\n    > a:\n    >   b\n    > {{< /tab >}}\n    >\n    > more\n",
            "[^1]:\n    > {{< tab >}}\n    > a:\n    >   b\n    > {{< /tab >}}\n    >\n    > more\n",
        ),
        (
            "[^1]: - {{< tab >}}\n      a:\n        b\n      {{< /tab >}}\n    - more\n",
            "[^1]:\n    - {{< tab >}}\n      a:\n        b\n      {{< /tab >}}\n    - more\n",
        ),
        (
            "[^1]: text {{< tab >}}\n    a:\n      b\n    {{< /tab >}}\n    more\n",
            "[^1]:\n    text {{< tab >}}\n    a:\n      b\n    {{< /tab >}}\n    more\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}

#[test]
fn a_hard_break_next_to_the_options_of_a_directive_stays() {
    for (source, expected) in [
        (
            ":::{note}\n:class: x  \nfoo\\\nbar\n:::\n",
            ":::{note}\n:class: x\nfoo\\\nbar\n:::\n",
        ),
        (
            ":::{note}\n:class: x  \nfoo  \nbar *b*\n:::\n",
            ":::{note}\n:class: x\nfoo  \nbar _b_\n:::\n",
        ),
        (
            ":::{note}\n:class: x\\\ntext *b*\n:::\n",
            ":::{note}\n:class: x\\\ntext _b_\n:::\n",
        ),
        (
            ":::{note}\n:alt: *a\nb* c\n*d*\n:::\n",
            ":::{note}\n:alt: *a\nb* c\n_d_\n:::\n",
        ),
    ] {
        assert_eq!(formatted(source), expected);
    }
}
