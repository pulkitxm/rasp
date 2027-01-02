# rasp-markdown

A copy of [markdown-rs](https://github.com/wooorm/markdown-rs) 1.0.0 by Titus Wormer (MIT, see `LICENSE`). It reads every text as the original does, except for the places named at the end, which `tests/like_upstream.rs` compares. What is changed for rasp:

- the time grows with the length of a text and not with its square: the changes of a pass, the markers of emphasis, the labels of links and the definitions are each looked up instead of searched for from the start
- plain bytes of a line are passed over at once, and a line is only tried as the head of a table when the line below can be its delimiter row
- `record` returns the events of a text, with what the rules for Markdown files need to know about it
- the features `serde`, `json` and `log` are removed
- a quote or list item directly below a table ends it, also when the text ends inside an open `<b` or `**`; 1.0.0 puts the table around the container there, and `to_mdast` panics. The results in `tests/like_github.rs` are those of GitHub
- a line of a table without a leading pipe can start with `#`, `$`, a backtick, `~`, `*`, `_`, `{`, `e` or `i`; 1.0.0 reads such a line as a paragraph. The results in `tests/like_github.rs` are those of GitHub
- a line directly below a closed list item, quote or footnote starts a paragraph that goes on in the next line; 1.0.0 forgets it, so a line with four spaces becomes code and `10)` a new list. It also counts the cells of a table wrong when a line with a pipe stands directly above the container. The results in `tests/like_github.rs` are those of GitHub
- a quote or list item directly below a paragraph can start with indented code; 1.0.0 reads `>     code` there as text. The results in `tests/like_github.rs` are those of GitHub
- a list item directly below an unclosed code block or comment of the item before it stays in the same list; 1.0.0 starts a second list inside the first. The results in `tests/like_github.rs` are those of GitHub
- an address such as `http://example.com/**a**` is text while a square bracket is open, so the text of a link can have strong parts; 1.0.0 reads the address as a whole. The results in `tests/like_github.rs` are those of GitHub
