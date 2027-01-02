# rasp replaces next-intl (I182)

All five parts are on this branch, on top of `one-settings-file-and-more-rules` (5a9b02bf): the written translation layer (`rasp i18n generate`), the move from next-intl (`rasp i18n migrate`), the checks, the docs and the proof on public projects. Nothing of the base was taken out.

## What was wrong, and what is different now

Found by the earlier full run:

- `formats = []` in `[i18n.generate]` was accepted. It is refused like every other wrong value, and `schema/rasp.schema.json` equals the output of `rasp schema`.
- `rasp schema validate` needed 3.8 percent more instructions. The schema of `rasp.toml` was cut down to the tables that a file names, but a table came whole, so `[i18n]` alone paid for all of `[i18n.generate]`. Now only the named parts of a table are built. The command needs 2.8 percent fewer instructions than the base on the test app, and 12.1 percent fewer on a file with the usual tables. The old and the new build gave the same answer for 7,399 small settings files, 6,784 of them wrong ones.
- After a move, an unknown language could end in the error 500 when `app/not-found.tsx` or `[locale]/not-found.tsx` called `getLocale`. The written code never reads the headers of the request once a language was given, and the setting `unknown-locale = "not-found"` keeps the 404 of the app.

Found here while the projects were compared, and repaired:

- A link or a router call that names a language always carries its prefix, as in next-intl.
- The written components work with React 18 (`Context.Provider`, `forwardRef`).
- The named formats had a type that was too wide for the strict types of `Intl`. The written files pass the type check with TypeScript 5.9 and 7.
- A file or folder that cannot be read was left out without a word: `generate` wrote English texts in place of a closed `de.json`, and `migrate` took next-intl out of `package.json` although a closed file still imported it. Both commands now stop, name the path and write nothing, also with `--force`.
- When a file could not be written, the app was left half moved. Now everything written before it is put back, and the message says that nothing was changed. This also holds for `rasp migrate`, which uses the same code.
- The move read only one shape of the provider, the request settings and the routing settings. More shapes are read, and each one that cannot be read is named with file and line.

## Decisions

- Nothing is written when one place has to be changed by hand. `--force` moves the rest.
- next-intl 3 with a language in the address is refused: version 3 sets a language cookie for a year and adds a `link` header to redirects. next-intl 4 and rasp do neither. The sentence says: update to next-intl 4 first, or use `--force`.
- A text that a language lacks **and that code uses** refuses the move, because next-intl shows the key and rasp shows the text of the source language. When the app already falls back to the source language, or no code uses the text, the move goes on.
- A format name that no setting defines refuses the move.
- One project (`irijabbutt/stickerly`) needs a database that is not public. The tools answer with products of our own, before and after the move alike.
- The layer is written into the app as code. It needs no package, so nothing new has to be released on npm.

## The proof

### 23 apps, built before and after the move

Each app was built and started twice in this container. Every page was fetched in each language, and most were also opened in Chromium. Addresses with an unknown language or page were asked as well. The table is `site/src/data/translations/projects.json`, shown on the page "Move from next-intl".

| App                                         | Result      | Pages equal | Addresses equal | JavaScript per page, kB |
| ------------------------------------------- | ----------- | ----------- | --------------- | ----------------------- |
| our own test app                            | equal       | 25 of 25    | 16 of 16        | 156 to 144              |
| Gamingmonster2/BTC                          | equal       | 62 of 62    | 18 of 18        | 228 to 217              |
| ixartz/Next-js-Boilerplate                  | equal       | 44 of 44    | 16 of 16        | 297 to 289              |
| Ayoub-EDAHLOULI/Rezulens-Frontend           | equal       | 42 of 42    | 54 of 54        | 211 to 202              |
| HarenaFiantso/Fikaliako                     | equal       | 27 of 27    | none            | 329 to 322              |
| nakamura196/nextjs-i18n-themes-ssr-template | equal       | 22 of 22    | 17 of 17        | 154 to 145              |
| Gunkev/localazy-nextjs                      | equal       | 20 of 20    | 36 of 36        | 164 to 155              |
| FernaandoJr/nowl                            | equal       | 12 of 12    | none            | 186 to 179              |
| MonkeyUI-dev/MonkeyUI-www                   | equal       | 10 of 10    | 18 of 18        | 209 to 200              |
| next-intl, without i18n routing             | equal       | 8 of 8      | none            | 147 to 140              |
| bohd4nx/app-landing                         | equal       | 6 of 6      | none            | 171 to 161              |
| Abo3baziz/banquee                           | equal pages | 112 of 112  | 20 of 36        | 240 to 229              |
| FelipeKreulich/cipher-mesh-frontend         | refused     | 28 of 28    | 18 of 18        | 249 to 240              |
| JanSzewczyk/lithos                          | refused     | 11 of 11    | 19 of 19        | 178 to 172              |
| next-intl, example-app-router               | refused     | 14 of 14    | 18 of 18        | 159 to 148              |
| irijabbutt/stickerly                        | refused     | 63 of 75    | 65 of 65        | 201 to 194              |
| AppsYogi-com/ComposeYogi                    | refused     | 27 of 40    | 11 of 14        | 382 to 364              |
| Anrsgrl/resume-builder                      | refused     | 20 of 35    | 35 of 45        | 785 to 770              |
| Mr-Meshky/mown                              | refused     | 9 of 10     | none            | 228 to 221              |
| next-intl, extracted                        | refused     |             |                 |                         |
| next-intl, migration                        | refused     |             |                 |                         |
| next-intl, playground                       | refused     |             |                 |                         |
| nodejs/nodejs.org                           | refused     |             |                 |                         |

- Refused means that rasp writes nothing and names each place. The numbers of a refused app were measured with `--force`, to see that the refusal is about what the sentence says. The differences are: a countdown (stickerly), the cookie and the `link` header of next-intl 3 (ComposeYogi, resume-builder), and the missing texts (mown).
- banquee: 16 addresses such as `/x.x/cart` crashed with the error 500 before the move and are not found (404) after it. This is the only difference in an app that is not refused, and the page says so.
- Rezulens showed one animated number as 0 in one of four runs, because the picture was taken before the animation ran. The other three runs were equal, two of them made after that one.
- Each page loads 2 to 7 percent less JavaScript.
- The apps were built with the program of 09:30 UTC. Later changes concern closed files, putting files back and the schema. The final program writes the same module into the test app, byte for byte.

### Unknown languages

Twelve small apps (`eval/next_intl_unknown.py`, the ten of the earlier branch and two new ones) were built and asked for the same twelve addresses before and after. Every 404 stays a 404, no 500, no loop. The one change: `/x.x/cart` was a 500 in five of them and is a 404 now.

### Compared with next-intl 4.17.5, without a browser

- links and router calls: 100,000 cases, 0 unexplained differences, run twice with other seeds
- requests through the proxy: 20,000 cases, 0 unexplained, run twice
- choice of the language from the header: 49,953 cases, all equal
- 1,840 fixed requests and links: all right. They also run as a test
- texts: 135,831 in 86 languages, 2,532 of them called without the values they need, which is known to differ; 34,400 calls of `createTranslator` and `createFormatter`; 0 unexplained
- provider, time zone and switch of the language; types with TypeScript 5.9 and 7

Each explained difference has a name and a sentence in `eval/next_intl_routes/`.

## Measurements

Release builds of the base and of this branch, both with `lto = off` and one unit for `rasp-cli`, counted with `scripts/bench.py count --limit 3`:

- No command needs more than 0.5 percent more instructions (`i18n check` +0.5, `start` +0.4, all others at most +0.1). `schema check` -2.8, `schema tables` -12.1.
- The program is 200,133,608 bytes, before 199,063,712: 0.5 percent more.
- JavaScript per page: the table above.
- Counted before the last repair (closed files, putting files back), which changes only commands that write these files.

## Tests

- `cargo fmt --all --check` and `cargo clippy --all-targets -- -D warnings`: clean. `scripts/clippy-elsewhere.py`, the script of the repository for the Windows and macOS targets: clean. A plain `cargo check --target x86_64-pc-windows-msvc` cannot run here, because `psm` needs the C compiler of Windows; the script stands in for that compiler.
- The whole suite, 944 test programs: 11,923 tests passed in the first run. All 704 failures were in files that compare rasp with official programs, which this container did not have or had in another version. With the programs of `scripts/install-parity-tools.sh` those files ran again: 2,873 passed, 1 failed (`the_installed_programs_name_the_same_options`, which reads the help of a `dnf` that this system cannot start). Go, Dart, clang-tidy, mago, SwiftLint, Terraform, tflint and RuboCop could not be installed here, so their comparisons skipped themselves. They test nothing that this branch changes.
- The suite ran before the last repair (closed files, putting files back). After it, 22 test programs of the area ran again on the final code. All passed, apart from one example of the docs: `cache stats --json` showed another number of bytes for Ruff in one run under load. It passed in every other run, also right afterwards. The example is older than this branch.
- As a user that is not root: `honest_files`, the new tests of `i18n_move`, and the 36 other test programs that take a permission away: all passed. The tests of this area did not skip themselves; tests that need a program that is missing here (see above) did.
- Hard inputs (`tests/hard_inputs.rs`, with the release build): 5 of 5.
- `eval/test_next_intl.py`: 38 of 38. Site: 197 of 198, the last one needs WebKit. `astro build`: 350 pages.
- rasp on its own repository: `rasp --deny-warnings` and `rasp fmt --check` clean.

## Still open

- The branch `wip-own-translations-2` still exists: this environment refuses to delete branches (error 403). It holds the same files as this branch with an older report, so it can be deleted.
- Nothing was run on macOS or Windows. Clippy for both targets is clean.
- The workflows `next-intl.yml` and `next-intl-formats.yml` only start by hand. They have not run on GitHub.
- The site test that opens pages in WebKit could not run here, because this container has only Chromium.
- Not supported, and refused with a sentence: the Pages Router, `useExtracted`, texts of another package of a monorepo, routing settings that are worked out while the app is built.

If the work has to go out in parts: `generate` with its docs pages can go out without `migrate`. `migrate` needs `generate`.

## For the release notes

- **New: translations for Next.js without a package.** `rasp i18n generate` turns your locale files into a small typed module: `t()`, links that keep the language, and the choice of the language for each visitor. A wrong key is an error in the editor, and only the texts that browser code uses are sent to the browser.
- **New: move from next-intl with one command.** `rasp i18n migrate` shows what it would change, and `--write` does it. When something cannot be moved without changing what visitors see, rasp names the place and writes nothing. Pages of the public projects that were tried load 2 to 7 percent less JavaScript afterwards.
- `rasp i18n check` also reads texts that code asks for with `createTranslator`.

READY f0fa0314702915f47fc82cbdd207aa911da31224
