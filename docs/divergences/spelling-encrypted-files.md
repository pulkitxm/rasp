# Spelling: encrypted files are left alone

typos 1.53.0 checks every text file, also `config/credentials.yml.enc` of a Rails app. The encrypted text can hold letters that look like a typo, and a corrected letter makes the file unreadable for good. For example, `typos --write-changes` puts an `a` in front of the letters `n` and `d` when they stand alone between two signs, because it reads them as the word `and`.

`rasp spell` and `rasp check` do not read files that end in `.enc`, `.encrypted`, `.gpg`, `.pgp` or `.age`.
