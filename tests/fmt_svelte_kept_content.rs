#![allow(clippy::unwrap_used, reason = "tests")]

#[path = "support/svelte.rs"]
mod svelte;

use std::process::Command;

use svelte::{check, check_with_prettier};

const SAME_LINE: &str = r#"{ "bracketSameLine": true }"#;

#[test]
fn a_comment_on_its_own_line_stays_inside_the_braces() {
    for source in [
        "{#if a\n/* c */\n}\n  <p>x</p>\n{/if}\n",
        "{x\n/* c */\n}\n",
        "{@html x\n/* c */\n}\n",
        "{@render x()\n/* c */\n}\n",
        "{#each a\n/* c */\n as b}{b}{/each}\n",
        "{#each a as b (b\n/* k */\n)}{b}{/each}\n",
    ] {
        check("{}", source, source);
    }
    check(
        "{}",
        "<p a={b\n/* c */\n}>x</p>\n",
        "<p\n  a={b\n  /* c */\n  }\n>\n  x\n</p>\n",
    );
}

#[test]
fn a_comment_after_the_last_attribute_stays_in_the_tag() {
    check(
        SAME_LINE,
        "<b class=\"a\"\n/* c */\n>x</b>\n",
        "<b\n  class=\"a\"\n  /* c */\n>\n  x\n</b>\n",
    );
    check(
        SAME_LINE,
        "<C a={b}\n/* e */\n/><i>x</i>\n",
        "<C\n  a={b}\n  /* e */\n/><i>x</i>\n",
    );
    for config in ["{}", SAME_LINE] {
        check(
            config,
            "<pre>a <div a={b}\n/* c */\n></div> b</pre>\n",
            "<pre>a <div\n    a={b}\n    /* c */\n  ></div> b</pre>\n",
        );
    }
}

#[test]
fn an_unfinished_closing_tag_takes_nothing_with_it() {
    for source in [
        "<script>\nlet a\n</script\n\n<Widget name=\"x\" />\n<p   >text</p>\n",
        "<p   >text</p>\n<style>\na{ b:c }\n</style\n<!-- a long note -->\n",
        "<textarea>a</textarea\n<Widget   name=\"x\" />\n",
    ] {
        let project = tempfile::tempdir().unwrap();
        let file = project.path().join("a.svelte");
        std::fs::write(&file, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .args(["fmt", "--no-cache", "."])
            .current_dir(project.path())
            .output()
            .unwrap();
        assert!(!output.status.success(), "{source}");
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("is not closed"),
            "{output:?}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
    }
    check(
        "{}",
        "<style>\na{ b:c }\n</style  \n>\n",
        "<style>\n  a {\n    b: c;\n  }\n</style>\n",
    );
}

#[test]
fn a_typed_constant_stays_as_written() {
    let source = "<script lang=\"ts\">\n  let b = 1;\n</script>\n\n{#if b}\n  {@const x: number = b*2}\n{/if}\n";
    check_with_prettier("{}", source, source);
}

#[test]
fn holes_in_the_default_of_a_pattern_are_counted() {
    check(
        "{}",
        "{#each a as [b = [1,,]]}{b.length}{/each}\n",
        "{#each a as [b = [1, ,]]}{b.length}{/each}\n",
    );
    check(
        "{}",
        "{#each a as [b = [,]]}{b.length}{/each}\n",
        "{#each a as [b = [,]]}{b.length}{/each}\n",
    );
}

#[test]
fn text_that_is_not_code_stays_as_written() {
    for source in [
        "<div>\n  <script type=\"text/template\">\n<div>hi</div>\n  </script>\n</div>\n",
        "<pre>\n\n\n</pre>\n",
        "<textarea>  </textarea>\n",
    ] {
        check("{}", source, source);
    }
    check_with_prettier(
        "{}",
        "<div>\n  <script type=\"text/javascript\">\na( )\n  </script>\n</div>\n",
        "<div>\n  <script type=\"text/javascript\">\n    a();\n  </script>\n</div>\n",
    );
}

#[test]
fn preformatted_text_keeps_every_line_break_around_blocks() {
    check(
        "{}",
        "<pre><code>{#each lines as line}\n{line}\n{/each}</code></pre>\n",
        "<pre><code\n    >{#each lines as line}\n{line}\n{/each}</code\n  ></pre>\n",
    );
    for source in [
        "<pre>x\n{#if a}\n  one\n    two\n{:else if b}\n <b>q</b>\n{:else}\n  z\n{/if}</pre>\n",
        "<pre>{#await p}\n  w\n{:then v}\n  {v}\n{/await}{#key a}\n k\n{/key}</pre>\n",
        "<pre>x<b>\n</b>y<C>\n</C></pre>\n",
    ] {
        check("{}", source, source);
    }
    check("{}", "<pre>\n</pre>\n", "<pre></pre>\n");
}

#[test]
fn a_line_comment_in_an_each_without_a_name_stays_in_its_brackets() {
    for source in [
        "{#each [1, 2 // c\n], i}{i}{/each}\n",
        "{#each f(a // c\n)}q{/each}\n",
    ] {
        check("{}", source, source);
    }
}

#[test]
fn an_ignored_element_without_a_closing_tag_stays_as_written() {
    let source = "<ul>\n  <!-- prettier-ignore -->\n  <li>b   c\n  <li>d</li>\n</ul>\n<ul>\n  <!-- prettier-ignore -->\n  <li>b   c\n</ul>\n";
    check("{}", source, source);
}

#[test]
fn the_value_of_an_empty_then_block_is_kept() {
    for source in [
        "{#await load() then value}{/await}\n",
        "{#await load()}wait{:then value}{/await}\n",
        "{#await load()}wait{:then value}{:catch error}{error}{/await}\n",
        "{#await load() then value}{:catch error}{error}{/await}\n",
    ] {
        check("{}", source, source);
    }
}

#[test]
fn a_page_that_preserves_whitespace_keeps_its_markup() {
    let markup = "\n\n\n<p>  a\n   b  \n\n\n é</p>  \n<b>c</b><i\n>d</i>{#if x}  <u>e</u>{/if}\n";
    for option in ["preserveWhitespace", "preserveWhitespace={true}"] {
        for config in ["{}", r#"{ "svelteSortOrder": "none" }"#] {
            check(
                config,
                &format!(
                    "<svelte:options {option} />{markup}<script>\nlet a=1\n</script>{markup}<!-- prettier-ignore -->\n<style>\na{{ b:c }}\n</style>  \n\n"
                ),
                &format!(
                    "<svelte:options {option} />{markup}<script>\n  let a = 1;\n</script>{markup}<!-- prettier-ignore -->\n<style>\na{{ b:c }}\n</style>\n"
                ),
            );
        }
        let bare = format!("{markup}<svelte:options   {option}/>{markup}");
        check("{}", &bare, &bare);
    }
    check_with_prettier(
        "{}",
        "<svelte:options preserveWhitespace={false} />\n<p>  a\n b</p>\n",
        "<svelte:options preserveWhitespace={false} />\n\n<p>a b</p>\n",
    );
}

#[test]
fn a_word_glued_to_a_keyword_is_an_error() {
    for source in [
        "{#if a}x{:else ifb   }y{/if}\n",
        "{#if a}x{:elsewhere}y{/if}\n",
        "{#await a}x{:thenb}y{/await}\n",
        "{#await a}x{:catche}y{/await}\n",
        "<p {@attachb   }>x</p>\n",
    ] {
        let project = tempfile::tempdir().unwrap();
        let file = project.path().join("a.svelte");
        std::fs::write(&file, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_rasp"))
            .arg("fmt")
            .current_dir(project.path())
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{source}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
    }
}
