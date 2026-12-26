#![cfg(feature = "js")]

use std::process::Command;

fn format(name: &str, text: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
        .args(["fmt", "--no-cache", name])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn mako_pages_stay_as_written() {
    let page = "<%inherit file=\"main.html\" />\n<%!\nfrom app import name\nimport json\n%>\n## not in the output\n<ul>\n% for item in items:\n<li>${item  | n}</li>\n% endfor\n</ul>\n";
    assert_eq!(format("a.html", page), page);
    let lines = "<ul>\n% for item in items:\n<li>${item}</li>\n% endfor\n</ul>\n";
    assert_eq!(format("a.html", lines), lines);
}

#[test]
fn ruby_and_javascript_server_tags_stay_as_written() {
    let page = "<ul>\n<% rows.forEach((row) => { // each\n  const gap = \"a   b\"; %>\n<li><%= row.name %></li>\n<% }) %>\n</ul>\n<script>\nshow(JSON.parse('<%- data %>'));\n</script>\n";
    assert_eq!(format("a.html", page), page);
}

#[test]
fn a_code_block_in_markdown_keeps_its_server_tags() {
    let page = "```html\n<ul>\n% for item in items:\n<li>${item}</li>\n% endfor\n</ul>\n```\n";
    assert_eq!(format("a.md", page), page);
}

#[test]
fn a_page_with_templates_for_the_browser_is_formatted() {
    assert_eq!(
        format(
            "a.html",
            "<div   id=a></div>\n<script type=\"text/template\"><%= a %></script>\n"
        ),
        "<div id=\"a\"></div>\n<script type=\"text/template\">\n  <%= a %>\n</script>\n"
    );
}

#[test]
fn pages_of_october_and_winter_cms_stay_as_written() {
    let page = "title = \"Post\"\nurl = \"/blog/:slug\"\n\n[blogPost]\nslug = \"{{ :slug }}\"\n==\n<?php\nfunction onStart()\n{\n    $this['a'] = 1;\n}\n?>\n==\n{% partial \"header\" %}\n<h1>{{ post.title }}</h1>\n";
    let mail =
        "subject = \"Welcome\"\nlayout = \"system\"\n==\nHello {{ name }},\n\n- one\n- two\n";
    for text in [page, mail] {
        assert_eq!(format("page.htm", text), text);
        let block = format!("```html\n{text}```\n");
        assert_eq!(format("a.md", &block), block);
    }
}

#[test]
fn a_page_with_tags_on_one_line_each_is_formatted_around_them() {
    for (page, expected) in [
        (
            "<head>\n<link rel=icon href=\"<%= BASE_URL %>favicon.ico\">\n<title><%= options.title  || 'a  b' %></title>\n</head>\n",
            "<head>\n  <link rel=\"icon\" href=\"<%= BASE_URL %>favicon.ico\" />\n  <title><%= options.title  || 'a  b' %></title>\n</head>\n",
        ),
        (
            "<head>\n<% for (var i in cdn.css) { %>\n<link href=\"<%= cdn.css[i] %>\" rel=\"stylesheet\">\n<% } %>\n</head>\n",
            "<head>\n  <% for (var i in cdn.css) { %>\n  <link href=\"<%= cdn.css[i] %>\" rel=\"stylesheet\" />\n  <% } %>\n</head>\n",
        ),
        (
            "<%- include('header.html') -%>\n\n<ul   id=\"users\">\n<% users.forEach(function(user){ %>\n<li><%= user.name %></li>\n<% }) %>\n</ul>\n",
            "<%- include('header.html') -%>\n\n<ul id=\"users\">\n  <% users.forEach(function(user){ %>\n  <li><%= user.name %></li>\n  <% }) %>\n</ul>\n",
        ),
        (
            "<input   data-a='<%= JSON.stringify(\"x\") %>' <% if (a) { %>checked<% } %>>\n",
            "<input data-a='<%= JSON.stringify(\"x\") %>' <% if (a) { %>checked<% } %> />\n",
        ),
        (
            "<script>\nshow(JSON.parse('<%- data %>'))\n</script>\n",
            "<script>\n  show(JSON.parse('<%- data %>'));\n</script>\n",
        ),
        (
            "<html>\n<body   id=\"top\">\n<h1><%= title %></h1>\n",
            "<html>\n  <body id=\"top\">\n    <h1><%= title %></h1>\n",
        ),
    ] {
        assert_eq!(format("a.html", page), expected);
        assert_eq!(format("a.html", expected), expected);
    }
}

#[test]
fn a_page_whose_tags_could_mean_something_else_stays_as_written() {
    for page in [
        "<p   >a</p>\n<% if a %>\n<p>b\n<% else %>\n<p>c</p>\n<% end %>\n",
        "<p   >foo<% if (a) { %><div>b</div><% } %>bar</p>\n",
        "<p   >a</p>\n<% if (a) { %>\n<div>\n<% } %>\nb\n",
        "<a   href=<%= url %>>a</a>\n",
        "<h<%= n %>   id=\"a\">a</h<%= n %>>\n",
        "<p   >a</p>\n<!--[if IE]><script src=<%= url %>></script><![endif]-->\n",
        "<script   type=\"text/html\"><a href=<%= url %>>a</a></script>\n<p><%= b %></p>\n",
        "<p>\n<b>a</b><%= b -%> <%= c -%> <b>dddddddddddddddddddddddddddddddddddddddddddddddddddddd</b></p>\n",
        "<p>a\n<%_ if (b) { _%> c <%_ } _%>\n  d</p>\n",
        "<p   >a</p>\n<%! b = 1 %>\n",
        "<p   >a</p>\n<%block>b</%block>\n",
        "<p   >a</p>\n## note\n<% b %>\n",
        "<p   >a</p>\n% include b\n<% b %>\n",
        "<p>${a | \"b   c\"}</p>\n<% b %>\n",
        "<p   >a</p>\n<% b\n",
        "<p   >a</p>\n<script>\n/* <% a */ var b   = 1 %> */\n</script>\n",
        "<p   >a</p>\n<script>\nvar a   = \"<%= '</script>' %>\";\n</script>\n",
    ] {
        assert_eq!(format("a.html", page), page);
    }
}

#[test]
fn a_tag_in_a_conditional_comment_stays_whole() {
    let page = "<p>a</p>\n<!--[if IE]><script src=<%= url %>></script><![endif]-->\n";
    assert_eq!(format("a.html", page), page);
}

#[test]
fn a_cms_page_that_another_parser_reads_stays_as_written() {
    let page = "title = \"Blog\"\nurl = \"/blog\"\n==\nfunction onStart()\n{\n    // load it\n    $this[\"a\"] = 1;\n}\n==\n<h1>{{ title }}</h1>\n";
    for parser in ["html", "vue", "angular"] {
        let dir = tempfile::tempdir().unwrap();
        let config =
            format!(r#"{{"overrides":[{{"files":"*.htm","options":{{"parser":"{parser}"}}}}]}}"#);
        std::fs::write(dir.path().join(".prettierrc"), config).unwrap();
        std::fs::write(dir.path().join("a.htm"), page).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let shown = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{parser}: {shown}");
        let text = std::fs::read_to_string(dir.path().join("a.htm")).unwrap();
        assert_eq!(text, page, "{parser}");
    }
}

#[test]
fn a_banner_in_an_angular_template_is_no_cms_section() {
    let page = "@if (user) {\n<p   id=a>x</p>\n}\n<!--\n=======\n-->\n";
    assert_eq!(
        format("a.component.html", page),
        "@if (user) {\n  <p id=\"a\">x</p>\n}\n<!--\n=======\n-->\n"
    );
}

#[test]
fn a_heading_of_equals_signs_below_a_byte_order_mark_is_no_cms_section() {
    assert_eq!(
        format(
            "a.html",
            "\u{feff}<!doctype html>\n<pre>\nTitle\n=====\n</pre>\n<p   id=a>x</p>\n"
        ),
        "\u{feff}<!doctype html>\n<pre>\nTitle\n=====\n</pre>\n<p id=\"a\">x</p>\n"
    );
}
