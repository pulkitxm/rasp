# Formatting of CSS, SCSS, Less, HTML, Vue, Svelte and Astro

Base: `c1f7ce4673daa4e6a937c5eea334bd3651c401fd` (#982), merged with `train-ci-parts` at `f0d11bc`, because `main` did not hold #982 yet.

rasp was run as a user would on 115 public projects (110 of them hold files of these languages that Prettier does not ignore), each with its own configuration, and compared with Prettier 3.10.3, prettier-plugin-svelte 4.2.0 and prettier-plugin-astro 1.1.2.
Beyond the layout, the output was checked for its meaning: the styles were compiled with Sass 2.3.0 and Less 4.9.1, the components with the compilers of Vue 3.5.48, Svelte 5.61.1 and Astro 4.0.0, and random pages were rendered in Chromium, where the text that is shown and the size of the boxes were compared before and after formatting.

Eight faults were found. Seven are fixed on the branch, one commit each. The eighth is in a file of another area, see "For others". All seven changed what a browser or a compiler makes of the file.

## Faults and fixes

| # | Fault | Same in Prettier | Test |
|---|---|---|---|
| 1 | SCSS: `'#{'\''}'` was printed as `"#{"\""}"`. The quotes changed inside the interpolation too, so the compiled text changed. Two files of sass-spec compiled to other CSS | no, rasp only | `fmt_scss_interpolated_quotes` |
| 2 | SCSS: in `@supports (--a: b // c` with the `)` on the next line, the `)` moved behind the `//` comment, and the file no longer compiled | no, rasp only | `fmt_css_supports_comments` |
| 3 | CSS, SCSS, Less: in `.\61` + line break + ` b` one white space ends the escape and the next one separates the two selectors. Only one space was left, so the selector became `.ab` | yes | `fmt_css_escape_ends` |
| 4 | Astro, and Vue with `vueIndentScriptAndStyle`: `<style lang="sass">` was indented, and Sass rejects a first line that is indented | yes | `fmt_sass_blocks` |
| 5 | HTML: `x<b><textarea>` got a space between `x` and the box, and `</textarea> </b><i>y` lost the one in front of `y` | yes | `fmt_markup_control_gaps` |
| 6 | Vue: the space beside a `<select>` became a line break between two elements, and Vue removes such a line break | yes | `fmt_markup_control_gaps` |
| 7 | Astro: a comment that ends a line lost the space in front of it and behind it | no, rasp only | `fmt_astro_html_gaps` |

Faults 3 to 6 are now deliberate differences from Prettier and stand in DIVERGENCES.md.

## Results before and after

`before` is the base commit, `after` is the branch.

| Set | Files compared | Same before | Same after | Different before | Different after | Kept before | Kept after |
|---|--:|--:|--:|--:|--:|--:|--:|
| 115 projects, own configuration | 39,643 | 37,939 | 37,939 | 634 | 634 | 700 | 700 |
| Test files of Astro and Svelte | 7,201 | 7,002 | 7,000 | 62 | 62 | 7 | 9 |

No file of the 115 projects changed between before and after: the faults come from the test suites and from the random pages, not from these projects. Five files of the Astro and Svelte suites changed, all as intended (faults 3 and 4).

- **Kept**: rasp leaves the file as it is. Most are in folders that rasp leaves out by default, such as `dist` and `vendor`.
- **Prettier refused**: 111 files are refused by both or left by rasp, and 241 are refused by Prettier but formatted by rasp.
- 18 files had no configuration that Prettier could load. 4,245 files are in `.prettierignore`; rasp formatted none of them.
- No file changed again on a second run.

| Language | Same | Different | Kept |
|---|--:|--:|--:|
| Vue | 13,982 | 15 | 2 |
| Svelte | 10,153 | 11 | 2 |
| HTML | 5,286 | 535 | 167 |
| SCSS | 3,836 | 21 | 64 |
| CSS | 2,815 | 19 | 419 |
| Astro | 1,468 | 18 | 0 |
| Less | 399 | 15 | 46 |

| Check of the meaning | Before | After |
|---|---|---|
| sass-spec, 15,329 files: no longer compile, or compile to other CSS through a fault of rasp | 3 | 0 |
| The 21 hand-written Astro pages with comments, built with Astro 7: pages that show other text | 11 | 0 |
| 400 random Astro pages with comments in Chromium: different | 10 | 6 |
| 300 random Astro pages each with `compressHTML` true and false: different | not run | 0 |
| 1,500 random HTML pages with form fields in Chromium: different | not run | 3 |
| 900 random Vue pages in Chromium: different | not run | 4 |

What still differs is under "Known differences".

## Known differences

None of these was changed on the branch.

- **Layout of template code in HTML** (django, hugo, bulma, mkdocs-material and others): rasp keeps `{% %}` and `{{ }}` tags as written, as DIVERGENCES.md says. This is most of the 535 HTML files.
- **Missing end tags** (mdn/learning-area, yegor256/tacit): for `<p>` without an end tag, Prettier prints a `</p>` and rasp does not. The page is the same.
- **SCSS quotes beside fault 1**: when a string holds an escaped quote inside an interpolation, Prettier leaves the quotes of the whole declaration as they are. rasp leaves only that string and prints the others with the preferred quote. The compiled text is the same.
- **SCSS `if(sass(...))`, `+ "%"` in an interpolation, a trailing `//` after a map entry** (tabler, material-design-lite, coreui): layout only.
- **Hidden or empty block elements that touch text** (`1<pre hidden></pre>a`), a form inside a form, and `<wbr>` before a line break: the browser check shows another space after formatting. Prettier does the same.
- **Astro**: a comment as the first child of an inline element, followed by a space and an element that is broken over lines, gets `{" "}`, although Astro 7 drops that space. Prettier does the same. The six random pages that still differ are of this kind, hold a form inside a form, or differ in white space inside an `<svg>`.
- **sass-spec**: 55 files compile to CSS that differs in the spaces of a custom property or in something that Sass itself treats oddly.
- **Refused with an error, from the parsers outside this repository**: `@function fooBar {`, Less `$@p`, and an end tag without a start in a table (Leaflet `tile-events.html`). The file stays untouched and is named.
- **microsoft/vscode `webview/browser/pre/index.html`**: see "For others".

## For others

**`src/fmt/template.rs`: a script is left unformatted without a word when two JSDoc types look like one template tag.** `{{` in the first comment is paired with `}}` in a later one, the code between them is hidden as a tag, the rest no longer parses, and the script stays as written. `rasp fmt --check` says that nothing needs formatting. The meaning of the page does not change.

```sh
cat > a.html <<'EOF'
<script>
  f( 1);
  const d = {
    /** @type {{ a: string } | undefined} */
    s: 1,
  };
  /** @param {A & { b?: number }} event */
  function g(event) {}
</script>
EOF
rasp fmt --check   # 0 files need formatting; Prettier 3.10.3 prints f(1);
```

Found in microsoft/vscode, where a script of about 1,000 lines is concerned. `Tags::end` takes the next `}}` as the end, whatever stands between.

## Checks

All of these ran on Linux on the branch with `train-ci-parts` at `f0d11bc` merged. `train-ci-parts` got one more commit, `4773365`, during the last tests. It touches `rasp watch` and the memory limit of `rasp-write`, no file of this area, and is not merged.

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: pass.
- `cargo check --all-targets --target x86_64-pc-windows-msvc`: passes. The container has no C compiler for Windows, so a stand-in that writes empty objects took its place. The Rust code is checked, the C code of dependencies is not.
- The six test files that were touched pass. The nine new tests that belong to a fix all fail with the program of the base commit. Each file passed 30 times out of 30, with the six test programs and 10 busy processes at the same time on 4 cores.
- All tests of the workspace: 712 test programs, three at a time, and the doc tests. 8,832 tests pass, 97 fail, in 16 programs. None of them is about this area:
  - 12 `deadcode_*` programs and `oxlint_parity`: `knip`, `vulture` and `oxlint` are not installed here.
  - `grep_parity` and `ruff_parity`: the container has ripgrep 14.1.0 and ruff 0.16.9, and the tests are made for 16.0.0 and 0.17.7.
  - `file_changed_while_running`: one test sends SIGHUP, which `nohup` made every child ignore. Without `nohup` all 8 tests pass, three times out of three.
- The parity tests for this area ran against Prettier 3.10.3 and the official plugins for Svelte and Astro, and pass.
- As a user that is not root: `honest_files` (26 tests), `fmt_unchecked` (23), `scoped_files` (5), `java_closed_files` (4), `ci_linters` (19), `daemon` (31), `hostile_trees` (4) and `buf_folders` (12) pass. Of `watch`, 76 pass and 3 fail because that user has no `cargo`; they pass as root.
- `scripts/bench.py count`, built as in the job "No command gets slower", base `f0d11bc`: passes. No command needs more than 0.1% more instructions, and the program grows by 1,744 bytes.

## What could not be tried

- macOS and Windows.
- `eval/markup.py`, the job of `.github/workflows/markup-parity.yml`, was not run; the comparison above takes its place.
- The packages of most of the 115 projects were not installed. A configuration that needs a missing package counts as "no configuration".

## Projects

"Other" counts the files that Prettier refused or for which it could not load a configuration. Files that Prettier ignores are not counted, so a row of zeros is a project whose files are all ignored. `withastro/compiler` was cloned too, but held no file to compare.

| Project | Commit | Same | Different | Kept | Other |
|---|---|--:|--:|--:|--:|
| adityatelange/hugo-PaperMod | 2ede2cdb9cdb | 23 | 19 | 5 | 15 |
| angular/angular | 70ea353a4767 | 726 | 0 | 0 | 3 |
| angular/components | 142972f355c7 | 0 | 0 | 0 | 0 |
| animate-css/animate.css | 3f8ab233dbbd | 103 | 0 | 0 | 0 |
| ant-design/ant-design | 558daae1dc69 | 3 | 0 | 0 | 0 |
| appwrite/console | 843f17e6e0eb | 900 | 0 | 0 | 0 |
| argyleink/open-props | f39ab7c377a0 | 85 | 0 | 0 | 0 |
| bitwarden/clients | 6fdd01bf2bdc | 899 | 0 | 0 | 0 |
| bootstrap-vue-next/bootstrap-vue-next | d25d6f286b5e | 899 | 0 | 0 | 0 |
| Budibase/budibase | 95957281bd09 | 898 | 0 | 0 | 0 |
| buefy/buefy | 15dada212861 | 536 | 0 | 0 | 0 |
| carbon-design-system/carbon-components-svelte | 4f5b523b1419 | 865 | 2 | 33 | 0 |
| chrismwilliams/astro-theme-cactus | a6f7485cf89d | 33 | 0 | 0 | 0 |
| ckeditor/ckeditor5 | af6bc576ebc9 | 811 | 69 | 0 | 20 |
| ColorlibHQ/AdminLTE | 3bd60e3e60d5 | 264 | 1 | 8 | 0 |
| coreui/coreui | 406b2fa55b4e | 198 | 6 | 7 | 0 |
| cypress-io/cypress | 6e67245b3459 | 0 | 0 | 0 | 0 |
| delucis/astro-netlify-cms-starter | b11180fd1c6f | 10 | 0 | 0 | 0 |
| directus/directus | 7ef25318fc81 | 643 | 0 | 0 | 0 |
| discourse/discourse | 0251c030af58 | 702 | 0 | 0 | 0 |
| django/django | bb4be85f88aa | 193 | 80 | 16 | 49 |
| Dogfalo/materialize | 824e78248b3d | 0 | 1 | 0 | 138 |
| element-plus/element-plus | e15833238d36 | 899 | 1 | 0 | 0 |
| elk-zone/elk | 8b6ffc779891 | 269 | 0 | 0 | 2 |
| fomantic/Fomantic-UI | e36be886dc32 | 79 | 1 | 51 | 3 |
| FortAwesome/Font-Awesome | 14c65a3747d0 | 31 | 0 | 0 | 0 |
| foundation/foundation-sites | dc356c4b7d44 | 221 | 0 | 0 | 0 |
| gitlabhq/gitlabhq | d7b9a6176ab4 | 818 | 2 | 0 | 0 |
| gohugoio/hugo | 6db7f67a95e7 | 35 | 60 | 1 | 7 |
| google/material-design-lite | 85f29d30e648 | 202 | 9 | 0 | 3 |
| gradio-app/gradio | 9482133f6e64 | 621 | 2 | 0 | 0 |
| grafana/grafana | 135da22061b1 | 20 | 9 | 0 | 0 |
| h5bp/html5-boilerplate | 257742f715f4 | 0 | 0 | 0 | 0 |
| hakimel/reveal.js | e240e175232f | 22 | 3 | 0 | 0 |
| halo-dev/halo | fa2493a8eb28 | 537 | 0 | 0 | 0 |
| home-assistant/frontend | 3239b976e02b | 0 | 0 | 0 | 0 |
| huntabyte/bits-ui | adea426ca7af | 709 | 0 | 0 | 0 |
| huntabyte/shadcn-svelte | bca34ee5996d | 900 | 0 | 0 | 0 |
| immich-app/immich | 18a49e627ffd | 408 | 0 | 0 | 0 |
| ionic-team/ionic-framework | 5b7403003bd5 | 898 | 1 | 0 | 1 |
| jekyll/minima | 4de322363fca | 19 | 7 | 0 | 0 |
| jellyfin/jellyfin-web | 3f312646a972 | 183 | 0 | 0 | 0 |
| JetBrains/kotlin-web-site | 1c0bacf795bd | 182 | 0 | 2 | 0 |
| jgthms/bulma | 7e6e20c230b0 | 384 | 107 | 80 | 8 |
| kevquirk/simple.css | b9f70e17b7ba | 3 | 0 | 0 | 0 |
| Leaflet/Leaflet | 462326d476a6 | 81 | 10 | 1 | 4 |
| less/less.js | 713331655e43 | 387 | 28 | 25 | 46 |
| mastodon/mastodon | aa681189f3ef | 155 | 1 | 0 | 0 |
| mdn/content | b7f093034622 | 0 | 0 | 0 | 0 |
| mdn/css-examples | 51c8a0a871c4 | 566 | 0 | 0 | 0 |
| mdn/learning-area | 21973263ba85 | 179 | 6 | 0 | 0 |
| mearashadowfax/ScrewFast | 6e5be2404c07 | 110 | 0 | 0 | 0 |
| microsoft/vscode | 4b2e229d9eec | 627 | 2 | 66 | 13 |
| milligram/milligram | 5e56af462aea | 2 | 0 | 0 | 0 |
| n8n-io/n8n | 869534c3789d | 898 | 0 | 0 | 0 |
| necolas/normalize.css | fc091cce1534 | 1 | 1 | 0 | 0 |
| nextcloud/server | 49144f45f0f9 | 433 | 1 | 263 | 4 |
| nuxt/devtools | 415cf844ef4f | 163 | 1 | 0 | 0 |
| nuxt/nuxt.com | 93265ec1cb28 | 191 | 3 | 0 | 0 |
| nuxt/ui | e44cb12dea77 | 822 | 1 | 0 | 2 |
| onwidget/astrowind | 14e1a691f805 | 90 | 4 | 0 | 0 |
| open-webui/open-webui | 8f8ff29b4c6e | 898 | 2 | 0 | 0 |
| PanJiaChen/vue-element-admin | 6858a9ad6748 | 141 | 0 | 1 | 0 |
| picocss/pico | a07563ddc856 | 172 | 1 | 0 | 0 |
| pocketbase/pocketbase | 7f2773ec234b | 37 | 0 | 3 | 0 |
| primefaces/primeng | 5c6d5546288e | 25 | 0 | 0 | 0 |
| primefaces/primevue | 9e17144e9e37 | 877 | 0 | 0 | 0 |
| primer/css | e7ebac67e783 | 115 | 1 | 0 | 0 |
| quasarframework/quasar | 4c61d3cab007 | 896 | 1 | 3 | 0 |
| Rich-Harris/pancake | 70c153ed953e | 31 | 0 | 0 | 0 |
| RocketChat/Rocket.Chat | 689be010c1b4 | 160 | 0 | 0 | 1 |
| sahat/hackathon-starter | 99a006be250e | 3 | 0 | 0 | 0 |
| saicaca/fuwari | 6d39b0dec412 | 34 | 3 | 0 | 0 |
| sass/sass-spec | 281a59e76822 | 0 | 0 | 0 | 18 |
| satnaing/astro-paper | 217c4e3362aa | 35 | 0 | 0 | 0 |
| select2/select2 | 89ce9cc1cef8 | 22 | 0 | 2 | 0 |
| Semantic-Org/Semantic-UI | 597843ab84d5 | 72 | 0 | 47 | 3 |
| sindresorhus/github-markdown-css | 7f38dcb9054b | 8 | 0 | 0 | 0 |
| skeletonlabs/skeleton | 74aa89538258 | 900 | 0 | 0 | 0 |
| slab/quill | 539cbffd0a13 | 18 | 0 | 0 | 0 |
| slidevjs/slidev | d6246eaf5087 | 175 | 0 | 0 | 0 |
| squidfunk/mkdocs-material | e75166e5206f | 81 | 144 | 72 | 2 |
| sveltejs/kit | 023ad0dab3e7 | 795 | 0 | 1 | 2 |
| sveltejs/svelte.dev | 42b67cfdf56e | 535 | 0 | 0 | 0 |
| sveltejs/svelte | 2185d00b751f | 873 | 6 | 0 | 21 |
| swagger-api/swagger-ui | acef15d19421 | 55 | 0 | 0 | 0 |
| tabler/tabler | a9b1d58bbb5b | 808 | 9 | 0 | 0 |
| tailwindlabs/tailwindcss | 4a74dde2ee97 | 20 | 0 | 0 | 0 |
| thelounge/thelounge | 70db8bcb6faf | 77 | 0 | 0 | 0 |
| themesberg/flowbite-astro-admin-dashboard | 478b5ae818b3 | 47 | 2 | 0 | 1 |
| themesberg/flowbite-svelte | 85f20a048ec5 | 899 | 0 | 0 | 0 |
| TryGhost/Ghost | ffa3e39c1444 | 80 | 4 | 5 | 1 |
| tusen-ai/naive-ui | ce8dc4d8b8b3 | 900 | 0 | 0 | 0 |
| twbs/bootstrap | 1ad03a13b2e7 | 211 | 0 | 3 | 0 |
| ueberdosis/tiptap | f0b50fe11390 | 251 | 0 | 0 | 0 |
| uikit/uikit | c4b453680a0a | 1 | 0 | 0 | 0 |
| unovue/reka-ui | a08103f8d4f3 | 899 | 1 | 0 | 0 |
| unovue/shadcn-vue | 834601f3d2dc | 896 | 1 | 1 | 2 |
| vbenjs/vue-vben-admin | 1b296d3f6580 | 608 | 3 | 1 | 0 |
| vueComponent/ant-design-vue | 7483836f0ada | 760 | 1 | 0 | 0 |
| vuejs/core | 2f58b1377667 | 38 | 0 | 0 | 0 |
| vuejs/devtools | 6318f62d284a | 89 | 0 | 0 | 0 |
| vuejs/docs | f66b5825d64a | 82 | 0 | 0 | 0 |
| vuejs/pinia | 963a3cf4ec8b | 46 | 0 | 0 | 0 |
| vuejs/vitepress | 82705dd4c47e | 12 | 0 | 0 | 0 |
| vuetifyjs/vuetify | d43def8e0c23 | 899 | 1 | 0 | 0 |
| vueuse/vueuse | 84d6a53b046b | 221 | 1 | 0 | 1 |
| wagtail/wagtail | 3578701d1742 | 134 | 0 | 0 | 0 |
| webpro-nl/knip | 17f50d07b447 | 20 | 0 | 0 | 0 |
| windmill-labs/windmill | 331e733cc903 | 898 | 1 | 1 | 0 |
| withastro/astro | 828cedfc8053 | 64 | 0 | 0 | 0 |
| withastro/docs | ebc639ee5894 | 82 | 2 | 0 | 0 |
| withastro/starlight | 4958a7d78099 | 105 | 0 | 0 | 0 |
| WordPress/gutenberg | 9c08286a4861 | 887 | 11 | 2 | 0 |
| yegor256/tacit | b3128b495246 | 11 | 1 | 0 | 0 |

FIX READY 08bb279d879511e54f6d8ef9333026b61901e865
