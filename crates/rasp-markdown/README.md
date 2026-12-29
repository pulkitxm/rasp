# rasp-markdown

A copy of [markdown-rs](https://github.com/wooorm/markdown-rs) 1.0.0 by Titus Wormer (MIT, see `LICENSE`). It reads every text as the original does, which `tests/like_upstream.rs` compares. What is changed for rasp:

- the time grows with the length of a text and not with its square: the changes of a pass, the markers of emphasis, the labels of links and the definitions are each looked up instead of searched for from the start
- the features `serde`, `json` and `log` are removed
