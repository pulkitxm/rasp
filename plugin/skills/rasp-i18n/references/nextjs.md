# Next.js with `#i18n`

An app whose code imports from `#i18n` gets that module from rasp. After you change a locale file, or use a text in another component, run:

```sh
rasp i18n generate
rasp i18n generate --check
```

Never edit the files it writes: change the locale files and run it again. `--check` ends with exit `1` when they are out of date. A wrong key or a missing value is a type error, so run `npx tsc --noEmit` too.

## Move from next-intl

Commit first, then look before you write:

```sh
rasp i18n migrate
rasp i18n migrate --write
```

`--write` writes nothing and ends with exit `1` as long as the list `to do by hand, because it cannot be moved` has a line. Each line names the file, the line and what to do. Repair the code while it still uses next-intl, then run the command again. Lines under `different after the move` are moved: tell the user about each.

Add `--force` only when the user wants the rest moved before the list is done, because the app may not build in between.

Then install the packages again, check the types and build.
