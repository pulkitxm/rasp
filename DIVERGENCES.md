# Divergences

Places where `rasp fmt` deliberately prints something other than the formatter it otherwise matches, because matching it would change what the code does or renders.

## Astro: text inside a component keeps its edge whitespace

prettier-plugin-astro 1.1.2 lays out a component's direct text like element text: it drops whitespace at the edges and joins lines. Astro passes that text to the component's slot as written, so the plugin's layout changes the rendered page. rasp keeps a line break wherever the source has whitespace at an edge, and keeps text glued to a tag glued.

With a component `I` that renders `<em><slot /></em>`, and the source:

```text
<p>Read the<I>
  docs
</I>today.</p>
```

which renders `<p>Read the<em>\n  docs\n</em>today.</p>` and reads "Read the docs today.":

prettier-plugin-astro prints the following, which renders `<p>Read the<em>docs</em>today.</p>` and reads "Read thedocstoday.":

```text
<p>
  Read the<I>docs</I>today.
</p>
```

rasp prints the following, which renders `<p>Read the<em>\n    docs\n  </em>today.</p>` and still reads "Read the docs today.":

```text
<p>
  Read the
  <I>
    docs
  </I>
  today.
</p>
```

Checked with `astro build` on Astro 7.4.14.

## Markdown: a code span line that would open a block stays indented

Prettier 3.10.3 prints the later lines of a code span without the indentation of the list or quote around it, so each run moves such a line further to the left. Once it is far enough left, a line that starts like a list item, a heading or another block is no longer part of the code span. rasp keeps the indentation of those lines and moves the others where repeated runs of Prettier put them.

With the source:

```text
- a `b(
      - c)` d
```

which renders one item, Prettier prints the following on its second run, which renders a list inside the item:

```text
- a `b(
  - c)` d
```

rasp prints the source as it is.

## Rust: files that rustfmt would damage are left alone

rustfmt 1.11.0 deletes some code and comments that it does not print. rasp compares the tokens and the comments before and after, and leaves the file as it was when one is missing. It names the place, so you can move the comment or put `#[rustfmt::skip]` on the item. For example, rustfmt turns this:

```rust
unsafe mod inner;
macro_rules /* why */ ! name { () => {} }
```

into this:

```rust
mod inner;
macro_rules! name {
    () => {};
}
```

`crates/rasp-rustfmt/PARITY.md` lists every kind of damage that was found.

## Rust: one run is enough

For a few files, a second run of rustfmt changes its own output. rasp formats such a file until nothing changes, so it prints what rustfmt prints after its last run.

## Rust: a file that opts out keeps its line endings

With `#![rustfmt::skip]` or `disable_all_formatting = true`, rustfmt still turns Windows line endings into Unix ones when it reads from standard input. rasp leaves the file untouched.
