---
name: rasp-i18n
description: Check, complete and extend the translations of an app with rasp i18n - missing or unused keys, broken placeholders and plurals, hardcoded text, and a new language. Use when a project has locale files such as messages/en.json, .po, .arb, .xliff or strings.xml and the task touches text that users see, or next-intl.
---

# Translations

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

## Check

```sh
rasp i18n check
```

- Exit `0`: no error. Read the warnings, such as untranslated or unused keys.
- Exit `1`: errors, such as `missing-key` or `placeholder-mismatch`.
- Exit `2`: a wrong setting, a locale that does not exist or a file that cannot be read.

It covers the whole repository. `--locale de` picks one language, `-q` prints only the totals: use it first on a large app.

`no locale files found`: name the layout in `rasp.toml`:

```toml
[i18n]
source = "en"
paths = ["src/lang/{locale}.json"]
```

`#i18n` or next-intl: read [nextjs.md](references/nextjs.md).

## Add or change text

1. Add the key to the source locale and use it in the code.
2. Add it to every other locale, with the same placeholders and the plural forms of that language. When translators or a service such as Crowdin fill them, change only the source locale.
3. Run `rasp i18n check` again.

When you cannot translate well, say so and leave the key missing. Never copy the source text to make the check pass.

## Move hardcoded text into the catalog

```sh
rasp i18n extract src
rasp i18n extract src/pages/About.tsx --write
```

The first only shows what would move. Code samples and test text are not for users, so name the files that are. `--write` puts `t(...)` in the code and the text in the source locale. It adds no import and no hook: add them, then build.

## Translate what is missing

```sh
rasp i18n translate --print-prompt > prompt.txt
rasp i18n translate --apply reply.json --dry-run
rasp i18n translate --apply reply.json
```

Write the answer to `reply.json` in the shape the prompt shows. A message that breaks a placeholder is rejected with exit `1`: repair it and apply again. Keep the terms the locale already uses. Delete both files at the end.

## Unused keys

A key built at run time looks unused. Search for its last part before you delete it. When the project has its own translate function, name it:

```toml
[i18n.usage]
functions = ["translate"]
```

## Do not hide findings

Do not turn a rule off under `[i18n.rules]` or add a key to `allow-untranslated-keys` because it is reported. `allow-untranslated` is for brand names and words that both languages share.
