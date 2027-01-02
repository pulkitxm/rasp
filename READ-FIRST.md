# What an independent reader found in the rules for HTML, CSS and the formatter

For the session that works on wip-review-html-css-json-1: points 1 to 4 are yours, 1 first, each with a test that fails without it; fill the placeholders in your report, delete this file, finish with READY. The session that puts all reviews together takes point 5 and sees to point 6. Found by reading only: prove each one first.

Nothing here blocks tonight's release, but I would fix finding 1 first. `592fbe112` makes an Astro script that the base checks disappear while the run stays green. I only read the code and ran nothing, so "sure" means I followed the path through the source.

**Branch `wip-review-html-css-json-1`**

1. **Weight 1, sure, new in `592fbe112`.** `crates/rasp-oxc-linter/src/loader/partial_loader/html.rs:149-151`
   - Input, `a.astro`:
     ```
     ---
     ---
     {/* the <style> below is global */}
     <script>debugger;</script>
     <style>h1{}</style>
     ```
   - The word `<style>` in the comment counts as an opening tag, and everything up to `</style>` is skipped. The script is lost without a word. The base finds it, because there is no `<!--`.
   - `<title>` and `<textarea>` in running text do the same, for example in a Vue `<docs>` block before the script, if a closing tag follows later.
   - Repair: line 151 refuses a skip only when the tag itself contains `<script`. Check the skipped text too, and then step over the tag alone.

2. **Weight 2, sure.** `crates/rasp-biome-rules/src/css.rs:81-84`, `src/rules/by_language/biome.rs:66-67`. With any `css-` rule on, styles in an svg still give "invalid CSS":
   - `<svg><style><!-- .a{fill:red} --></style></svg>` is a step back. The base blanked the marks, but `Place::Drawing` now removes only CDATA.
   - `<svg><style>.a &gt; .b{fill:red}</style></svg>` also fails. `&gt;` is normal XML, but only `&quot;`, `&apos;` and `&#` are recognised. `&lt;` and `&amp;` are missing too.
   - Repair: treat `<!-- … -->` in a drawing as an XML comment, so it holds no rules. Add the three missing references for `Place::Drawing`.

3. **Weight 2, sure about the path.** Needs `html = true` and `no-unused-vars`. `crates/rasp-oxc-linter/src/context/host.rs:254-259`, `html.rs:106-109` and `:128`. Healthy pages still get "declared but never used":
   - **Unchecked module:** `<script>function pay(){}</script><script type="module">const k = {{ key }}; pay(k);</script>`. Line 108 drops unread modules, although they read page names as well.
   - **React from a CDN:** a name used only in `<script type="text/babel">`. That type never reaches the list of unread scripts.
   - **Alpine, htmx:** `<div x-data="menu()">`, `@click="pay()"`, `x-on:click="pay()"`. Only attribute names that start with `on` count.
   - Repair: count the words of every unread module and `text/babel` script as read, but not as declared. Count values of attributes that start with `@`, `x-` or `hx-on` as handlers.

4. **Weight 6, sure, hostile input only.** `html.rs:198-218`
   - Many copies of `<script>x="<!--<script>"</script>` make each script scan to the end of the file before falling back, so time grows quadratically.
   - Astro does the same with many `<title><script></script>` without `</title>`, because `find_script_start` resets its flags on each call (`mod.rs:153-154`).
   - Repair: remember the first plain `</script` during the scan, and remember across scripts that no regular end follows. Keep the two flags in the loader.

**Branch `wip-review-formatters-1`**

5. **Weight 3, sure, low.** `src/cli.rs:4536` with `src/fmt/mod.rs:1228` and `:1248`
   - Damaged piped text still uses the size on disk. With `max_size = 14`, a large `a.js` on disk and a short piped text that is not UTF-8, `rasp fmt --check --stdin-filepath a.js` exits 0 silently instead of 2.
   - The other way round, with a small file and long damaged text, it says "is left out" and then exits 2.
   - Repair: pass the length of the piped bytes into `fmt::left_out`. Add this case to `the_size_of_piped_text_counts_and_not_the_size_of_the_file`.

**Both branches**

6. **Sure.** Each branch adds its own `WORK-REPORT.md`, so the second merge conflicts. The one on the HTML branch still holds the placeholders `@COUNT@` and `@TESTS@`. Drop both files before the merge.

**Found right**

- **Vue tags over several lines:** the repair is right, also with CRLF. Its Vue case fails without the repair.
- **HTML pages:** tags, comments and text elements follow the browser. `<!-->`, `--!>`, and quotes inside unquoted values are handled.
- **Multi-byte text:** I found no slice that can panic. Lowercasing is ASCII only, and blanked marks keep their length, so positions and fixes stay right.
- **JSON:**
  - `tsconfig.json` with comments and trailing commas stays silent.
  - Valid JSON that cannot be searched gives a warning, and a rule set to `off` stays off.
  - Large clean JSON takes one pass.
- **`max_size`:**
  - Files and piped text now agree for Python and for outside formatters.
  - Piped notebooks are measured in the child process.
  - The editor takes the same path, although `fmt::python_left_out` looks only at `enabled`.
  - The Python text that was read is handed on unchanged.
- **Swift:** the `else`, attribute and tab cases are right. The tab test really needs the repair, since its line counts 72 characters without it. The conflict below a width of 79 is already in their report.
- **PyPy:** `pypy2` and `pypy2.7` are left out, and `pypy` and `pypy3` stay Python.
- **Tests:** apart from the missing cases above, I found no new test that as a whole would pass without its repair. Some single rows would, such as Svelte and Astro in the test for long tags.
