# What an independent reader found

Points 1 to 6 are for this branch. Found by reading only: prove each point first.

Code reading only: nothing was built or run. All line numbers are from the branch tips `c0194b27b` (links) and `07fa18ef4` (translations).

## `origin/wip-links-and-php-2`

**1. A host answering 503 stalls the run. Sure.**
- **Where:** `crates/rasp-links/src/web.rs:344-351, 495-523`
- **Input:** 60 links to one host that sends `503, Retry-After: 3600`.
- **Result:** Only 429 counts as a refusal. Each 503 blocks the host for 60 s and is reported broken, so the run takes 15 minutes or more. There is no total time limit.
- **Repair:** Treat a 503 with a wait like a 429. Add a time budget per host.

**2. `basic_auth` can reach a foreign host. Sure.**
- **Where:** `exchange.rs:85-88, 124`
- **Input:** Pattern `https://a.dev/`, link `https://evil.dev/?https://a.dev/`.
- **Result:** The unanchored regex matches the whole URL, so evil.dev gets the password.
- **Repair:** Match scheme and host exactly, then the path. Never match the query.

**3. Private addresses in the text are requested. Sure; online only.**
- **Where:** `web.rs:97-101`, `guard.rs:58-88`
- **Input:** `http://169.254.169.254/…` in a pull request's Markdown.
- **Result:** It is requested and the outcome is shown; only redirects are guarded. `http://localhost:3000` in a README is reported broken.
- **Repair:** Skip private and loopback targets, including names that resolve to them, unless the settings name them. Report "not checked".

**4. Script-made anchors are reported missing. Sure; online only.**
- **Where:** `quirks.rs:6-10`
- **Input:** GitHub `#L3C5-L4C6`, `#issuecomment-1`, `https://host/#/route`.
- **Repair:** Accept the column form. Treat `#/`, `#!` and GitHub's script anchors as not checkable.

**5. Sites that refuse robots are errors. Sure; online only.**
- **Where:** `web.rs:351`
- **Input:** 403, or LinkedIn's 999.
- **Result:** An error, `links/broken`.
- **Repair:** Report them as unchecked warnings, as for 429. Keep 404 and 410 as errors.

**6. PHP fault passed over. Sure; the code does this on purpose.**
- **Where:** `src/tools/php.rs:487`
- **Input:** `enum` in a project whose composer.json says `^7.4`.
- **Result:** The "needs newer PHP" finding is dropped.
- **Repair:** Show it as a warning. At least count the dropped findings.

**Fine:**
- Offline unless `--online` or `online = true`; `lychee.toml` cannot switch it on.
- At most 4 requests per host, 20 s timeout, 2 retries, 10 redirects.
- lychee and mago are named in `THIRD-PARTY.md`.

**Into 0.2.0: yes, after 1-3.** 4 and 5 should follow, because they make `--online` noisy.

## `origin/wip-own-translations-2`

**7. Browser texts go missing behind a renamed re-export. Sure from the code.**
- **Where:** `src/i18n/generate/uses.rs:136-151`
- **Input:** `export { useTranslations as useT } from '#i18n'`, then `useT('cart')('title')` in a client component.
- **Result:** The call is not recognised, so the text is not sent and the key is shown. Types pass. `import * as I`, `const useT = useTranslations` and client code imported through MDX (`browser.rs:22`) have the same gap.
- **Repair:** Follow re-exports and aliases. Where a factory is used in any other way, send all texts.

**8. Borrowed text gets the wrong plural. Sure.**
- **Where:** `generate/catalog.rs:289-294`, `templates/format.ts:338-357`
- **Input:** English `{n, plural, one {# item} other {# items}}`, missing in `ja`, n=1.
- **Result:** "1 items"; in `fr` with n=0, "0 item".
- **Repair:** Mark borrowed messages with their source language. Use its plural rules.

**9. Merged files with the same key may change text. Fairly sure.**
- **Where:** `src/i18n/migrate/texts.rs:232-266`, `generate/catalog.rs:109-150`
- **Input:** `{...home, ...common}`, both holding `title`.
- **Result:** JavaScript takes `common`; rasp takes the alphabetically last file, `home`. I found no warning.
- **Repair:** Refuse the move when merged files share a key. Name both files.

**10. Possible unnamed source. Unproven.**
- **Where:** `src/i18n/icu/skeleton.rs:156-158`, `templates/format.ts:95-127`
- **Evidence:** The odd mapping `unit-width-short` → `code` and the default format table match FormatJS as I remember it. Neither FormatJS nor next-intl is named in `THIRD-PARTY.md` or `packaging/`.
- **Repair:** Ask the author. If anything was ported, add the notice.

**11. Unfinished evidence. Sure.**
- **Where:** `WORK-REPORT.md:10, 82, 86`
- **Result:** It still holds `MEASURE_SCHEMA`, `MEASURE_ALL` and `TESTS`. It says nothing was run on macOS or Windows.
- **Repair:** Run and record the tests. Then replace the placeholders.

**Fine:**
- `generate` and `migrate` run only when called, without network.
- Strict keys are the default.
- Unreadable locale files stop `generate`.
- Markup is unescaped only through `t.raw` and `t.markup`.

**Into 0.2.0: yes, after 7, 8, 9 and 11**, and once 10 is answered. If 7 or the test evidence is not ready by Sunday: no.

## Conflicts with `origin/wip-settings-with-all-reviews`

**Links:**
- `site/src/data/guides/config.ts:157-161`: take the branch's list with lychee; keep the base's `.swift-format` sentence.
- `tests/docs_match.rs:193-280`: both add tests; keep both.
- No text conflict, but a gap: the base's list of unread configs in `src/migrate/mod.rs` lacks `lychee.toml`, so one in a subfolder goes unmentioned.

**Translations:**
- `src/migrate/mod.rs:217-230`, `Files::save`: keep the base's line-ending `amend` and the branch's `create_dir_all`.
- `Originals` is now a 3-tuple; check that the branch's code still compiles.

**Between the two branches:** `WORK-REPORT.md`, `packaging/licenses/components.toml` and `site/src/data/licenses.json`; keep both sides.

## Limits

- **Not read:** in `src/i18n/migrate/`: `value`, `walk`, `callers`, `styles`, `types`, `shared` and `outside`; `imports` only in part. Faults there are possible.
- **Side effect:** I ran `git merge-tree --write-tree` three times, which left unreferenced objects in the git store. No ref, index or file changed.
