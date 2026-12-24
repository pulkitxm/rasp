use rasp_infra::hcl::format;

fn check(input: &str, expected: &str) {
    assert_eq!(
        format(input).as_deref(),
        Ok(expected),
        "formatting {input:?}"
    );
    assert_eq!(
        format(expected).as_deref(),
        Ok(expected),
        "a second run of {input:?}"
    );
}

fn rejected(input: &str) -> Option<(usize, usize)> {
    format(input).err().map(|error| (error.line, error.column))
}

#[test]
fn aligns_arguments_and_comments() {
    check(
        "locals {\na=1 # one\n  long_name = [1,2 ,3]# two\n\nb = {\nx=1\n}\nc = 2\n}\n",
        "locals {\n  a         = 1         # one\n  long_name = [1, 2, 3] # two\n\n  b = {\n    x = 1\n  }\n  c = 2\n}\n",
    );
}

#[test]
fn counts_characters_as_the_reader_sees_them() {
    check(
        "a = \"e\u{301}\" # x\nbbb = \"日本\" # y\n",
        "a   = \"e\u{301}\"  # x\nbbb = \"日本\" # y\n",
    );
    check(
        "a = \"\u{915}\u{94d}\u{937}\" # x\nb = \"\u{915}\u{93f}\" # y\n",
        "a = \"\u{915}\u{94d}\u{937}\" # x\nb = \"\u{915}\u{93f}\"  # y\n",
    );
    check(
        "a = 1 /* x\r\ny */ # x\r\nb = \"\u{1f468}\u{200d}\u{1f469}\" # y\r\n",
        "a = 1 /* x\r\ny */ # x\r\nb = \"\u{1f468}\u{200d}\u{1f469}\"         # y\r\n",
    );
}

#[test]
fn aligns_only_values_that_end_on_their_line() {
    check(
        "x {\na = 1\nbbb = [1,\n2]\ncccc = 3\nd = <<E\nE\nee = f(1)\n}\n",
        "x {\n  a = 1\n  bbb = [1,\n  2]\n  cccc = 3\n  d    = <<E\nE\n  ee   = f(1)\n}\n",
    );
    check(
        "a = [{ b = 1\nccc = 2\n}, { d = 3\neeeee = 4 }]\n",
        "a = [{ b = 1\n  ccc    = 2\n  }, { d = 3\neeeee = 4 }]\n",
    );
    check(
        "a = { (b\n) = 1\nccc = 2\nd : 3\neeeeee = 4\n}\n",
        "a = { (b\n  )   = 1\n  ccc = 2\n  d : 3\n  eeeeee = 4\n}\n",
    );
    check(
        "x {\n# a\na = 1\n# b\nbbb = 2\n/* c */ d = 3\ny { e = 1 }\nf = 4\n}\n",
        "x {\n  # a\n  a = 1\n  # b\n  bbb       = 2\n  /* c */ d = 3\n  y { e = 1 }\n  f = 4\n}\n",
    );
}

#[test]
fn aligns_comments_at_the_end_of_neighbouring_lines() {
    check(
        "a = [ # x\n1, // y\n222 # z\n] # t\nb {} # u\n# v\ncccc = 1 # w\n",
        "a = [ # x\n  1,  // y\n  222 # z\n]     # t\nb {}  # u\n# v\ncccc = 1 # w\n",
    );
    check(
        "a = 1 /* x */\nb = 12345 /* y */ # z\nc = 1 # v\n",
        "a = 1 /* x */\nb = 12345 /* y */ # z\nc = 1             # v\n",
    );
    check("x {} # x\nab = 1 /* y */", "x {}   # x\nab = 1 /* y */");
    check("a = [\n1 # x\n] /* y */", "a = [\n  1 # x\n]   /* y */");
}

#[test]
fn indents_by_brackets_before_a_heredoc() {
    check(
        "x {\na = f(<<E\n ${[\n1\n]}\nE\n)\nb = 1\n}\n",
        "x {\n  a = f(<<E\n ${[\n    1\n]}\nE\n)\nb = 1\n}\n",
    );
    check(
        "a = {\n\"${{x=1}.x}\"=[<<E\n ${\n1\n}\nE\n]\nb = 1\n}\n",
        "a = {\n  \"${ { x = 1 }.x}\" = [<<E\n ${\n    1\n    }\nE\n  ]\n  b = 1\n}\n",
    );
    check(
        "a = foo(<<E\n ${x # b\n} ${yyy # c\n}\nE\n)\n",
        "a = foo(<<E\n ${x # b\n  } ${yyy        # c\n}\nE\n)\n",
    );
}

#[test]
fn closes_the_levels_of_one_line_together() {
    check(
        "a = [[[\n1\n]\n]\n]\nb = [\n[[\n1\n]]]\nc = \"x${[\n1,\n\"${[\n2\n]}\"\n]}y${\nz\n}\"\n",
        "a = [[[\n  1\n  ]\n  ]\n]\nb = [\n  [[\n    1\n]]]\nc = \"x${[\n  1,\n  \"${[\n    2\n  ]}\"\n  ]}y${\n  z\n}\"\n",
    );
}

#[test]
fn spaces_words_and_comments_like_terraform() {
    check(
        "a = [for k,in in[in]:k if in]\nb = \"%{ if in }x%{ endif }${ in }\"\nc = {for x in(y):x=>-1...if(x)}\n",
        "a = [for k, in in [in] : k if in ]\nb = \"%{if in }x%{endif}${in}\"\nc = { for x in(y) : x => - 1... if(x) }\n",
    );
    check(
        "a = /*c*/-1\nb = -/*c*/1\nc = [/*c*/1/*c*/,/*c*/]\nd = f(1,)\ne = \"x\"[0]\nf = x.* [0]\n",
        "a = /*c*/ - 1\nb = -/*c*/ 1\nc = [/*c*/ 1 /*c*/, /*c*/]\nd = f(1, )\ne = \"x\" [0]\nf = x.* [0]\n",
    );
    check(
        "a = (b\n-1\n- c\n)\nd = a::b(--1,!!c)\ne = {f:1,(g):[]}\n",
        "a = (b\n  -1\n  -c\n)\nd = a::b(--1, !!c)\ne = { f : 1, (g) : [] }\n",
    );
}

#[test]
fn spaces_operators_and_brackets() {
    check(
        "a = [for k,v in {x=-1}:k=>v]\n".replace("=>v", "").as_str(),
        "a = [for k, v in { x = -1 } : k]\n",
    );
    check(
        "a = x ?-1:foo( 1,2 ... )\nb = (a+b)*!c\nc = d [ 0 ] . e . *\n",
        "a = x ? -1 : foo(1, 2...)\nb = (a + b) * !c\nc = d[0].e.*\n",
    );
    check(
        "a = \"x${ {a=1} }${ foo( 1 ) }%{ if x }y%{ endif }\"\n",
        "a = \"x${ { a = 1 } }${foo(1)}%{if x}y%{endif}\"\n",
    );
}

#[test]
fn indents_by_opened_lines() {
    check(
        "a = foo([{\nb = 1\n}, {\nc = 1\n}\n])\n",
        "a = foo([{\n  b = 1\n  }, {\n  c = 1\n  }\n])\n",
    );
}

#[test]
fn quotes_labels_and_modernizes_types() {
    check(
        "variable name {\n  type = \"list\"\n}\nvariable \"b\" { type = map }\n",
        "variable \"name\" {\n  type = list(string)\n}\nvariable \"b\" { type = map(any) }\n",
    );
}

#[test]
fn unwraps_single_interpolations_to_the_end() {
    check(
        "a = \"${var.x}\"\nb = [\"${var.x}\"]\n",
        "a = var.x\nb = [\"${var.x}\"]\n",
    );
    check("a = \"${foo(\n1\n)}\"\n", "a = (foo(\n  1\n))\n");
    check("a = \"${\"${\"${x}\"}\"}\"\n", "a = x\n");
}

#[test]
fn keeps_heredocs() {
    check(
        "a = <<-EOT\n    x   ${ y }\n  EOT\nbbb = 1\n",
        "a   = <<-EOT\n    x   ${y}\n  EOT\nbbb = 1\n",
    );
    check(
        "a = \"${<<EOT\nx\nEOT\n}\" # c\n",
        "a = \"${<<EOT\nx\nEOT\n}\" # c\n",
    );
    check(
        "a = \"${ b + <<EOT\n${x}\nEOT\n}\"\n",
        "a = \"${b + <<EOT\n${x}\nEOT\n}\"\n",
    );
}

#[test]
fn keeps_what_terraform_deletes() {
    check(
        "resource \"x\" \"%s-$a\" {}\n",
        "resource \"x\" \"%s-$a\" {}\n",
    );
    check(
        "resource /* why */ \"x\" /* and */ \"y\" {}\n",
        "resource /* why */ \"x\" /* and */ \"y\" {}\n",
    );
    check("a = b[ null ]\nc = d[true]\n", "a = b[null]\nc = d[true]\n");
}

#[test]
fn never_changes_the_meaning() {
    check("a = b.0 .1\n", "a = b.0 .1\n");
    check("a = \"${ # why\nx}\"\n", "a = ( # why\nx)\n");
}

#[test]
fn keeps_line_endings() {
    check("a=1\r\nbb=2 # c\r\n", "a  = 1\r\nbb = 2 # c\r\n");
    check("a=1", "a = 1");
    check("", "");
}

#[test]
fn reports_the_place_of_a_syntax_error() {
    assert_eq!(rejected("a = 1\nb = \n"), Some((2, 5)));
    assert_eq!(rejected("resource \"x\" \"y\" {\n"), Some((1, 18)));
    assert_eq!(rejected("a = 1\na = 2\n"), Some((2, 1)));
    assert_eq!(rejected("a = 'x'\n"), Some((1, 5)));
    assert_eq!(rejected("a = <<EOT\nx\n"), Some((3, 1)));
    assert_eq!(rejected("a = \"\\q\"\n"), Some((1, 6)));
}

#[test]
fn deep_nesting_is_an_error_and_not_a_crash() {
    for (open, close) in [
        ("[", "]"),
        ("(", ")"),
        ("{a=", "}"),
        ("-", ""),
        ("\"${", "}\""),
    ] {
        let text = format!("a = {}1{}\n", open.repeat(50_000), close.repeat(50_000));
        assert!(format(&text).is_err(), "{open}");
        let text = format!("a = {}1{}\n", open.repeat(40), close.repeat(40));
        assert!(format(&text).is_ok(), "{open}");
    }
    let blocks = format!("{}{}", "a {\n".repeat(50_000), "}\n".repeat(50_000));
    assert!(format(&blocks).is_err(), "blocks");
}

#[test]
fn signs_and_indexes_follow_brackets_and_numbers() {
    check("a = {-1=2}\nb = 1[0]\n", "a = { -1 = 2 }\nb = 1[0]\n");
}

#[test]
fn a_comment_behind_two_colons_keeps_its_space() {
    check("a = p:: /* c */ q(1)\n", "a = p:: /* c */ q(1)\n");
    assert_eq!(rejected("a = p::/* c */q(1)\n"), Some((1, 8)));
}

#[test]
fn every_level_of_a_nested_template_is_removed_at_once() {
    let text = format!("a = {}x{}\n", "\"${".repeat(30), "}\"".repeat(30));
    check(&text, "a = x\n");
}

#[test]
fn indentation_that_needs_too_much_space_is_an_error() {
    let lines = "#\n".repeat(300_000);
    let text = |depth| format!("{}{lines}{}", "a {\n".repeat(depth), "}\n".repeat(depth));
    assert_eq!(rejected(&text(120)), Some((1, 1)));
    assert_eq!(rejected(&text(60)), None);
}

#[test]
fn alignment_that_needs_too_much_space_is_an_error() {
    let long = "n".repeat(1_000_000);
    let short = (0..65).fold(String::new(), |text, at| format!("{text}a{at} = 1\n"));
    assert_eq!(rejected(&format!("{long} = 1\n{short}")), Some((1, 1)));
    assert_eq!(rejected(&format!("{long} = 1\n\n{short}")), None);
}

#[test]
fn a_byte_order_mark_is_not_part_of_the_code() {
    check("\u{feff}", "");
    check("\u{feff}\n", "\n");
    check("\u{feff}a=1\r\n", "a = 1\r\n");
}
