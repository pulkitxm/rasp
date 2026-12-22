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

## Java: the output is settled in one run

google-java-format 2.0.0 changes its own output when run again on some files. It re-indents the continuation of a long string it split, and it re-wraps some comments and doc comments. rasp repeats the formatting in memory until nothing changes and writes that result, so `rasp fmt` then `rasp fmt --check` passes.

With `style = "aosp"`, a long string argument is first split like this:

```java
        call(
                "the first part of a string that is too long for one line and the rest of it, which"
                    + " goes on",
                1);
```

and the second run of google-java-format, like the first run of rasp, gives:

```java
        call(
                "the first part of a string that is too long for one line and the rest of it, which"
                        + " goes on",
                1);
```

When the result never settles, rasp leaves the doc comments, then the long strings, of that file as they are, and formats the rest.
