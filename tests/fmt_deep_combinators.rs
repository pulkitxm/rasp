#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = r#"/deep/.a {
  b: c;
}
/deep/ .a {
  b: c;
}
>>> .a {
  b: c;
}
.a >>> .b {
  c: d;
}
.a>>>.b {
  c: d;
}
.a /deep/ .b, .a   /deep/.c {
  c: d;
}
.a/deep/.b {
  c: d;
}
.a {
  // it's a /deep/ comment
  /* and >>> another */
  background: url(/deep/a.png);
  content: ">>> /deep/ { }";
  /deep/ .b {
    c: d;
  }
  /deep/.b {
    c: d;
  }
  /deep/ div,
  /deep/div {
    c: d;
  }
  &/deep/.b:hover {
    c: d;
  }
  .b /deep/ .c > .d {
    c: d;
  }
  .b >>> .c > .d {
    c: d;
  }
  >>> .c {
    c: d;
  }
  & >>> .c .d {
    c: d;
  }
  > .c {
    c: d;
  }
}
"#;

const COMPONENT: &str = r#"<template>
  <div class="a"></div>
</template>

<style scoped>
.a >>> .b {
  color: red
}
</style>

<style scoped lang="scss">
.a >>> .b {
  color: red
}
.a {
  /deep/ .b {
    color: red
  }
}
</style>

<style scoped lang="less">
/deep/.b {
  color: red
}
</style>
"#;

#[test]
fn the_deep_combinators_of_vue_stay_as_written() {
    assert_matches_prettier("input.scss", SOURCE);
    assert_matches_prettier("input.less", SOURCE);
    assert_matches_prettier(
        "input.css",
        &SOURCE.replace("  // it's a /deep/ comment\n", ""),
    );
}

#[test]
fn selectors_with_empty_parentheses_are_formatted() {
    let names = [
        "deep", "global", "has", "host", "is", "local", "not", "slotted", "where",
    ];
    let rule = ".a {\n:NAME() {\nb:c}\n:NAME( ) .d,::NAME() {\nb:c}\n}\n";
    let source = names.map(|name| rule.replace("NAME", name)).concat();
    for extension in ["scss", "less", "css"] {
        assert_matches_prettier(&format!("input.{extension}"), &source);
    }
}

#[test]
fn the_deep_combinators_stay_as_written_in_vue_files() {
    assert_matches_prettier("input.vue", COMPONENT);
}
