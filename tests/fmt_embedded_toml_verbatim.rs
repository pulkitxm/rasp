#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const MARKDOWN: &str = "+++
title=\"x\"
list = [1,2]
+++

# Hi

```toml
[package]
name=\"x\"
version =  \"1.0\"
```

- item

  ```toml
  a=1
  ```
";

const VUE: &str = "<template><div/></template>

<docs lang=\"toml\">
a=\"x\"
</docs>
";

#[test]
fn toml_front_matter_and_code_blocks_in_markdown_print_as_written() {
    assert_matches_prettier("notes.md", MARKDOWN);
}

#[test]
fn toml_custom_blocks_in_vue_print_as_written() {
    assert_matches_prettier("page.vue", VUE);
}
