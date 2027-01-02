#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const SOURCE: &str = "\
| Name        | Type    |
| ----------- | ------- |
| **_class**  | **int** |
| **\\_double** | **_**   |

**_one** two, **three _four** and __*five__

**_six_ seven**

*_eight* nine, [_ten](b) and ~~_eleven~~

**_twelve thirteen** and **fourteen_**

- **_fifteen**: sixteen
";

#[test]
fn bold_text_that_starts_with_an_underscore_gets_a_backslash() {
    assert_matches_prettier("a.md", SOURCE);
}
