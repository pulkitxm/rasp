# Notes on the fix safety work

Choices made where the task left room.

- A file that `buf`, `dart analyze`, clang-tidy, a Java linter, ShellCheck,
  actionlint or sqruff cannot check ends `rasp lint` with `1`, as it does on
  main. A Python, JavaScript or TypeScript file that cannot be read, and a fixer
  that fails, end it with `2`, also with `--exit-zero`.
- `--exit-zero` is the only way to forgive a refused file. The run still names
  it.
- `rasp fmt` formats generated files, licence texts and test data, because it
  only changes the layout. Every other refused kind stays as it is.
- `[fix] include` follows each file: the nearest `rasp.toml` wins, and `--config`
  wins over all of them.
- A hash inside source code, such as a test that holds the hash of another
  source file, does not protect that file. Reading every hash in code as a list
  would refuse files that nothing checks.
- `rasp i18n` does not write a refused catalog. `extract --write` skips a refused
  component, names it and goes on with the others.
- `rasp i18n extract` skips a text whose key would sit below an existing message.
  It ran forever before.
- The commits keep the author that the environment has set.
