#![cfg(feature = "js")]

#[path = "support/formatted.rs"]
mod formatted;

use formatted::formatted;

fn page(attribute: &str) -> String {
    format!(
        "<script setup lang=\"ts\">\nconst save = () => {{}};\n</script>\n\n<template>\n  <b {attribute}>x</b>\n</template>\n"
    )
}

#[test]
fn a_cast_that_vue_calls_keeps_its_parentheses() {
    for (attribute, expected) in [
        ("@click=\"(save as any)\"", "@click=\"(save as any)\""),
        ("@click=\"( a.b   as any )\"", "@click=\"(a.b as any)\""),
        (
            "v-on:click=\"(a[0] satisfies F)\"",
            "v-on:click=\"(a[0] satisfies F)\"",
        ),
        ("@click=\"(a?.b as any)\"", "@click=\"(a?.b as any)\""),
        (
            "@click=\"((a! as any) as F)\"",
            "@click=\"(a! as any as F)\"",
        ),
        ("@click=\"(save() as any)\"", "@click=\"save() as any\""),
        ("@click=\"(a?.b() as any)\"", "@click=\"a?.b() as any\""),
        ("@click=\"save as any\"", "@click=\"(save as any)\""),
        ("@click=\"() => (a as any)\"", "@click=\"() => a as any\""),
        ("@click=\"(a as any).b\"", "@click=\"(a as any).b\""),
        (":title=\"(a as any)\"", ":title=\"a as any\""),
        ("v-if=\"(a as any)\"", "v-if=\"a as any\""),
    ] {
        assert_eq!(formatted("a.vue", &page(attribute)), page(expected));
        assert_eq!(formatted("a.vue", &page(expected)), page(expected));
    }
}
