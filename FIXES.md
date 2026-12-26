# Formatting of Markdown, MDX, YAML, JSON, JSON5, TOML and GraphQL (DOF)

Branch `docs-fmt-far`, started from `c1f7ce4` (`train-ci-parts`), with the newest `train-ci-parts` (`4773365`) merged. #982 was not on `main` yet (`027838e`).

## In short

- 103 public projects, 250,144 files, against Prettier 3.10.3 and, for TOML, taplo (`@taplo/lib` 0.5.0, as `prettier-plugin-toml` 2.0.6 runs it).
- **YAML, JSON, JSON5, TOML and GraphQL: no value, comment or string changed in any project**, and none in 5,000 generated files each of YAML, TOML, JSON5 and GraphQL. No valid generated file was refused. In the projects, the only valid data file that rasp refuses for its syntax is `tests/valid/key/numeric-04.toml` of toml-test (`01.23 = true`).
- **Markdown and MDX: 17 faults, all repaired** (one more commit completes one of the fixes, one satisfies clippy). They hurt Home Assistant, Astro, Cloudflare, Hugo, Docker, MkDocs Material, ClickHouse and .NET pages.
- After `rasp fmt .`, `rasp fmt --check .` names only files that rasp refuses or protects (lockfiles, recorded output, credentials), in all projects.

## How it was compared

1. **The output**: every file formatted by rasp and by the reference tool with default options, compared byte by byte. The settings of the project were removed for this, and folders that rasp skips (`vendor`, `dist` and so on) got another name.
2. **The meaning**, before and after rasp: Markdown rendered with markdown-it and with GitHub's cmark-gfm, and pages of a MkDocs site with Python-Markdown and its usual extensions; MDX read with `@mdx-js/mdx` 3; YAML read with the npm package `yaml` (with comments) and with PyYAML; JSON by its tokens and comments; JSON5 by its value; TOML with Python's `tomllib`, with comments; GraphQL printed again by `graphql`.
3. **As a user**: `rasp fmt .` in the clone with the project's own settings, then `rasp fmt --check .`.
4. Every remaining difference in meaning was read by hand, as were the first differences of each kind in layout.
5. **Generated files**: pieces of the real pages in random order, shrunk to the smallest case, with default options, `proseWrap` `always` and `never`, and `tabWidth` 4.

6. Pages that the base commit and this branch format differently were compared for all projects but github/rest-api-description, which holds only JSON and YAML. The runs against Prettier and taplo for the table used builds from during the work; the later commits touch only Markdown.

## Results

A cell shows the number of files and, after the slash, how many differ from Prettier or taplo in layout. A difference in layout is no fault: most come from code blocks that rasp gives to the tool of the language (Python, shell, SQL, Go), from pages that rasp leaves alone, and from the points in `DIVERGENCES.md`.

*Repaired* counts the files that the base commit and this branch format differently. The last column counts, among those, the pages whose meaning rasp changed, with the base commit and with this branch.

| Project | Commit | md | mdx | yaml | json | toml | graphql | Repaired | Page changed before → after |
|---|---|---|---|---|---|---|---|---|---|
| actions/starter-workflows | e3c451d60f | 4 |  | 187 / 4 | 183 |  |  |  |  |
| angular/angular | 70ea353a47 | 1538 / 835 |  | 45 | 562 / 3 | 3 |  |  |  |
| ansible-collections/community.general | 2c956d21f7 | 20 |  | 1263 / 2 | 95 / 2 | 5 / 2 |  |  |  |
| ansible/ansible | c27ae0968d | 63 |  | 2124 / 9 | 180 / 3 | 8 / 1 |  |  |  |
| apache/druid | a0279da8ab | 328 / 35 | 2 | 58 | 253 | 2 |  |  |  |
| apache/spark | 62458a8a7e | 346 / 109 |  | 100 / 1 | 862 | 4 / 1 |  |  |  |
| apache/superset | d2a336d7f6 | 250 / 4 | 998 / 85 | 259 | 1259 | 5 / 1 |  | 1 |  |
| apollographql/apollo-server | a1803e74b8 | 32 | 49 / 7 | 10 | 44 | 2 / 1 |  |  |  |
| argoproj/argo-cd | cd01919368 | 516 / 149 |  | 2915 / 23 | 97 | 1 |  |  |  |
| artsy/eigen | ae6187a453 | 75 |  | 50 | 57 |  | 2 |  |  |
| astral-sh/uv | 26bb5c78b0 | 208 / 3 |  | 67 | 20 | 413 / 14 |  |  |  |
| babel/babel | 47844bcdf6 | 218 / 3 |  | 24 | 10373 / 48 |  |  |  |  |
| backstage/backstage | 61555f3f9f | 2098 / 627 | 117 / 1 | 829 | 426 | 1 |  | 4 | 4 → 4 |
| bevyengine/bevy | e715d2d183 | 239 |  | 20 | 3 | 114 / 5 |  |  |  |
| ClickHouse/clickhouse-docs | 89036285e3 | 8539 / 1235 | 817 / 153 | 77 / 1 | 340 |  |  | 27 | 8 → 0 |
| cloudflare/cloudflare-docs | f49b5fc508 | 249 / 19 | 10333 / 1345 | 694 | 368 | 1 / 1 |  | 424 | 1 → 0 |
| dart-lang/site-www | 415e411927 | 362 / 49 |  | 88 | 10 |  |  | 1 |  |
| denoland/docs | d80c71ec75 | 413 / 22 | 3 / 1 | 48 | 20 |  |  |  |  |
| dgraph-io/dgraph | 6c1f2b6423 | 28 |  | 118 | 57 |  | 147 / 4 |  |  |
| docker/docs | 5103ce13ce | 1338 / 103 |  | 708 | 22 | 2 / 1 |  | 9 |  |
| donnemartin/system-design-primer | ae9bbd7b02 | 23 / 11 |  | 1 | 1 |  |  |  |  |
| dotnet/docs | 25862682b8 | 13991 / 1761 |  | 189 / 1 | 209 |  |  | 4 | 4 → 0 |
| EbookFoundation/free-programming-books | 00cc906a16 | 218 / 5 |  | 11 | 1 |  |  |  |  |
| elastic/detection-rules | ac02ecf0d4 | 219 / 13 |  | 38 | 265 | 2818 / 19 |  |  |  |
| elastic/docs-content | cf15065f4e | 3238 / 440 |  | 76 / 2 | 2 |  |  | 2 | 1 → 1 |
| electron/electron | 54b8578b4d | 336 / 9 |  | 86 | 165 |  |  |  |  |
| eslint/eslint | 1f911d79da | 423 / 6 |  | 54 | 101 | 2 |  |  |  |
| ethereum/EIPs | ab15ef2315 | 1066 / 172 |  | 21 | 47 | 5 / 1 |  |  |  |
| ethereum/ethereum-org-website | 26880cd95b | 8363 / 463 | 2 | 47 / 1 | 22578 | 2 |  |  |  |
| exercism/python | c4eebb0e08 | 933 / 213 |  | 16 | 385 | 143 |  |  |  |
| facebook/docusaurus | a6c9d9316f | 248 / 1 | 1401 / 55 | 123 | 352 | 2 / 1 |  |  |  |
| facebook/react-native-website | 5c0e3fe153 | 3047 / 44 | 175 / 2 | 4 | 30 | 1 / 1 |  | 1 |  |
| fastapi/fastapi | a2041abbd9 | 1747 / 80 |  | 40 | 2 | 1 / 1 |  |  |  |
| flutter/website | a7db6b4921 | 1281 / 40 |  | 216 | 9 |  |  | 1 |  |
| gatsbyjs/gatsby | 40e8760a61 | 904 / 6 | 77 / 2 | 21 | 470 | 2 | 4 |  |  |
| github/docs | 4810584fb4 | 7763 / 183 |  | 605 / 2 | 2042 |  | 7 | 3 | 3 → 0 |
| github/rest-api-description | 969698b2f8 | 18 |  | 217 / 4 | 206 |  |  |  |  |
| gitleaks/gitleaks | 5f6ec56cfa | 13 / 1 |  | 8 | 5 / 2 | 52 |  |  |  |
| gohugoio/hugo | 6db7f67a95 | 1030 / 139 |  | 17 | 10 | 6 / 1 |  | 3 | 2 → 0 |
| gohugoio/hugoDocs | a1dfa6c6bf | 1050 / 132 |  | 9 | 5 | 6 / 1 |  | 3 | 2 → 0 |
| grafana/grafana | 135da22061 | 1119 / 7 | 123 / 3 | 424 / 1 | 1540 / 17 | 9 |  |  |  |
| grafana/loki | 15cd7ac5ec | 831 / 123 |  | 467 / 6 | 82 | 13 |  |  |  |
| graphql/graphql-js | 8a3febf159 | 12 | 50 / 2 | 8 | 43 |  | 2 |  |  |
| hashicorp/terraform | ff79b3b490 | 44 / 4 |  | 67 | 418 / 22 |  |  |  |  |
| hashicorp/vault | 8daa387cc4 | 57 / 6 |  | 93 / 1 | 62 |  |  |  |  |
| hasura/graphql-engine | 15af404206 | 318 / 8 | 711 / 189 | 2195 / 21 | 1715 / 29 | 56 / 6 | 432 | 1 |  |
| helix-editor/helix | ffcec2edeb | 50 / 1 |  | 9 | 4 | 242 / 66 |  |  |  |
| helm/helm-www | 25911ba879 | 1703 / 118 | 205 / 13 | 9 | 101 | 2 / 1 |  |  |  |
| home-assistant/home-assistant.io | f13a3239a5 | 4454 / 378 |  | 78 / 1 | 1623 | 2 |  | 2808 | 5 → 3 |
| istio/istio.io | 4f82b27631 | 3913 / 1114 |  | 200 | 74 | 6 |  |  |  |
| jdx/mise | 682173a579 | 1034 / 2 |  | 55 | 124 / 1 | 1112 / 21 |  |  |  |
| jekyll/jekyll | 97c3bdc822 | 316 / 13 |  | 46 / 1 | 7 | 1 |  |  |  |
| jestjs/jest | 9284e9fa20 | 434 |  | 25 | 591 | 2 |  |  |  |
| json5/json5 | 6d21f2f86f | 7 |  | 2 | 6 |  |  |  |  |
| jupyter-book/mystmd | 171a7ff3aa | 425 / 13 |  | 250 | 195 | 3 / 1 |  | 1 | 1 → 0 |
| kubernetes-sigs/kustomize | 5fcaa5b446 | 254 / 22 |  | 220 / 14 | 13 | 3 |  |  |  |
| kubernetes/ingress-nginx | dbb11b92dd | 274 / 35 |  | 214 | 19 |  |  |  |  |
| kubernetes/kubernetes | 83ac48fc3a | 605 / 16 |  | 6764 / 13 | 1238 | 1 |  |  |  |
| kubernetes/website | 6f9a3cc0da | 9193 / 1378 |  | 2311 / 9 | 36 | 21 / 1 |  | 1 |  |
| mdn/content | b7f0930346 | 14844 / 37 |  | 61 | 20 |  |  |  |  |
| microsoft/TypeScript-Website | 0f42ac7330 | 371 / 14 |  | 13 | 80 |  |  |  |  |
| microsoft/vscode | 4b2e229d9e | 449 / 24 |  | 828 / 13 | 1150 / 11 | 10 |  |  |  |
| microsoft/vscode-docs | 98fd20ed40 | 899 / 23 |  | 9 | 90 |  |  |  |  |
| MicrosoftDocs/PowerShell-Docs | 7fc681d1cd | 3113 / 24 |  | 58 / 1 | 16 |  |  | 1 | 1 → 0 |
| NixOS/nixpkgs | 3b5a929eac | 598 / 26 |  | 57 | 679 / 1 | 98 / 1 |  | 4 |  |
| nodejs/node | c2dba96529 | 861 / 21 |  | 290 / 3 | 798 / 30 | 67 / 58 |  |  |  |
| nushell/nushell.github.io | 14c61f2a78 | 1782 / 9 |  | 6 | 3 | 1 / 1 |  |  |  |
| octokit/graphql-schema | 35101cbbe5 | 6 |  | 12 | 3 |  | 1 |  |  |
| open-telemetry/opentelemetry.io | 23cd343b87 | 2474 / 80 |  | 1235 | 9 | 3 / 2 |  | 1 | 1 → 0 |
| ossu/computer-science | 17275e47f3 | 22 / 1 |  | 2 | 1 |  |  |  |  |
| pingcap/docs | 5bf88c62b0 | 1594 / 97 |  | 50 | 24 |  |  |  |  |
| prometheus-community/helm-charts | 3e30b7f59c | 64 / 1 |  | 1067 / 2 | 10 |  |  |  |  |
| prometheus/docs | 2397028e2a | 140 / 2 |  | 6 | 4 | 1 |  |  |  |
| pydantic/pydantic | ebc393a05d | 110 / 54 |  | 29 | 8 | 20 / 3 |  | 2 | 2 → 2 |
| pypa/pip | 4a58567566 | 46 |  | 14 | 3 | 37 / 5 |  |  |  |
| python-poetry/poetry | 2537ed46f9 | 31 / 3 |  | 15 | 107 | 110 / 2 |  |  |  |
| quarto-dev/quarto-web | f5e71b175b | 224 / 36 |  | 87 | 149 | 3 |  | 1 | 1 → 1 |
| rails/rails | 3a4fc24cde | 136 / 3 |  | 210 | 9 |  |  |  |  |
| reactjs/react.dev | 3d9862bce9 | 253 / 86 |  | 11 | 10 |  |  |  |  |
| renovatebot/renovate | fa482c674a | 359 / 2 |  | 158 / 2 | 195 | 29 / 4 |  |  |  |
| rust-lang/book | 0dc9b6b273 | 477 / 2 |  | 4 | 2 | 576 / 6 |  |  |  |
| rust-lang/cargo | 02e765c49a | 245 / 6 |  | 11 | 25 | 686 / 10 |  |  |  |
| rust-lang/reference | e88e83147c | 154 |  | 3 | 1 | 14 / 1 |  |  |  |
| rust-lang/rfcs | 8d5464536b | 663 / 52 |  | 1 | 2 | 2 / 1 |  |  |  |
| saleor/saleor | 30e96205b5 | 29 / 3 |  | 170 / 128 | 25 | 1 | 1 |  |  |
| SchemaStore/schemastore | 8fcc218aed | 5 |  | 1357 | 3830 | 481 / 11 |  |  |  |
| semgrep/semgrep-rules | bcee624f77 | 18 |  | 2192 / 8 | 11 | 5 / 2 |  |  |  |
| SigmaHQ/sigma | 7e5653f48a | 51 |  | 4561 / 1 | 478 |  |  |  |  |
| sindresorhus/awesome | bc98e517dd | 7 |  | 1 | 1 |  |  |  |  |
| squidfunk/mkdocs-material | e75166e520 | 91 / 53 |  | 25 | 41 | 1 |  | 37 | 34 → 17 |
| storybookjs/storybook | 6d462d75ce | 972 / 7 | 252 / 27 | 56 | 639 | 2 |  |  |  |
| supabase/supabase | 98246072d2 | 306 / 6 | 1635 / 106 | 123 | 466 / 1 | 36 | 1 | 14 |  |
| swiftlang/swift-evolution | d0aae69cad | 628 / 266 |  | 2 | 1 |  |  |  |  |
| symfony/symfony | 8acd3be956 | 536 / 2 |  | 733 / 25 | 523 |  |  |  |  |
| tailwindlabs/tailwindcss.com | 7f92c22133 | 1 | 263 / 17 | 2 | 7 |  |  |  |  |
| tc39/proposals | 442c38c9d0 | 11 |  | 2 | 1 |  |  |  |  |
| toml-lang/toml-test | 96fd088448 | 5 |  | 1 | 269 | 785 / 128 |  |  |  |
| vuejs/docs | f66b5825d6 | 122 / 7 |  | 2 | 13 | 1 / 1 |  |  |  |
| webpack/webpack.js.org | 406a169f92 | 7 | 166 / 1 | 44 | 12 |  |  |  |  |
| withastro/docs | ebc639ee58 | 16 / 2 | 2764 / 1508 | 37 | 10 |  |  | 903 | 5 → 5 |
| wundergraph/cosmo | 340b31060c | 122 / 7 | 361 / 69 | 204 / 1 | 317 | 9 | 248 | 18 |  |
| yaml/yaml-test-suite | da267a5c47 | 2 |  | 352 | 1 |  |  |  |  |
| zed-industries/zed | 653d9b9fb1 | 281 / 9 |  | 61 | 358 | 310 / 12 |  |  |  |
| **103 projects** | | 120943 / 11115 | 20504 / 3586 | 39082 / 301 | 60408 / 170 | 8362 / 396 | 845 / 4 | 4275 | 75 → 33 |

The 33 pages that still change were read one by one, and none is a fault of the formatter:

- squidfunk/mkdocs-material (17): the test setup shows some code blocks as text, so that `` ``` markdown title="a" `` and `` ```markdown title="a" `` look different. SuperFences reads both as the same block. One page has a TypeScript block that got formatted.
- withastro/docs (5): `<article></article>` in an Astro example became `<article />`. The base commit refused four of these pages.
- backstage/backstage (4): lists indented by two spaces, which Python-Markdown reads as flat. rasp now nests them, as the source means and as GitHub shows them.
- home-assistant.io (3): numbers in a JSON example (`23.20` to `23.2`, as Prettier), and text below a Liquid tag, which is gone once Jekyll ran.
- pydantic/pydantic (2): Python examples, see "For others".
- elastic/docs-content (1): a list shown as code on GitHub only, inside a definition list that GitHub does not know.
- quarto-dev/quarto-web (1): a blank line between a formula and `:::`, which Quarto reads the same.

MDX pages that rasp leaves alone with a message, because it cannot read them or the output would mean something else:

| Project | Before | After |
|---|---|---|
| withastro/docs | 807 | 76 |
| cloudflare/cloudflare-docs | 398 | 111 |
| ClickHouse/clickhouse-docs | 62 | 49 |
| wundergraph/cosmo | 16 | 5 |

## Faults and fixes

Each has its own commit and a test that fails without it.

| Fault | Seen in | Test |
|---|---|---|
| **YAML between Jekyll or Liquid tags lost its indentation**: `{% configuration %}`, `{% options %}`, `{% details %}` and others hold data that the site reads as YAML, so the values were wrong or the page did not build | home-assistant.io, about 2,800 pages | `fmt_markdown_tag_data` |
| **An indented one-line directive moved everything below it**: ` :::code source="a":::` with one space in front took a space from every later line of the file, so code lost indentation and nested lists became flat | dotnet/docs, ClickHouse | `fmt_markdown_directive_blocks` |
| **An attribute line without a colon was moved into the block above it**: `{.wide}`, `{class="a"}`, `{ .annotate }` below a table became a table row, below a quote a line of the quote | docker/docs, gohugoio/hugoDocs, gohugoio/hugo | `fmt_markdown_attribute_lines` |
| **A numbered list behind tabs directly below an MDX tag became one paragraph**, without a warning | cloudflare-docs | `fmt_mdx` |
| **The body of a MkDocs tab or note moved out of its block** when the item starts with `-   ` and a blank line follows the title | mkdocs-material | `fmt_markdown_mkdocs_lists` |
| **A block named `syntax`, `inc`, `scd`, `yy` or `ice` was formatted as YAML, PHP and so on**: the parameters of a command lost their line breaks and indentation | PowerShell-Docs | `fmt_markdown_fence_names` |
| **A formula that ends with a label** (`$$ {#eq-a}`, `$$ (a)`) turned every later `$$` around and put blank lines into the next formula, which Pandoc and LaTeX refuse | quarto-web, mystmd | `fmt_markdown_open_math` |
| **A `>` line beside a template tag in a quote was removed**, which joins two paragraphs once the tag is gone | github/docs | `fmt_markdown_tag_data` |
| **Text below HTML at the start of a list item left the item** when the HTML stood on the second line with one more space | PowerShell-Docs | `fmt_markdown_html_after_list` |
| **A link definition or a footnote below a MkDocs list item was pulled into it**, which prints the item with a paragraph around its text | mkdocs-material, backstage | `fmt_markdown_mkdocs_lists` |
| **Text on the line below `[^1]:` left the footnote** on a MkDocs page: the footnote was empty and its text stood in the page | mkdocs-material | `fmt_markdown_mkdocs_lists` |
| **A paragraph with a line such as `<!-- md:version 6.0.0 -->, as` was cut in two** on a MkDocs page | mkdocs-material | `fmt_markdown_mkdocs_lists` |
| **An MDX tag directly below a nested list was broken over several lines**, which MDX refuses with "Unexpected lazy line" | hasura/graphql-engine | `fmt_mdx` |
| **MDX pages were refused although nothing was wrong with them**: a closing tag directly below a list, code and lists directly below a tag, and a backslash or an entity in the line that opens a code block | withastro/docs, cloudflare-docs, clickhouse-docs, supabase, cosmo | `fmt_mdx` |

Three points have an entry in `DIVERGENCES.md`, as Prettier 3.10.3 has the fault too: the data between tags, the lines without a colon (added to the entry on attribute lines) and the label of a formula (added to the entry on math blocks). The `>` line, the code block names, and the footnote and comment on MkDocs pages are one sentence each in entries that exist.

## Known differences

Seen, and left as they are.

- **MDX pages that stay refused.** The source is ambiguous (`*Astro**`), holds a code block that is not valid JavaScript but starts like it, or holds a code block with a tab in front inside a list. rasp names the page and leaves it alone.
- **`{% include %}` as the first line of a tag body**: the body is formatted as Markdown (two pages of home-assistant.io), as is the text in `{% comment %}`, which no page shows.
- **`:::` directly below a list** moves into the last item with up to three spaces. This is Prettier's layout; markdown-it and remark-directive end the directive there all the same. GitHub shows `:::` as text in both cases.
- **TOML against taplo**: rasp does not line up comments, removes the blank line between a table header and its first key, and joins an array that fits on one line. The values and comments are the same.
- **GraphQL**: a text between `"""` keeps the spaces at its ends, which Prettier removes (documented).
- **JSON5**: a comment inside an entry can stand on another line than with Prettier. It is never lost.
- **`.jsonc`**: a trailing comma is added where Prettier's `trailingComma` asks for it, as in `deno.jsonc` of supabase; Deno and TypeScript accept it.
- **A list with an empty item, a link definition directly after it, or an unclosed code block at the end of a list item**: only generated files showed a change of the page. No project has such a page.
- **A few pages change on GitHub only because their source is broken there**: a code block indented by four spaces that GitHub shows as text with its backticks becomes a real code block (kubernetes/website in French, German and Vietnamese). Prettier does the same.
- **`01.23 = true` in TOML**: the parser (`oxc-toml`) reads the key as a number with a leading zero and rasp refuses the file, with its line.

## For others

- **Pages without a `mkdocs.yml` beside them** (`src/`): fastapi keeps `docs/<language>/docs/**` with one configuration for all languages, so rasp does not see that Python-Markdown reads these pages, and nests lists by two spaces. Show it with `rasp fmt docs/de/docs/python-types.md` in fastapi/fastapi.
- **Python in Markdown** (`src/`, Python formatter): `#> 1` in the examples of pydantic, which its test tool reads as expected output, becomes `# > 1`. ruff does the same, but a documentation page is not checked by ruff. Show it with `printf '```python\nprint(1)\n#> 1\n```\n' | rasp fmt --stdin-filepath a.md -`.
- **The check of the MDX output** (`src/fmt/mdx.rs`): the crate `markdown` reads `\t1. a` followed by `\t2. b` below a tag as one item, and does not report "Unexpected lazy line" for a tag broken over several lines below a nested list. The formatter no longer writes either, but the check would not notice.

## Checks

In a Linux container with 4 cores, on the last commit unless the row says otherwise.

| Check | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --all-targets -- -D warnings` | clean |
| `scripts/clippy-elsewhere.py` (Windows and macOS) | clean |
| `cargo check --all-targets --target x86_64-pc-windows-msvc` | stops in the C code of the crate `psm`, as the container has no MSVC assembler; `clippy-elsewhere.py` checks the Rust code for that target |
| `cargo test --workspace --no-fail-fast` | 8,844 passed, 97 failed, none of them in the area. 96 are parity tests of other areas (knip, vulture, oxlint, ripgrep, ruff) whose tool was missing or had another version. With the versions of the workflow, 94 of them pass; the other two are `help` and `help_short` of `oxlint_parity`, as the oxlint of npm prints its usage line without a program name. The last one, `cargo_ends_with_rasp_and_leaves_no_lockfile`, failed because the run was started with `nohup`, which makes it ignore SIGHUP; started normally it passes |
| New and changed tests, 30 times each, 8 processes at a time beside a full test run and a release build | all passed. The first round found one wrong expectation in `fmt_markdown_mkdocs_lists`; it was repaired and that file, `fmt_markdown_directive_blocks` and `fmt_markdown_liquid_indent` ran 30 times again |
| `honest_files` and the 12 other test files that take a permission away, as a user that is not root | all passed |
| `scripts/bench.py count --limit 3` against `4773365`, built as in the workflow | at most +1.3% (`lint warm`), `fmt cold` +0.1%, size +0.03% |

## What could not be tried

- macOS and Windows: only the lints ran for them, not the tests.
- The sites themselves were not built. The pages were compared through the Markdown readers above, with the extensions that the readers have, so a plugin of one site that reads the text in its own way may still see a difference.
- `help` and `help_short` of `oxlint_parity` against the oxlint of its GitHub release.

FIX READY e0fd7bba66edddecc42076ae882e252182ba8ea2
