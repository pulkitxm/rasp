#![expect(
    clippy::string_slice,
    reason = "the old code is kept as it was, and a panic fails the test"
)]

use std::ops::Range;

use super::super::markdown_lines::{FenceTracker, code_spans};
use super::{CLOSE, OPEN, code_blocks};
use crate::generate::Random;

fn old_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let open = OPEN.as_ref().unwrap();
    let close = CLOSE.as_ref().unwrap();
    let mut fences = FenceTracker::default();
    let mut start = 0;
    while let Some(rest) = text.get(start..).filter(|rest| !rest.is_empty()) {
        let line = rest.split_inclusive('\n').next().unwrap_or(rest);
        let end = start + line.len();
        if fences.covers(line) {
            start = end;
            continue;
        }
        let block = open
            .captures(line)
            .and_then(|tag| Some((tag.get(0)?.start(), tag.get(1)?)))
            .filter(|(at, _)| !code_spans(line).iter().any(|span| span.contains(at)))
            .and_then(|(at, name)| {
                let after = start + name.end();
                close
                    .captures_iter(&text[after..])
                    .find(|tag| {
                        tag.get(1)
                            .or_else(|| tag.get(2))
                            .is_some_and(|closed| closed.as_str() == name.as_str())
                    })
                    .and_then(|tag| Some(start + at..after + tag.get(0)?.end()))
            });
        start = block.map_or(end, |block| {
            let next = block.end;
            blocks.push(block);
            next
        });
    }
    blocks
}

const PIECES: [&str; 38] = [
    "{% highlight ",
    "{%- highlight js -%}",
    "{% code %}",
    "{% codeblock %}",
    "{% mermaid",
    "{{< highlight go >}}",
    "{{% code %}}",
    "{{<code",
    "{% highlights %}",
    "{% endhighlight %}",
    "{%- endhighlight -%}",
    "{% endcode %}",
    "{%endcodeblock%}",
    "{% endmermaid %}",
    "{{< /highlight >}}",
    "{{% /code %}}",
    "{{</ code>}}",
    "{% end",
    "highlight",
    "code",
    "%}",
    ">}}",
    "{%",
    "{{",
    "```",
    "```js",
    "~~~",
    "````",
    "`",
    "`",
    "> ",
    "  ",
    "\n",
    "\n",
    "\n",
    "\r\n",
    "a \u{e9} b",
    "\t",
];

#[test]
fn blocks_are_found_like_the_old_search_did() {
    let mut found = 0;
    for seed in 0..60_000 {
        let text = Random::new(seed).text(&PIECES, 40);
        let old = old_blocks(&text);
        assert_eq!(code_blocks(&text), old, "seed {seed}: {text:?}");
        found += old.len();
    }
    assert!(found > 10_000, "{found}");
}
