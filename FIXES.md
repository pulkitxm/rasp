# Formatting of JavaScript, TypeScript and JSX

`rasp fmt` compared with Prettier 3.10.3, the version that rasp names, on 73 public projects that format with Prettier, with their own configuration, overrides, ignore files and plugins. The tests of Prettier itself were the second source, and code put together at random the third.

Thirteen faults are fixed, one commit each, each with a test that fails without the fix. Two of them changed what the code means:

- Without semicolons, a statement that starts with a type cast became a call of the line above.
- `(await)`, used as a name in a script, became the operator.

No file of a project lost code or changed its meaning. No project got worse, eight got better, and what still differs is listed below.

## Projects

"Compared" counts the JavaScript and TypeScript files, at most 3,000 for each project, chosen by the hash of the path. "Same" is byte for byte the output of Prettier, or of its next run where Prettier needs two runs. "Left as written by both" are ignored files and files that neither can read, most of them Flow. "Left out by rasp" are files that rasp does not format by default and says so.

| Project | Commit | Compared | Same before | Same after | Differ before | Differ after | Left as written by both | Left out by rasp | Remark |
|---|---|--:|--:|--:|--:|--:|--:|--:|---|
| angular-eslint/angular-eslint | `b3f279e289ed` | 474 | 474 | 474 | 0 | 0 | 0 | 0 |  |
| angular/angular | `70ea353a4767` | 3,000 | 2,188 | 2,188 | 1 | 1 | 810 | 1 | 1 template with `@defer`, 1 file left out |
| angular/angular-cli | `9f25602a1d05` | 1,678 | 1,636 | 1,636 | 0 | 0 | 42 | 0 |  |
| angular/components | `142972f355c7` | 2,441 | 2,441 | 2,441 | 0 | 0 | 0 | 0 |  |
| apollographql/apollo-client | `20ccba6ee6c2` | 805 | 250 | 250 | 165 | 165 | 390 | 0 | the 30 need `experimentalTernaries`, which rasp reports as not supported; 523 files name a parser of the project's own plugin, which Prettier could not load here |
| aws-amplify/amplify-js | `d1d038eabdbe` | 1,986 | 1,976 | 1,980 | 4 | 0 | 6 | 0 |  |
| axios/axios | `336118113ba9` | 292 | 292 | 292 | 0 | 0 | 0 | 0 |  |
| Azure/azure-sdk-for-js | `5edd3a31f7ab` | 726 | 708 | 708 | 1 | 1 | 17 | 0 | 2,274 files belong to packages whose configuration needs a package of the monorepo that is not installed; the rest was compared |
| babel/babel | `47844bcdf682` | 3,000 | 168 | 168 | 0 | 0 | 2,832 | 0 |  |
| bitwarden/clients | `6fdd01bf2bdc` | 3,000 | 2,998 | 2,998 | 0 | 0 | 2 | 0 |  |
| callstack/react-native-paper | `746045b62c78` | 437 | 433 | 433 | 0 | 0 | 0 | 4 | 4 built bundles |
| carbon-design-system/carbon | `ea5518fc152c` | 3,000 | 2,690 | 2,690 | 4 | 4 | 306 | 0 | html templates |
| chakra-ui/chakra-ui | `ad10f4a83ef8` | 2,944 | 2,938 | 2,938 | 0 | 0 | 6 | 0 |  |
| directus/directus | `7ef25318fc81` | 3,000 | 3,000 | 3,000 | 0 | 0 | 0 | 0 |  |
| discourse/discourse | `0251c030af58` | 3,000 | 2,945 | 2,945 | 0 | 0 | 55 | 0 |  |
| elastic/eui | `f771bb22acff` | 3,000 | 2,973 | 2,973 | 9 | 9 | 17 | 1 | css templates |
| eslint/eslint | `1f911d79da73` | 1,503 | 858 | 858 | 0 | 0 | 645 | 0 |  |
| excalidraw/excalidraw | `c2afe49b0c37` | 858 | 857 | 858 | 1 | 0 | 0 | 0 |  |
| facebook/lexical | `327711e55dbc` | 2,626 | 2,586 | 2,586 | 1 | 1 | 39 | 0 | html template |
| facebook/metro | `ee3b91902aae` | 646 | 646 | 646 | 0 | 0 | 0 | 0 |  |
| facebook/react | `599f5cd016e1` | 3,000 | 374 | 374 | 21 | 21 | 2,605 | 0 | 21 files that Prettier refuses and rasp formats |
| facebook/react-native | `487484e8c878` | 2,727 | 2,442 | 2,442 | 0 | 0 | 285 | 0 |  |
| facebook/relay | `ffbc70614e4e` | 3,000 | 2,999 | 2,999 | 1 | 1 | 0 | 0 | quoted number keys, see below |
| firebase/firebase-js-sdk | `5cde592b76ca` | 2,304 | 2,068 | 2,068 | 0 | 0 | 236 | 0 |  |
| freeCodeCamp/freeCodeCamp | `404d82bc2f0e` | 1,226 | 1,203 | 1,203 | 0 | 0 | 23 | 0 |  |
| gatsbyjs/gatsby | `40e8760a6142` | 3,000 | 2,576 | 2,576 | 0 | 0 | 412 | 12 | 12 Flow files, which rasp reports |
| gitlabhq/gitlabhq | `d7b9a6176ab4` | 3,000 | 2,976 | 2,976 | 0 | 0 | 24 | 0 |  |
| graphql/graphql-js | `8a3febf15954` | 501 | 499 | 500 | 1 | 0 | 1 | 0 |  |
| home-assistant/frontend | `3239b976e02b` | 3,000 | 2,991 | 2,992 | 8 | 7 | 1 | 0 | 6 expressions in a `<pre>`, 1 comment instead of parameters |
| immerjs/immer | `06364d1444eb` | 71 | 71 | 71 | 0 | 0 | 0 | 0 |  |
| immich-app/immich | `18a49e627ffd` | 1,301 | 1,301 | 1,301 | 0 | 0 | 0 | 0 |  |
| ionic-team/ionic-framework | `5b7403003bd5` | 1,956 | 1,952 | 1,952 | 0 | 0 | 0 | 4 | 4 generated `.d.ts` files with a source map |
| jaredpalmer/formik | `91475adbf335` | 126 | 126 | 126 | 0 | 0 | 0 | 0 |  |
| jestjs/jest | `9284e9fa2052` | 2,379 | 2,375 | 2,375 | 0 | 0 | 4 | 0 |  |
| knex/knex | `e25d54bcb707` | 477 | 477 | 477 | 0 | 0 | 0 | 0 |  |
| lobehub/lobe-chat | `91b7cce4acab` | 3,000 | 2,996 | 2,996 | 0 | 0 | 4 | 0 |  |
| mattermost/mattermost | `9af3ac39243b` | 3,000 | 2,990 | 2,990 | 3 | 3 | 0 | 7 | css templates, 1 comment before JSX; 7 files in `types/external` |
| mdn/browser-compat-data | `7944de4fe6be` | 144 | 144 | 144 | 0 | 0 | 0 | 0 |  |
| mdn/yari | `b3f084271a9b` | 493 | 492 | 492 | 0 | 0 | 1 | 0 |  |
| microsoft/fluentui | `2a7b620d972d` | 3,000 | 2,989 | 2,989 | 1 | 1 | 10 | 0 | css template |
| mobxjs/mobx | `2f18fc80e1e0` | 198 | 183 | 184 | 2 | 1 | 13 | 0 | 1 file that Prettier refuses |
| mochajs/mocha | `2276e75ae24b` | 487 | 249 | 249 | 0 | 0 | 238 | 0 |  |
| modelcontextprotocol/typescript-sdk | `09a097deb995` | 928 | 924 | 924 | 0 | 0 | 4 | 0 |  |
| mongodb/node-mongodb-native | `be07ddc540a0` | 1,048 | 871 | 871 | 0 | 0 | 1 | 176 | 176 generated pages of documentation |
| mui/material-ui | `aa71dfeb7895` | 3,000 | 3,000 | 3,000 | 0 | 0 | 0 | 0 |  |
| NativeScript/NativeScript | `cfc468175e8b` | 2,090 | 1,409 | 1,409 | 1 | 1 | 680 | 0 | placement of one comment |
| nestjs/nest | `ae947f4d266f` | 2,406 | 2,406 | 2,406 | 0 | 0 | 0 | 0 |  |
| ngrx/platform | `cd3af4129734` | 1,207 | 1,206 | 1,207 | 1 | 0 | 0 | 0 |  |
| open-telemetry/opentelemetry-js | `a1964c49a33c` | 1,094 | 1,093 | 1,093 | 0 | 0 | 0 | 1 | 1 file left out |
| palantir/blueprint | `73bd6c6bebb1` | 1,060 | 1,060 | 1,060 | 0 | 0 | 0 | 0 |  |
| patternfly/patternfly-react | `e0fedb748b45` | 2,597 | 2,575 | 2,575 | 0 | 0 | 4 | 18 | 18 files in a folder named `thirdparty` |
| pmndrs/react-three-fiber | `d23a8b4b6415` | 106 | 106 | 106 | 0 | 0 | 0 | 0 |  |
| pmndrs/zustand | `6fd8b3920fcf` | 52 | 52 | 52 | 0 | 0 | 0 | 0 |  |
| prisma/prisma-engines | `d1b3f377ca83` | 29 | 29 | 29 | 0 | 0 | 0 | 0 |  |
| puppeteer/puppeteer | `31a9f82ac01c` | 524 | 491 | 491 | 0 | 0 | 33 | 0 |  |
| react-hook-form/react-hook-form | `6b1712d6d247` | 454 | 454 | 454 | 0 | 0 | 0 | 0 |  |
| ReactiveX/rxjs | `aa809af2ec0a` | 1,030 | 995 | 995 | 0 | 0 | 34 | 1 | 1 file left out |
| reactjs/react.dev | `3d9862bce961` | 162 | 162 | 162 | 0 | 0 | 0 | 0 |  |
| redux-saga/redux-saga | `d070f8dd1528` | 255 | 225 | 225 | 0 | 0 | 30 | 0 |  |
| remix-run/react-router | `be57755bccfb` | 800 | 654 | 654 | 0 | 0 | 146 | 0 |  |
| shadcn-ui/ui | `7d685c2bd1f4` | 3,000 | 2,802 | 2,802 | 0 | 0 | 198 | 0 |  |
| Shopify/polaris | `3f7954ae42fa` | 1,958 | 1,958 | 1,958 | 0 | 0 | 0 | 0 |  |
| socketio/socket.io | `14be6b2215da` | 385 | 373 | 373 | 0 | 0 | 7 | 5 | 5 built files |
| solidjs/solid | `46286ec03fe7` | 2,856 | 2,841 | 2,841 | 0 | 0 | 15 | 0 |  |
| stenciljs/core | `a3782f92199d` | 1,727 | 1,683 | 1,683 | 0 | 0 | 32 | 12 | 12 minified files |
| strapi/strapi | `7e5b6ac8b3c1` | 3,000 | 2,999 | 2,999 | 0 | 0 | 1 | 0 |  |
| testing-library/react-testing-library | `20ce75f2907c` | 35 | 35 | 35 | 0 | 0 | 0 | 0 |  |
| typeorm/typeorm | `a68efbacdfce` | 3,000 | 2,996 | 2,996 | 0 | 0 | 4 | 0 |  |
| typescript-eslint/typescript-eslint | `e41153d5493f` | 2,992 | 2,618 | 2,619 | 1 | 0 | 373 | 0 |  |
| vuejs/core | `2f58b1377667` | 534 | 534 | 534 | 0 | 0 | 0 | 0 |  |
| webpack/webpack | `39062e270783` | 3,000 | 567 | 569 | 2 | 0 | 2,431 | 0 |  |
| WordPress/gutenberg | `9c08286a4861` | 2,999 | 2,998 | 2,998 | 1 | 1 | 0 | 0 | a tab inside a template |
| zulip/zulip | `c34b9078a0ac` | 709 | 707 | 707 | 0 | 0 | 2 | 0 |  |
| **Sum** |  | **121,843** | **108,353** | **108,365** | **229** | **217** | **13,019** | **242** |  |

Twelve more files are the same as Prettier's than before. These numbers are small because the projects mostly hold code that rasp already printed as Prettier does. The tests of Prettier found more.

Not every project still uses Prettier. These have moved to oxfmt or Biome, have no configuration, or ignore everything. They ran too, and showed that rasp stops nowhere and that nothing changes for the worse, but they do not count above: adobe/react-spectrum `5b5b089cd856`, ant-design/ant-design `558daae1dc69`, calcom/cal.com `f54cedca20f5`, chartjs/Chart.js `75ccd56ecb4f`, colinhacks/zod `43ef1883df72`, cypress-io/cypress `6e67245b3459`, danny-avila/LibreChat `94707095c46a`, date-fns/date-fns `a9739fb3e538`, element-hq/element-web `483f34012c05`, expo/expo `ae118081480b`, facebook/docusaurus `a6c9d9316f02`, getsentry/sentry-javascript `1d22b6e37eb7`, GoogleChrome/lighthouse `f4d6ae061d5d`, grafana/grafana `135da22061b1`, jitsi/jitsi-meet `73e50274373c`, jsx-eslint/eslint-plugin-react `61b91b612eed`, langchain-ai/langchainjs `8f3084a95d7b`, lerna/lerna `28d09c00e46d`, mantinedev/mantine `25622f303f15`, mrdoob/three.js `0fe7e6bb9102`, nrwl/nx `1678f268224e`, outline/outline `5583d46d2314`, pnpm/pnpm `5e4bef2241b3`, PostHog/posthog `91bf421c3992`, preactjs/preact `c3867676f183`, prisma/prisma `2708915d16ce`, react-navigation/react-navigation `e38e417d0b3b`, reduxjs/redux `82edd722b273`, reduxjs/redux-toolkit `69820b1eeba2`, RocketChat/Rocket.Chat `689be010c1b4`, signalapp/Signal-Desktop `2ad75a9dd52d`, software-mansion/react-native-reanimated `7aa72b34baea`, statelyai/xstate `6abebb41f7ca`, storybookjs/storybook `6d462d75cebc`, supabase/supabase `98246072d25f`, sveltejs/kit `023ad0dab3e7`, sveltejs/svelte `2185d00b751f`, TanStack/query `591530f5225c`, TanStack/table `1c9b27536fba`, tldraw/tldraw `4ef85f278767`, trpc/trpc `cc244082da13`, vercel/ai `731e76e439cc`, vercel/next.js `bc742d672dec`, vercel/swr `8148ef012fd5`, vitejs/vite `744c1c3c6a98`, vitest-dev/vitest `6dcac14e55bd`, withastro/astro `828cedfc8053`, yarnpkg/berry `195744d1cae6`.

## The tests of Prettier

3,195 cases from `tests/format` of Prettier 3.10.3 (js, jsx, typescript), each with the options of its test, formatted by the JavaScript formatter alone, without the embedded languages:

| | Before | After |
|---|--:|--:|
| Same as Prettier | 2,454 | 2,464 |
| Same as the second run of Prettier | 6 | 6 |
| Different | 119 | 109 |
| Not changed by rasp (mostly syntax that it does not read, such as proposals) | 616 | 616 |
| Meaning changed | 5 | 0 |

No case differs more than before.

## Random code

- About 1,700 real files with random expressions and types of other files put in, with random options: no change of meaning by rasp. One file was read differently: `a<b>(c)` in a `.js` file is two comparisons, as rasp reads it, where Prettier reads type arguments.
- Seven rounds of code with random type casts in JSDoc: one change of meaning, the first of the two above, now fixed.
- Comments at random places, and random line breaks: nothing lost, no change of meaning.
- 45 folders with every form of configuration (`.prettierrc` in all its formats, `package.json`, overrides, `.editorconfig`, ignore files): same files and same options as Prettier.

## Faults and fixes

| Fault, with an input that shows it | Commit |
|---|---|
| **Meaning.** `foo();` and then `/** @type {T} */ (await b)` with `semi: false` was printed without a `;` in front of the `(`, so it calls the result of `foo()` | Guard a statement that starts with a type cast when semicolons are left out |
| **Meaning.** `(await)` as a name in a script lost its parentheses where the next run reads the operator | Keep the parentheses around await used as a name |
| `useEffect(() => { a(); }, [ // once` with nothing else in the list stayed hugged, where Prettier breaks the call (excalidraw) | Break a hook call whose dependencies hold only a comment |
| `(a) => (b) => html` with a template of many lines moved the template to its own line (home-assistant) | Start a multi-line template behind the last arrow of a chain |
| `f(on(i, () => ({ c }) => ({ c: 1 })))` broke over many lines though it fits (ngrx) | Keep a curried last argument on a line that fits |
| `/* GraphQL */` in front of a longer expression, such as `` /* GraphQL */ `...` as Query ``, formatted the template, which Prettier leaves as written (aws-amplify) | Tie a language comment to the template itself, not to a longer expression |
| `accessor [a]` got a `;` in front of it with `semi: false` (mobx) | Print no semicolon in front of a computed accessor |
| `for (;;) var a = 1, b = 2;` printed the declarations on one line | Break declarations that are the body of a for loop |
| `f(/* comment */)` after a long `=` broke inside the parentheses (graphql-js, webpack) | Break before a call that holds only a comment |
| `f<A /* c */>()` broke the brackets | Keep a lone type argument with a block comment on its line |
| `K in // c` in front of a union in a mapped type printed the comment in the first line of the union | Print a comment after in of a mapped type above the union |
| `/** @type {T} */ (a ? b : c)` inside another conditional was printed as part of it, and lost the parentheses of the cast inside JSX | Read a conditional in a type cast apart from the one around it |
| A comment inside the parentheses of a cast moved out of them | Leave a comment inside the parentheses of a type cast there |

## Known differences that stay

None of them changes what the code means.

- Prettier needs more than one run for some comments, for example `function f( // eslint-disable-line`. Its first output moves the comment behind the `{`, its second onto a line of its own, where the rule is no longer switched off. rasp keeps the comment at the `(` (jitsi-meet).
- `.then((/* notification */) => {`: Prettier breaks between the parentheses, rasp does not (home-assistant).
- A tab inside a template counts as nothing in Prettier and as one indent in rasp, so a call behind such a template can break one line earlier or later (gutenberg).
- A type cast around the callee, `/** @type {T} */ (require)("...")`, and a cast around the dependencies of a hook break at another place.
- Comments: in front of JSX in `a = ( // c`, in the last parameter of a constructor without a body, in the holes of an array, between the parts of an import attribute, behind `extends` of a conditional type when the comment is long (Prettier prints three different outputs there), in `export /* c */ @dec class` and in `as /* c */ const`.
- `@((a = b))` keeps both pairs of parentheses.
- `experimentalTernaries` is not supported, and rasp says so. It is 30 of the differing files (apollo-client).
- `{'4': a}` keeps its quotes with the parser of `prettier-plugin-hermes-parser`. rasp removes them, as Prettier does with its other parsers (relay).
- Flow is not read, and rasp says so.

## For others

- **HTML in templates**, crate `rasp-oxc-formatter-htmlish`. `rasp fmt` on a file with ``html`<span tabIndex="0">x</span>` `` keeps `tabIndex`, where Prettier prints `tabindex`, as rasp does in an `.html` file (carbon).
- **HTML**. `<div class="a"><div class="c" /></div>` with a line break in front of each tag: rasp puts `</div>` behind `/>` and indents what follows, Prettier takes `/>` as the end of the element. The same in `.html` files. rasp reads it as a browser does, but the page looks odd (carbon).
- **HTML in templates**. An expression of many lines in a `<pre>` is indented from the start of the line, Prettier indents it from the call around the template (home-assistant, 6 files). `${styles}</style>` followed by an expression breaks at another place (carbon).
- **CSS in templates**. A few templates that Prettier leaves as written or breaks at another place, for example a long `:is(...)` with an expression in front of it (fluentui, eui, mattermost).
- **Angular templates**. The arguments of `prefetch on viewport({...})` in an `@defer` block stay on one line in Prettier and break in rasp (angular).
- `tabWidth: "4"`, a string, is an error in Prettier and only a warning in rasp.
- A folder with the name `external`, `build`, `vendor` or `thirdparty` is left out by default, also when the project formats it with Prettier (mattermost `types/external`, patternfly). rasp names the folder.

## Checks

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings` pass. `scripts/clippy-elsewhere.py` passes for Windows and for macOS. It stands in for `cargo check --target x86_64-pc-windows-msvc`, which stops here because there is no C compiler for Windows.
- `cargo test --workspace --no-fail-fast`: 8,934 passed, 0 failed, 13 ignored in 719 parts, on the tree that is pushed, with the tools of `.github/actions/parity-tools`, except `swift-format`.
- Each of the 14 new tests ran 30 times, 8 processes at once on 4 busy cores: no failure. Each of them fails with the program from before the fixes.
- As a user that is not root: `tests/honest_files.rs` and the other 22 test files that take a permission away pass. One test of `ci_import.rs` needs `cargo`, which that user does not have. It passes as root.
- `scripts/bench.py count --limit 3`, built as in CI: `fmt cold` -0.1%, `fmt warm` +0.1%, the largest change is `lint warm` with +1.3%.

## Choices

- The branch was made from `train-ci-parts`. #982 landed on main with the same tree in the meantime, so the 13 commits now stand directly on main at `2a970346e2`. The tree is the one that was tested.
- Comments that Prettier needs several runs for stay where rasp prints them. Following the first run would move `eslint-disable-line` off its line.

## What could not be tried

- macOS and Windows themselves. No new test depends on the system.
- The tests that need `swift-format`: it is taken from a container image, and there is no Docker here.
- Most packages of azure-sdk-for-js, whose configuration needs a package that the monorepo builds itself.
- Projects with more than 3,000 files were compared in part.

FIX READY 058c8dad6f9100b1d6ddf8d131c911e28055e821
