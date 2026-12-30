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

It names what it could not move, with file and line. Repair each of these, or tell the user. Then install the packages again, check the types and build.
