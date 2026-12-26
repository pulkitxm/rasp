#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;

use formatted::formatted;

#[test]
fn parens_that_close_a_line_comment_stay_in_an_interpolation() {
    let kept = "<template>\n  <p>\n    {{\n      (a // c\n      )\n    }}\n  </p>\n</template>\n";
    assert_eq!(formatted("a.vue", kept), kept);
    let call = "<template>\n  <p>\n    {{\n      f(\n        a // c\n      )\n    }}\n  </p>\n</template>\n";
    assert_eq!(
        formatted(
            "a.vue",
            "<template>\n  <p>{{ (f(a // c\n)) }}</p>\n</template>\n"
        ),
        call.replace("a // c", "a, // c")
    );
}

#[test]
fn a_line_comment_that_code_follows_does_not_move_to_the_end() {
    for kept in [
        "<template>\n  <p>\n    {{\n      total / // cents\n      100\n    }}\n  </p>\n</template>\n",
        "<template>\n  <p>\n    {{ ok && (a // b\n) }}\n  </p>\n</template>\n",
        "<template>\n  <p\n    :style=\"({ k: a }// b\n)\"\n  >\n    c\n  </p>\n</template>\n",
        "<template>\n  <p\n    v-if=\"(a // c\n)\"\n  >\n    x\n  </p>\n</template>\n",
    ] {
        assert_eq!(formatted("a.vue", kept), kept);
    }
}

#[test]
fn an_interpolation_never_ends_at_brackets_that_formatting_joins() {
    for code in [
        "`a ${function () { return b } } c`",
        "`a ${() => { b } }`",
        "`a ${class { b() {} } }`",
    ] {
        let page = format!("<template>\n  <p>{{{{ {code} }}}}</p>\n</template>\n");
        assert_eq!(formatted("a.vue", &page), page);
    }
}
