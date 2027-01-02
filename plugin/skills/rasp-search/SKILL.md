---
name: rasp-search
description: Search file contents, find files by name and count lines of code with rasp grep, rasp files and rasp loc. Use in a project with rasp in place of rg, grep -r, find, fd, tokei or cloc, or when asked how large a codebase is or where something is used.
---

# Search and count

No `rasp` on the `PATH`? Use `npx @pulkitxm/rasp`. When it does not know a command below, update it.

All three skip what `.gitignore` and `.raspignore` name, and hidden files.

## In files

`rasp grep` takes the flags of ripgrep:

```sh
rasp grep -n "TODO" .
rasp grep -n -F "price(" src
rasp grep -l -t py "import requests" .
rasp grep -n -C 2 -g "!tests/**" "retry" .
```

- Always name a folder, `.` for this one. Without it rasp reads what is piped in, and waits when nothing comes.
- Exit `0`: something matched. Exit `1`: nothing did, which is an answer and not an error. Exit `2`: a wrong pattern or a path that cannot be read, so the answer is not complete.
- `-F` takes the text as it is, `-w` whole words, `-i` any case, `-U` more than one line.
- Before you say that something is not used, search again with `--hidden --no-ignore -g "!.git"`: workflows and dotfiles are hidden.

## Files by name

`rasp files` takes a regular expression, or a glob with `-g`, and then a folder. For a folder alone, put `.` as the expression:

```sh
rasp files config
rasp files -g "*.test.ts"
rasp files -e md . docs
rasp files -t d
```

`-H` adds hidden files and `-I` ignored ones. Exit `0` also when nothing was found; add `-q` to get exit `1` then.

## Lines of code

```sh
rasp loc
rasp loc src --files
rasp loc --output json
```

It counts code, comments and blank lines for each language. Name the folders you mean, and say what you left out: `--exclude tests` changes the number a lot.

To make sure that a pattern never comes back, add a `[[custom]]` rule to `rasp.toml` with the `rasp-config` skill.
