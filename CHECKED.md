# How the notes of 0.1.7 were checked

Each statement of `RELEASE-NOTES-0.1.7.md` stands here with the files, the commands and both outputs. The notes say some of them in shorter words.

- **0.1.6** is the program of the release (`rasp-x86_64-unknown-linux-musl.tar.xz`, compared with its `SHA256SUMS`).
- **0.1.7** does not exist yet. Every statement was tried with a build of the branch that brings it. The name of the branch stands above its output. `train-67` is c6fb413ef, `wip-land-68` is 947a555a7, `wip-land-63` is dd8ae613e, `wip-land-65` is b3f8c6db3. When another of these builds gave the same, its name stands next to it.
- Every case ran in a new folder with an empty home folder, as a user that is not root, on Linux x86_64. `PROJECT` stands for that folder and `Nms` for a duration. Long outputs are cut, and say so. Blanks at line ends are left out, and a file with a conflict marker stands here with two blanks in front.
- Unless a case says otherwise, the variable `RASP_NO_DAEMON=1` was set, so that no background process of one case could touch the next.

## Before you update

### 1. `fmt --check`: MDX, or Dart, Kotlin, Ruby, Rust or Swift without its formatter. 0.1.6 skips them, 0. 0.1.7 checks them, 1.

Case `now-formatted`

```text
# a.swift
let a  =  1

# a.dart
void main(){print(1);}

# a.rb
x  =  1

# a.rs
fn a( ){}

# a.kt
fun a( )=1

# a.mdx
import A from "a"

# T
* a
* b

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt --check
exit code 0
```

wip-land-63:

```text
$ rasp fmt --check
would reformat a.dart  +3 -1
would reformat a.kt  +1 -1
would reformat a.mdx  +4 -3
would reformat a.rb  +1 -1
would reformat a.rs  +1 -1
would reformat a.swift  +1 -1
✗ 6 files need formatting
Scanned 6 files in Nms
exit code 1
```

Case `mdx`

```text
# a.mdx
# T
* a
* b

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt --check
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt --check
would reformat a.mdx  +3 -2
✗ 1 file needs formatting
Scanned 1 file in Nms
exit code 1
```

### 2. `fmt`, `check --fix`: a database migration. 0.1.6 changes it, 0. 0.1.7 leaves it alone, 1. `include = ["migrations"]` under `[fix]` brings the change back. 0.1.6 refuses new settings.

Case `migration`

```text
# migrations/001_init.sql
select  a,b from t ;

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
formatted migrations/001_init.sql  +1 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat migrations/001_init.sql
select a, b from t;
exit code 0

$ rasp fmt --check
✓ 0 files need formatting
Scanned 1 file in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
✓ formatted 0 files
Scanned 1 file in Nms
note: not changed, because they are database migrations, which are compared by checksum: migrations/001_init.sql
exit code 1

$ cat migrations/001_init.sql
select  a,b from t ;
exit code 0

$ rasp fmt --check
needs formatting migrations/001_init.sql  not fixed: a database migration, which is compared by checksum
✗ 1 file needs formatting
Scanned 1 file in Nms
note: not changed, because they are database migrations, which are compared by checksum: migrations/001_init.sql
exit code 1
```

Case `mig-check`

```text
# migrations/001_init.sql
SELECT a;
```

0.1.6:

```text
$ rasp check --fix
✓ fixed 1 problem in 1 file
✓ no problems
Checked 1 file in Nms
exit code 0

$ cat -A migrations/001_init.sql
SELECT a;$
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check --fix
migrations/001_init.sql
      1:10  warn   trailing whitespace (not fixed: a database migration, which is compared by checksum)  trailing-whitespace
         │  SELECT a;
         │           ^^
! 0 errors and 1 warning in 1 file
Checked 1 file in Nms
exit code 1

$ cat -A migrations/001_init.sql
SELECT a;  $
exit code 0
```

Case `migration-include`

```text
# rasp.toml
[fix]
include = ["migrations"]

# migrations/001_init.sql
select  a,b from t ;

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
rasp: invalid config PROJECT/rasp.toml: unknown field `fix`, expected one of `$schema`, `root`, `preset`, `files`, `rules`, `overrides`, `custom`, `agents`, `fmt`, `loc`, `lint`, `hooks`, `tasks`, `pipelines`, `env`, `sc
exit code 2

$ cat migrations/001_init.sql
select  a,b from t ;
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
formatted migrations/001_init.sql  +1 -1
✓ formatted 1 file
Scanned 2 files in Nms
exit code 0

$ cat migrations/001_init.sql
select a, b from t;
exit code 0
```

### 3. `fmt`, `check --fix`: a file that `SHA256SUMS` lists. 0.1.6 changes it, 0. 0.1.7 leaves it alone, 1.

Case `checksum`

```text
# a.json
{"a":1,
"b":2}

$ sha256sum a.json > SHA256SUMS
```

0.1.6:

```text
$ rasp fmt
formatted a.json  +1 -2
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ sha256sum -c SHA256SUMS
a.json: FAILED
sha256sum: WARNING: 1 computed checksum did NOT match
exit code 1
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
✓ formatted 0 files
Scanned 1 file in Nms
note: not changed, because they are listed in a checksum file: a.json
exit code 1

$ sha256sum -c SHA256SUMS
a.json: OK
exit code 0
```

Case `deny`

```text
# SHA256SUMS


# a.js
export {};

$ sha256sum a.js > SHA256SUMS
```

0.1.6:

```text
$ rasp check --fix
✓ fixed 1 problem in 1 file
✓ no problems
Checked 2 files in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check --fix
a.js
      1:11  warn   trailing whitespace (not fixed: a file listed in a checksum file)  trailing-whitespace
         │  export {};
         │            ^^
! 0 errors and 1 warning in 1 file
Checked 2 files in Nms
exit code 1
```

### 4. `spell --fix`: a misspelled name in code. 0.1.6 renames it, 0. 0.1.7 reports it, 1.

Case `spell-exit`

```text
# a.ts
let hiden = 1;
console.log(hiden);

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp spell --fix
✓ fixed 2 problems in 1 file
✓ no problems
Checked 1 file in Nms
exit code 0

$ cat a.ts
let hidden = 1;
console.log(hidden);
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp spell --fix
a.ts
       1:5  error  `hiden` should be `hidden` (not fixed: part of code)  typos
         │  let hiden = 1;
         │      ^^^^^
      2:13  error  `hiden` should be `hidden` (not fixed: part of code)  typos
         │  console.log(hiden);
         │              ^^^^^
✗ 2 errors and 0 warnings in 1 file
Checked 1 file in Nms
exit code 1

$ cat a.ts
let hiden = 1;
console.log(hiden);
exit code 0
```

### 5. `check`, `lint`, `fmt --check`, `spell`: a folder that may not be read. 0.1.6: 0. 0.1.7: 2. It stops nothing when `.gitignore` names it.

Case `unreadable-dir`

```text
# a.js
const a = 1;

# secret/b.js
const b = 1;

$ chmod 000 secret

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check
✓ no problems
Checked 1 file in Nms
warning: skipped secret: Permission denied (os error 13)
exit code 0

$ rasp fmt --check
✓ 0 files need formatting
Scanned 1 file in Nms
warning: skipped secret: Permission denied (os error 13)
exit code 0

$ rasp lint
a.js
       1:7  warn   Variable 'a' is declared but never used. Unused variables should start with a '_'.: Consider removing this declaration.  oxlint/eslint/no-unused-vars
! 0 errors and 1 warning in 1 file
Linted 1 file in Nms
warning: skipped secret: Permission denied (os error 13)
exit code 0

$ rasp spell
✓ no problems
Checked 1 file in Nms
warning: skipped secret: Permission denied (os error 13)
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
✗ incomplete: check could not read every file
Checked 1 file in Nms
rasp: cannot read secret: permission denied; make the folder readable, or add it to .gitignore
exit code 2

$ rasp fmt --check
failed secret  cannot read it: permission denied; make the folder readable, or add it to .gitignore
✗ 0 files need formatting, 1 file could not be formatted
Scanned 1 file in Nms
exit code 2

$ rasp lint
a.js
       1:7  warn   Variable 'a' is declared but never used. Unused variables should start with a '_'.: Consider removing this declaration.  oxlint/eslint/no-unused-vars
! 0 errors and 1 warning in 1 file
✗ incomplete: lint could not read every file
Linted 1 file in Nms
rasp: cannot read secret: permission denied; make the folder readable, or add it to .gitignore
exit code 2

$ rasp spell
✗ incomplete: spell could not read every file
Checked 1 file in Nms
rasp: cannot read secret: permission denied; make the folder readable, or add it to .gitignore
exit code 2
```

Case `unreadable-ignored`

```text
# .gitignore
secret/

# a.js
const a = 1;

# secret/b.js
const b = 1;

$ chmod 000 secret

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check
✓ no problems
Checked 2 files in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
✓ no problems
Checked 2 files in Nms
exit code 0
```

### 6. `lint`: Go, cargo or the Dart SDK is missing. 0.1.6: 0. 0.1.7: 2. `govet`, `clippy` or `dart = "off"` under `[rules]` turns the check off.

Case `go-missing`

```text
# go.mod
module example.com/a

go 1.21

# a.go
package a

func A() int { return 1 }

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 2 files in Nms
warning: Go is not installed, so Go files were only checked for what vet finds without types; install Go or set RASP_GO
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
✗ incomplete: Go is not installed
Skipped 2 files: 2 only partly linted without Go
Checked 0 files in Nms
rasp: Go is not installed, so go vet only ran the checks that need no types on 2 files; install Go or set RASP_GO, or turn it off with `govet = "off"` under [rules]
exit code 2
```

Case `go-off`

```text
# rasp.toml
[rules]
govet = "off"

# go.mod
module example.com/a

go 1.21

# a.go
package a

func A() int { return 1 }

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 2 files in Nms
warning: Go is not installed, so Go files were only checked for what vet finds without types; install Go or set RASP_GO
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
⊘ no file was checked
Skipped 2 files: 2 turned off in the config
Checked 0 files in Nms
exit code 0
```

Case `cargo-missing`

```text
# Cargo.toml
[package]
name = "a"
version = "0.1.0"
edition = "2021"

# src/lib.rs
pub fn a() -> i32 {
    1
}

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 0 files in Nms
warning: cargo is not installed, so Rust files were not linted; install Rust with rustup or set RASP_CARGO
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
✗ incomplete: cargo is not installed
Skipped 1 file: 1 not linted without cargo
Checked 0 files in Nms
rasp: cargo is not installed, so clippy did not lint 1 file; install Rust with rustup or set RASP_CARGO, or turn it off with `clippy = "off"` under [rules]
exit code 2
```

Case `cargo-off`

```text
# rasp.toml
[rules]
clippy = "off"

# Cargo.toml
[package]
name = "a"
version = "0.1.0"
edition = "2021"

# src/lib.rs
pub fn a() -> i32 {
    1
}

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 0 files in Nms
warning: cargo is not installed, so Rust files were not linted; install Rust with rustup or set RASP_CARGO
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
⊘ no file was checked
Skipped 1 file: 1 turned off in the config
Checked 0 files in Nms
exit code 0
```

Case `dart-off`

```text
# pubspec.yaml
name: a
environment:
  sdk: ^3.0.0

# a.dart
void main() {}

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 0 files in Nms
warning: the Dart SDK is not installed, so Dart files were not linted; install it or set RASP_DART
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
✗ incomplete: the Dart SDK is not installed
Skipped 2 files: 2 only partly linted without the Dart SDK
Checked 0 files in Nms
rasp: the Dart SDK is not installed, so dart analyze only ran the rules that need no types on 2 files; install it or set RASP_DART, or turn it off with `dart = "off"` under [rules]
exit code 2
```

Case `dart-turned-off`

```text
# rasp.toml
[rules]
dart = "off"

# pubspec.yaml
name: a
environment:
  sdk: ^3.0.0

# a.dart
void main() {}

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 0 files in Nms
warning: the Dart SDK is not installed, so Dart files were not linted; install it or set RASP_DART
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
⊘ no file was checked
Skipped 2 files: 2 turned off in the config
Checked 0 files in Nms
exit code 0
```

### 7. `lint`: a tflint plugin, and no tflint. 0.1.6 downloads tflint. 0.1.7: 2. `skip_plugins = true` under `[lint.terraform]` accepts it.

Case `tflint-net`

```text
# .tflint.hcl
plugin "aws" {
  enabled = true
  version = "0.40.0"
  source  = "github.com/terraform-linters/tflint-ruleset-aws"
}

# a.tf
terraform {
  required_version = ">= 1.0"
}
```

0.1.6:

```text
$ rasp lint
✗ incomplete: tflint could not run
Checked 1 file in Nms
warning: tflint could not run, so its files were not linted: tflint --init failed: Installing "aws" plugin...Failed to install a plugin; Failed to fetch GitHub releases: GET https://api.github.com/repos/terraform-linters
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
✗ incomplete: tflint could not lint every file
Checked 0 files in Nms
rasp: tflint could not lint .tflint.hcl: the rules of its plugins aws did not run, because rasp does not have them and tflint is not installed. Install tflint or set RASP_TFLINT, or accept this with `skip_plugins = true`
exit code 2
```

Case `tflint-plugin`

```text
# .tflint.hcl
plugin "aws" {
  enabled = true
  version = "0.40.0"
  source  = "github.com/terraform-linters/tflint-ruleset-aws"
}

# a.tf
terraform {
  required_version = ">= 1.0"
}
```

0.1.6:

```text
$ RASP_OFFLINE=1 rasp lint
✗ incomplete: tflint could not be installed
Checked 1 file in Nms
rasp: tflint 0.66.0 could not be installed: tflint 0.66.0 is not installed and RASP_OFFLINE is set
exit code 2

$ printf "[lint.terraform]\nskip_plugins = true\n" > rasp.toml; RASP_OFFLINE=1 rasp lint
rasp: invalid config PROJECT/rasp.toml: unknown field `skip_plugins`, expected `config` in [lint.terraform]
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ RASP_OFFLINE=1 rasp lint
✗ incomplete: tflint could not lint every file
Checked 0 files in Nms
rasp: tflint could not lint .tflint.hcl: the rules of its plugins aws did not run, because rasp does not have them and tflint is not installed. Install tflint or set RASP_TFLINT, or accept this with `skip_plugins = true`
exit code 2

$ printf "[lint.terraform]\nskip_plugins = true\n" > rasp.toml; RASP_OFFLINE=1 rasp lint
✓ no problems
Checked 1 file in Nms
warning: the rules of the tflint plugins aws in .tflint.hcl did not run, because `skip_plugins` is set
exit code 0
```

The network of the test machine did not let tflint fetch its plugin. The output of 0.1.6 shows that it had downloaded and started tflint.

### 8. `fmt --check`: SQL that does not parse, or JavaScript that is not UTF-8. 0.1.6: 0. 0.1.7: 2. `exclude` leaves the file out.

Case `sql-unread`

```text
# q.sql
SELECT FROM WHERE ((;

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt --check
✓ 0 files need formatting
Scanned 1 file in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt --check
failed q.sql  the file could not be parsed: Couldn't find closing bracket for opening bracket, so it was not checked
✗ 0 files need formatting, 1 file could not be formatted
Scanned 1 file in Nms
note: no SQL dialect is set and ansi cannot read every file, so rasp tried ansi for 1 file (nothing points to another) and could not read it; to set one, write `dialect` under [sql] in rasp.toml
exit code 2
```

Case `not-utf8`

```text
# a.js
b'const a = "\xe9";\n'

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt --check
warning: a.js could not be read as UTF-8 text, so it was left unformatted
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt --check
⊘ 0 files need formatting, 1 file skipped
Scanned 0 files in Nms
warning: a.js could not be read as UTF-8 text, so it was left unformatted
rasp: 1 file was not checked: 1 could not be read as UTF-8 text
  a.js: could not be read as UTF-8 text
exit code 2
```

Case `excluded`

```text
# rasp.toml
[files]
exclude = ["q.sql", "a.js"]

# q.sql
SELECT FROM WHERE ((;

# a.js
b'const a = "\xe9";\n'

# b.js
export {};

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt --check
✓ 0 files need formatting
Scanned 2 files in Nms
exit code 0

$ rasp lint
a.js
       1:1  error  Failed to open file PROJECT/a.js with error "invalid utf-8 sequence of 1 bytes from index 11"  oxlint/oxlint
q.sql
      1:20  error  Couldn't find closing bracket for opening bracket.  sqruff/????
         │  SELECT FROM WHERE ((;
         │                     ^
✗ 2 errors and 0 warnings in 2 files
Linted 3 files in Nms
exit code 1
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt --check
✓ 0 files need formatting
Scanned 2 files in Nms
exit code 0

$ rasp lint
a.js
       1:1  error  Failed to open file PROJECT/a.js with error "invalid utf-8 sequence of 1 bytes from index 11"  oxlint/oxlint
q.sql
      1:20  error  Couldn't find closing bracket for opening bracket.  sqruff/????
         │  SELECT FROM WHERE ((;
         │                     ^
✗ 2 errors and 0 warnings in 2 files
✗ incomplete: sqruff could not lint every file; lint could not read every file
Linted 1 file in Nms
... 3 more lines
exit code 2
```

### 9. `fmt`: a named file that has no formatter. 0.1.6: 0. 0.1.7: 2. `--ignore-unknown` makes it 0.

Case `named-unknown`

```text
# a.zzz
x

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt a.zzz
exit code 0

$ rasp fmt --ignore-unknown a.zzz
error: unexpected argument '--ignore-unknown' found
  tip: a similar argument exists: '--ignore-path'
Usage: rasp fmt [OPTIONS] [FILES]...
For more information, try '--help'.
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt a.zzz
failed a.zzz  rasp has no formatter for it; leave it out or pass --ignore-unknown
✗ formatted 0 files, 1 file could not be formatted
Scanned 0 files in Nms
exit code 2

$ rasp fmt --ignore-unknown a.zzz
⊘ formatted 0 files, 1 file skipped
Scanned 0 files in Nms
warning: a.zzz has no formatter in rasp, so it was left unformatted
exit code 0
```

### 10. `fmt`: a Prettier config that runs code. 0.1.6 runs it, 0. 0.1.7: 2. A plain object works, and `rasp run` runs it.

Case `prettier-runs`

```text
# prettier.config.mjs
import { writeFileSync } from "node:fs";
writeFileSync("ran.txt", "");
export default { semi: false };

# a.js
const a = 1;

# package.json
{ "name": "a", "private": true }
```

0.1.6:

```text
$ rasp fmt a.js
formatted a.js  +1 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ ls
a.js
package.json
prettier.config.mjs
ran.txt
exit code 0
```

train-67:

```text
$ rasp fmt a.js
failed prettier.config.mjs  top-level statements that are not declarations cannot be read statically, and `rasp fmt` runs no code of a project to find the options; write the config as a plain object or, if you trust this
✗ formatted 0 files, 1 file could not be formatted
Scanned 1 file in Nms
exit code 2

$ ls
a.js
package.json
prettier.config.mjs
exit code 0
```

Case `prettier-plain`

```text
# prettier.config.mjs
export default { printWidth: 100, semi: false };

# a.js
const a = 1;

# package.json
{ "name": "a", "private": true }

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
formatted a.js  +1 -1
formatted package.json  +4 -1
formatted prettier.config.mjs  +1 -1
✓ formatted 3 files
Scanned 3 files in Nms
exit code 0

$ cat a.js
const a = 1
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
formatted a.js  +1 -1
formatted package.json  +4 -1
formatted prettier.config.mjs  +1 -1
✓ formatted 3 files
Scanned 3 files in Nms
exit code 0

$ cat a.js
const a = 1
exit code 0
```

Case `prettier-task`

```text
# rasp.toml
[tasks.fmt]
run = "rasp fmt"
cache = false

# prettier.config.mjs
const w = 60 + 40;
export default { printWidth: w, semi: false };

# a.js
const a = 1;

# package.json
{ "name": "a", "private": true }
```

0.1.6:

```text
$ rasp run fmt
rasp run fmt task: 1 task, up to 4 at once
✓ fmt Nms
  formatted a.js  +1 -1
  formatted package.json  +4 -1
  formatted prettier.config.mjs  +2 -2
  ✓ formatted 3 files
  Scanned 4 files in Nms
✓ task fmt: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0

$ cat a.js
const a = 1
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp run fmt
rasp run fmt task: 1 task, up to 4 at once
✓ fmt Nms
  formatted a.js  +1 -1
  formatted package.json  +4 -1
  formatted prettier.config.mjs  +2 -2
  ✓ formatted 3 files
  Scanned 4 files in Nms
✓ task fmt: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0

$ cat a.js
const a = 1
exit code 0
```

### 11. `check`: a conflict marker in a file that is not UTF-8. 0.1.6: 0. 0.1.7: 1.

Case `latin1-conflict`

```text
# a.js
  b'// \xe9\n<<<<<<< HEAD\nconst a = 1;\n=======\nconst a = 2;\n>>>>>>> b\n'

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check
✓ no problems
Checked 1 file in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
a.js
       2:1  error  merge conflict marker (not fixed: a file in another encoding than UTF-8)  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
       6:1  error  merge conflict marker (not fixed: a file in another encoding than UTF-8)  conflict-markers
         │  >>>>>>> b
         │  ^^^^^^^^^
✗ 2 errors and 0 warnings in 1 file
Checked 1 file in Nms
exit code 1
```

### 12. `deadcode`: a Python file that does not parse. 0.1.6: 0. 0.1.7: 2.

Case `py-dead`

```text
# pyproject.toml
[project]
name = "a"
version = "1"

# a.py
def f(:

# b.py
x = 1
print(x)
```

0.1.6:

```text
$ rasp deadcode
warning: skipped a.py: Expected a parameter or the end of the parameter list at byte range 6..7
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp deadcode
rasp: cannot check a.py: Expected a parameter or the end of the parameter list at byte range 6..7
exit code 2
```

### 13. The GitHub Action fails when a file was not checked. `strict: false` turns that off.

Case `action`

```text
# rasp.toml
[tasks.check]
step = "check"
cache = false
[pipelines.ci]
tasks = ["check"]

# a.js
b'const a = 1;\x00\n'

$ git init -q
```

0.1.6:

```text
$ unset RASP_STRICT; rasp run ci
rasp run ci pipeline: 1 task, up to 4 at once
✓ check Nms
✓ pipeline ci: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0

$ RASP_STRICT=true rasp run ci
rasp run ci pipeline: 1 task, up to 4 at once
✓ check Nms
✓ pipeline ci: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0

$ RASP_STRICT=false rasp run ci
rasp run ci pipeline: 1 task, up to 4 at once
✓ check Nms
✓ pipeline ci: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ unset RASP_STRICT; rasp run ci
rasp run ci pipeline: 1 task, up to 4 at once
⊘ check Nms
  Skipped 1 file: 1 contains a NUL byte
⊘ pipeline ci: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0

$ RASP_STRICT=true rasp run ci
rasp run ci pipeline: 1 task, up to 4 at once
✗ check failed, exit 2, Nms
  rasp: strict mode: 1 file was not checked: 1 contains a NUL byte
    a.js: contains a NUL byte
  Skipped 1 file: 1 contains a NUL byte
✗ pipeline ci: 0 passed (0 cached), 1 failed, 0 skipped in Nms
exit code 1

$ RASP_STRICT=false rasp run ci
rasp run ci pipeline: 1 task, up to 4 at once
⊘ check Nms
  Skipped 1 file: 1 contains a NUL byte
⊘ pipeline ci: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0
```

The action itself runs only on GitHub, so this shows its file and, above, what the variable does that it sets.

0.1.6:

```text
$ grep -i strict action.yml
exit code 1
```

train-67:

```text
$ grep -i strict action.yml
  strict:
    description: Fail the pipeline when fmt, lint, check or spell did not check a file it was expected to, such as a file over the size limit or one that is not UTF-8 text. When empty, a RASP_STRICT variable set on the step decides, and without one the run is strict
        RASP_STRICT_INPUT: ${{ inputs.strict }}
        if [ -n "$RASP_STRICT_INPUT" ]; then
          export RASP_STRICT="$RASP_STRICT_INPUT"
        elif [ -z "${RASP_STRICT+set}" ]; then
          export RASP_STRICT=true
exit code 0
```

### 14. `ci`, `watch`, `lsp`, `daemon` and `licenses` are commands now. For a folder of that name write `rasp check ci`.

Case `folder-ci`

```text
# ci/a.js
  <<<<<<< HEAD

# watch/a.js
  <<<<<<< HEAD

$ git init -q; git add -f .; git commit -qm a
```

0.1.6:

```text
$ rasp ci --help | head -2
One fast binary that keeps any project clean
exit code 0

$ rasp ci | tail -3
✗ 1 error and 0 warnings in 1 file
Checked 1 file in Nms
exit code 0

$ rasp check ci | tail -2
✗ 1 error and 0 warnings in 1 file
Checked 1 file in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci --help | head -2
Run the project's CI on this machine: the ci pipeline of rasp.toml, with a summary and the time of
each task
exit code 0

$ rasp ci | tail -3
  lint   failed   Nms
run one again with `rasp ci --job check`
✗ pipeline ci: 0 passed (0 cached), 3 failed, 0 skipped in Nms
exit code 0

$ rasp check ci | tail -2
✗ 1 error and 0 warnings in 1 file
Checked 1 file in Nms
exit code 0
```

Case `help`

```text
PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp watch --help | head -3
One fast binary that keeps any project clean
Usage: rasp [OPTIONS] [PATHS]...
exit code 0

$ rasp lsp --help | head -3
One fast binary that keeps any project clean
Usage: rasp [OPTIONS] [PATHS]...
exit code 0

$ rasp ci --help | head -30
One fast binary that keeps any project clean
Usage: rasp [OPTIONS] [PATHS]...
       rasp <COMMAND>
... 25 more lines
exit code 0

$ rasp daemon --help | head -12
One fast binary that keeps any project clean
Usage: rasp [OPTIONS] [PATHS]...
       rasp <COMMAND>
... 7 more lines
exit code 0

$ rasp licenses | head -3
rasp: no such path licenses: No such file or directory (os error 2)
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp watch --help | head -3
Watch the project and check what changed, and what depends on it, after every save
Usage: rasp watch [OPTIONS] [PATHS]...
exit code 0

$ rasp lsp --help | head -3
Run a language server over stdio: findings, formatting and fixes as you type, in any editor
Usage: rasp lsp [OPTIONS]
exit code 0

$ rasp ci --help | head -30
Run the project's CI on this machine: the ci pipeline of rasp.toml, with a summary and the time of
each task
Usage: rasp ci [OPTIONS]
... 24 more lines
exit code 0

$ rasp daemon --help | head -12
Show or stop the background process that keeps this project's results in memory
Usage: rasp daemon <COMMAND>
Commands:
... 6 more lines
exit code 0

$ rasp licenses | head -3
MIT License
Copyright (c) 2026 Pulkit
exit code 0
```

### 15. Folders named `thirdparty` or `3rdparty` are left out, as `third_party` was. `vendored = true` under `[files]` brings them back.

Case `thirdparty`

```text
# thirdparty/a.js
  debugger;
  <<<<<<< HEAD

# 3rdparty/a.js
  debugger;
  <<<<<<< HEAD

# third_party/a.js
  <<<<<<< HEAD

# a.js
const a = 1;

$ printf '[files]\nvendored = true\n' > v.toml

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check
3rdparty/a.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
         │  ^^^^^^^^^
       2:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
thirdparty/a.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
         │  ^^^^^^^^^
       2:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
... 2 more lines
exit code 1

$ rasp check --config v.toml
3rdparty/a.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
         │  ^^^^^^^^^
       2:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
third_party/a.js
       1:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
thirdparty/a.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
... 6 more lines
exit code 1
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
✓ no problems
Left out 3 folders by default: 3rdparty, third_party, thirdparty; name a folder to include it
Checked 2 files in Nms
exit code 0

$ rasp check --config v.toml
3rdparty/a.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
         │  ^^^^^^^^^
       2:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
third_party/a.js
       1:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
thirdparty/a.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
... 6 more lines
exit code 1
```

### 16. A `build` folder that git tracks is checked. A folder name in `exclude` leaves out everything in it.

Case `build-dir`

```text
# build/a.js
  <<<<<<< HEAD

# a.js
export {};

$ git init -q; git add -f .; git commit -qm a
```

0.1.6:

```text
$ rasp check
✓ no problems
Checked 1 file in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
build/a.js
       1:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
✗ 1 error and 0 warnings in 1 file
Checked 2 files in Nms
exit code 1
```

Case `excl-dir`

```text
# rasp.toml
[files]
exclude = ["legacy"]

# legacy/a.js
  <<<<<<< HEAD

# a.js
export {};

$ git init -q; git add -f .; git commit -qm a
```

0.1.6:

```text
$ rasp check
legacy/a.js
       1:1  error  merge conflict marker  conflict-markers
         │  <<<<<<< HEAD
         │  ^^^^^^^^^^^^
✗ 1 error and 0 warnings in 1 file
Checked 3 files in Nms
exit code 1
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
✓ no problems
Checked 2 files in Nms
exit code 0
```

### 17. A `rasp.toml` in a package counts from the root too. A broken one ends the run with 2.

Case `nested-config`

```text
# packages/a/rasp.toml
[rules]
debug-leftovers = "off"

# packages/a/a.js
debugger;

# packages/b/b.js
debugger;

$ git init -q

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check
packages/a/a.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
         │  ^^^^^^^^^
packages/b/b.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
         │  ^^^^^^^^^
! 0 errors and 2 warnings in 2 files
... 1 more lines
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
packages/b/b.js
       1:1  warn   debug leftover `debugger;`  debug-leftovers
         │  debugger;
         │  ^^^^^^^^^
! 0 errors and 1 warning in 1 file
Checked 3 files in Nms
exit code 0
```

Case `nested-broken`

```text
# a.js
export {};

# old/rasp.toml
[nope]
x = 1

# old/b.js
export {};

$ git init -q
```

0.1.6:

```text
$ rasp check
✓ no problems
Checked 3 files in Nms
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check
rasp: invalid config PROJECT/old/rasp.toml: unknown field `nope`, expected one of `$schema`, `root`, `preset`, `files`, `rules`, `overrides`, `custom`, `agents`, `ci`, `fix`, `fmt`, `loc`, `lint`, `sql`, `hooks`, `tasks`
exit code 2
```

### 18. Most settings and options that name nothing, such as `files = []` or `deadcode --include bogus`, end the run with 2.

Case `empty-files`

```text
# rasp.toml
[[overrides]]
files = []
rules = { secrets = "off" }

# a.js
const a = 1;

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check
✓ no problems
Checked 2 files in Nms
exit code 0
```

train-67:

```text
$ rasp check
rasp: invalid config PROJECT/rasp.toml: an empty list of files (name at least one glob, such as `src/**`) in [overrides.files]
exit code 2
```

Case `bad-options`

```text
# package.json
{"name":"a","private":true}

# a.js
console.log(1);

$ git init -q

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp deadcode --include bogus
exit code 0
```

train-67:

```text
$ rasp deadcode --include bogus
rasp: unknown issue type `bogus` in --include; known types are files, dependencies, devDependencies, optionalPeerDependencies, unlisted, binaries, unresolved, exports, nsExports, types, nsTypes, enumMembers, namespaceMem
exit code 2
```

Case `engine-rule`

```text
# rasp.toml
[rules]
"nolint/x" = "off"

# a.js
export {};
```

0.1.6:

```text
$ printf "[rules]\nmax-lines = { level = \"warn\", maxx = 3 }\n" > rasp.toml; rasp check
✓ no problems
Checked 2 files in Nms
exit code 0

$ printf "[[fmt.overrides]]\nfiles = []\noptions = { semi = false }\n" > rasp.toml; rasp fmt --check
✓ 0 files need formatting
Scanned 2 files in Nms
exit code 0
```

train-67:

```text
$ printf "[rules]\nmax-lines = { level = \"warn\", maxx = 3 }\n" > rasp.toml; rasp check
rasp: unknown option `maxx` of rule `max-lines` in [rules]; it takes `level` and `max`
exit code 2

$ printf "[[fmt.overrides]]\nfiles = []\noptions = { semi = false }\n" > rasp.toml; rasp fmt --check
rasp: invalid config PROJECT/rasp.toml: an empty list of files (name at least one glob, such as `src/**`) in [fmt.overrides.files]
exit code 2
```

Case `i18n-locale`

```text
# rasp.toml
[i18n]
locales = ["en","xx-nope!"]

# messages/en.json
{"a":"A"}

# messages/de.json
{"a":"A"}

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp i18n check
✓ no problems
Checked 2 files in Nms
exit code 0
```

train-67 (the same with wip-land-68):

```text
$ rasp i18n check
rasp: `locales` in [i18n] is xx-nope!, which no locale file has; found de, en
exit code 2
```

### 19. The JSON of `rasp fmt --check` is an object with `diagnostics` and `skipped`, not a list.

Case `json-format`

```text
# a.js
const a  = 1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt --check --output-format json
[
  {
    "cell": null,
    "code": "unformatted",
    "end_location": {
      "column": 1,
      "row": 1
    },
    "filename": "PROJECT/a.js",
    "fix": null,
    "location": {
      "column": 1,
      "row": 1
    },
    "message": "File would be reformatted",
    "name": "unformatted",
    "noqa_row": null,
    "severity": "error",
    "url": null
  }
]
exit code 1
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt --check --output-format json
{
  "diagnostics": [
    {
      "cell": null,
      "code": "unformatted",
      "end_location": {
        "column": 1,
        "row": 1
      },
      "filename": "PROJECT/a.js",
      "fix": null,
      "location": {
        "column": 1,
        "row": 1
      },
      "message": "File would be reformatted",
      "name": "unformatted",
      "noqa_row": null,
      "severity": "error",
      "url": null
    }
  ],
  "skipped": []
}
exit code 1
```

### 20. A RuboCop config that loads code of the project ends `rasp fmt` with 2. `allow_unfollowed_settings = true` under `[ruby]` accepts it.

Case `rubocop-code`

```text
# .rubocop.yml
require: ./lib/cops.rb

# lib/cops.rb


# a.rb
x  =  1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
✓ formatted 0 files
Scanned 1 file in Nms
exit code 0

$ cat a.rb
x  =  1
exit code 0
```

train-67:

```text
$ rasp fmt
failed .rubocop.yml  rasp did not follow the cops from ./lib/cops.rb, so the Ruby files that use this configuration were not fully checked and are not rewritten. Only RuboCop follows that, and with this configuration it 
✗ formatted 0 files, 2 files could not be formatted
Scanned 3 files in Nms
exit code 2

$ cat a.rb
x  =  1
exit code 0
```

Case `rubocop-allow`

```text
# rasp.toml
[ruby]
allow_unfollowed_settings = true

# .rubocop.yml
require: ./lib/cops.rb

# lib/cops.rb


# a.rb
x  =  1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
rasp: invalid config PROJECT/rasp.toml: unknown field `ruby`, expected one of `$schema`, `root`, `preset`, `files`, `rules`, `overrides`, `custom`, `agents`, `fmt`, `loc`, `lint`, `hooks`, `tasks`, `pipelines`, `env`, `s
exit code 2

$ cat a.rb
x  =  1
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
formatted a.rb  +1 -1
✓ formatted 1 file
Scanned 4 files in Nms
warning: .rubocop.yml: rasp did not follow the cops from ./lib/cops.rb, and allow_unfollowed_settings accepts that
exit code 0

$ cat a.rb
x = 1
exit code 0
```

### 21. `RASP_OFFLINE=0` means off. In 0.1.6 every value meant on.

Case `switches`

```text
# a.sh
#!/bin/sh
echo $1

environment: RASP_OFFLINE=0 RASP_TOOLS_MIRROR=http://127.0.0.1:9

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✗ incomplete: shellcheck could not be installed
Checked 1 file in Nms
rasp: shellcheck 0.12.0 could not be installed: shellcheck 0.12.0 is not installed and RASP_OFFLINE is set
exit code 2
```

train-67:

```text
$ rasp lint
✗ incomplete: shellcheck could not be installed
Skipped 1 file: 1 not linted without shellcheck
Checked 0 files in Nms
rasp: retrying download of shellcheck 0.12.0 (attempt 2 of 3): io: Connection refused (os error 111)
rasp: retrying download of shellcheck 0.12.0 (attempt 3 of 3): io: Connection refused (os error 111)
rasp: shellcheck 0.12.0 could not be installed: cannot install shellcheck 0.12.0 in /tmp/htq_eebcz/.cache/rasp/tools: cannot download shellcheck 0.12.0 from http://127.0.0.1:9/github.com/koalaman/shellcheck/releases/down
exit code 2
```

Case `offline-values`

```text
# a.sh
#!/bin/sh
echo $1

environment: RASP_TOOLS_MIRROR=http://127.0.0.1:9

PATH holds git and the basic tools only
```

0.1.6:

```text
$ RASP_OFFLINE=1 rasp lint 2>&1 | grep -c "RASP_OFFLINE is set"
1
exit code 0

$ RASP_OFFLINE=false rasp lint 2>&1 | grep -c "RASP_OFFLINE is set"
1
exit code 0

$ RASP_OFFLINE=no rasp lint 2>&1 | grep -c "RASP_OFFLINE is set"
1
exit code 0
```

train-67 (the same with wip-land-68):

```text
$ RASP_OFFLINE=1 rasp lint 2>&1 | grep -c "RASP_OFFLINE is set"
1
exit code 0

$ RASP_OFFLINE=false rasp lint 2>&1 | grep -c "RASP_OFFLINE is set"
0
exit code 1

$ RASP_OFFLINE=no rasp lint 2>&1 | grep -c "RASP_OFFLINE is set"
0
exit code 1
```

### 22. Variables that name a program rasp no longer starts, such as `RASP_CLANG_FORMAT` or `RASP_HADOLINT`, have no effect.

Case `env-clang_format`

```text
# a.c
int main( void ){return 0;}

$ printf '#!/bin/sh\necho used >> /tmp/used.$PPID\necho used >&2\nexit 3\n' > ../tool; chmod +x ../tool
```

0.1.6:

```text
$ RASP_CLANG_FORMAT=$PWD/../tool rasp fmt
failed a.c  used
✗ formatted 0 files, 1 file could not be formatted
Scanned 1 file in Nms
exit code 2

$ cat a.c
int main( void ){return 0;}
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ RASP_CLANG_FORMAT=$PWD/../tool rasp fmt
formatted a.c  +1 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat a.c
int main(void) { return 0; }
exit code 0
```

Case `env-hadolint`

```text
# Dockerfile
FROM debian

$ printf '#!/bin/sh\necho used >&2\nexit 3\n' > ../tool; chmod +x ../tool
```

0.1.6:

```text
$ RASP_HADOLINT=$PWD/../tool rasp lint 2>&1 | cut -c1-200
✗ incomplete: hadolint could not run
Checked 1 file in Nms
warning: hadolint could not run, so its files were not linted: hadolint failed: used
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68):

```text
$ RASP_HADOLINT=$PWD/../tool rasp lint 2>&1 | cut -c1-200
Dockerfile
       1:1  error  the base image has no tag  hadolint/DL3006
         │  FROM debian
         │  ^
✗ 1 error and 0 warnings in 1 file
Checked 1 file in Nms
warning: RASP_HADOLINT has no effect: rasp checks Dockerfiles itself and does not run hadolint
exit code 0
```

## New

### 23. `rasp ci import` reads the checks from GitHub Actions, GitLab CI, a Makefile, a justfile, a Taskfile or `package.json`. `rasp ci` runs them.

Case `ci-import-write`

```text
# .github/workflows/ci.yml
on: push
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - run: sh test.sh

# test.sh
exit 0

$ git init -q; git add .; git commit -qm a
```

0.1.6:

```text
$ rasp ci import
rasp: no such path ci: No such file or directory (os error 2)
exit code 2

$ cat rasp.toml
cat: rasp.toml: No such file or directory
exit code 1

$ rasp ci
rasp: no such path ci: No such file or directory (os error 2)
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci import
imported 1 task from .github/workflows/ci.yml into rasp.toml
  test
next: read the tasks, then run `rasp ci`
Imported 1 task in Nms
exit code 0

$ cat rasp.toml
[tasks.test]
source = ".github/workflows/ci.yml#test"
cache = true
env = { CI = "true" }
shell = "bash"
run = "sh test.sh"
[pipelines.ci]
description = "What the hosted CI runs, on this machine"
fail_fast = false
tasks = ["test"]
exit code 0

$ rasp ci
rasp ci pipeline: 1 task, up to 4 at once
✓ test Nms
summary
  test  passed   Nms
✓ pipeline ci: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0
```

Case `gitlab`

```text
# .gitlab-ci.yml
test:
  script:
    - sh test.sh

# test.sh
exit 0

$ git init -q; git add .; git commit -qm a
```

0.1.6:

```text
$ rasp ci import
rasp: no such path ci: No such file or directory (os error 2)
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci import
imported 1 task from .gitlab-ci.yml into rasp.toml
  test
next: read the tasks, then run `rasp ci`
Imported 1 task in Nms
exit code 0
```

Case `imp-make`

```text
# Makefile
test:
	sh test.sh

# test.sh
exit 0

$ git init -q; git add .; git commit -qm a
```

0.1.6:

```text
$ rasp ci import
rasp: no such path ci: No such file or directory (os error 2)
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci import
imported 1 task from Makefile into rasp.toml
  test
next: read the tasks, then run `rasp ci`
Imported 1 task in Nms
exit code 0
```

Case `imp-just`

```text
# justfile
test:
  sh test.sh

# test.sh
exit 0

$ git init -q; git add .; git commit -qm a
```

0.1.6:

```text
$ rasp ci import
rasp: no such path ci: No such file or directory (os error 2)
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci import
imported 1 task from justfile into rasp.toml
  test
next: read the tasks, then run `rasp ci`
Imported 1 task in Nms
exit code 0
```

Case `imp-task`

```text
# Taskfile.yml
version: '3'
tasks:
  test:
    cmds:
      - sh test.sh

# test.sh
exit 0

$ git init -q; git add .; git commit -qm a
```

0.1.6:

```text
$ rasp ci import
rasp: no such path ci: No such file or directory (os error 2)
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci import
imported 1 task from Taskfile.yml into rasp.toml
  test
next: read the tasks, then run `rasp ci`
Imported 1 task in Nms
exit code 0
```

Case `imp-npm`

```text
# package.json
{ "name": "a", "private": true, "scripts": { "test": "sh test.sh" } }

# test.sh
exit 0

$ git init -q; git add .; git commit -qm a
```

0.1.6:

```text
$ rasp ci import
rasp: no such path ci: No such file or directory (os error 2)
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci import
imported 1 task from package.json into rasp.toml
  test
next: read the tasks, then run `rasp ci`
Imported 1 task in Nms
exit code 0
```

### 24. `rasp hooks install --local-ci` runs them before every push.

Case `ci-out`

```text
# .github/workflows/ci.yml
on: push
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - run: sh test.sh

# test.sh
exit 1

$ git init -q; git add .; git commit -qm a; git init -q --bare ../r.git; git remote add origin ../r.git
```

0.1.6:

```text
$ rasp ci import
rasp: no such path ci: No such file or directory (os error 2)
exit code 2

$ rasp ci
rasp: no such path ci: No such file or directory (os error 2)
exit code 2

$ rasp hooks install --local-ci
error: unexpected argument '--local-ci' found
Usage: rasp hooks install [OPTIONS]
For more information, try '--help'.
exit code 2

$ git push origin HEAD:main
To ../r.git
 * [new branch]      HEAD -> main
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp ci import
imported 1 task from .github/workflows/ci.yml into rasp.toml
  test
next: read the tasks, then run `rasp ci`
Imported 1 task in Nms
exit code 0

$ rasp ci
rasp ci pipeline: 1 task, up to 4 at once
✗ test failed, exit 1, Nms
summary
  test  failed   Nms
run one again with `rasp ci --job test`
✗ pipeline ci: 0 passed (0 cached), 1 failed, 0 skipped in Nms
exit code 1

$ rasp hooks install --local-ci
wrote the hooks to PROJECT/rasp.toml
pre-commit runs: rasp fmt --check --staged
pre-commit runs: rasp lint --staged
pre-commit runs: rasp spell --staged
pre-commit runs: rasp schema validate --staged
pre-push runs: rasp ci --push
installed pre-commit -> .git/hooks/pre-commit
installed pre-push -> .git/hooks/pre-push
Installed 2 hooks in Nms
exit code 0

$ git push origin HEAD:main
note: some files differ from the commit you push; rasp checks the files as they are now
rasp ci pipeline: 1 task, up to 4 at once
✗ test failed, exit 1, Nms
summary
  test  failed   Nms
run one again with `rasp ci --job test`
✗ pipeline ci: 0 passed (0 cached), 1 failed, 0 skipped in Nms
the push is stopped; to push anyway, set RASP_SKIP_HOOKS=pre-push
rasp hooks pre-push
> local ci
  fail local ci exit 1, Nms
Ran 1 command in Nms
error: failed to push some refs to '../r.git'
exit code 1
```

### 25. `rasp watch` checks what changed after every save. `--fix` and `--fmt` repair and format too.

Case `watch`

```text
# a.js
const a = 1;

$ git init -q
```

0.1.6:

```text
$ (rasp watch --fix --fmt > w.txt 2>&1 & p=$!; sleep 4; printf "debugger;\nconst b  = 1\n" > b.js; sleep 4; kill -INT $p; wait $p); cat w.txt; cat b.js
error: unexpected argument '--fmt' found
  tip: to pass '--fmt' as a value, use '-- --fmt'
Usage: rasp --fix <PATHS>...
For more information, try '--help'.
debugger;
const b  = 1
bash: line 1: kill: (11640) - No such process
exit code 0
```

train-67 (the same with wip-land-68):

```text
$ (rasp watch --fix --fmt > w.txt 2>&1 & p=$!; sleep 4; printf "debugger;\nconst b  = 1\n" > b.js; sleep 4; kill -INT $p; wait $p); cat w.txt; cat b.js
watching 1 file, Ctrl-C stops
✓ 0 remaining · checked 1 file in Nms
running the checks that need the whole project
w.txt holds what rasp watch prints, so it is not watched
left  a.js:1:7 warn Variable 'a' is declared but never used. Unused variables should start with a '_'.: Consider removing this declaration. oxlint/eslint/no-unused-vars
! 1 remaining (0 errors and 1 warning) · checked the whole project in Nms
new   b.js:1:1 warn debug leftover `debugger;` debug-leftovers
new   b.js:1:1 warn `debugger` statement is not allowed: Remove the debugger statement oxlint/eslint/no-debugger
new   b.js:2:7 warn Variable 'b' is declared but never used. Unused variables should start with a '_'.: Consider removing this declaration. oxlint/eslint/no-unused-vars
left  a.js:1:7 warn Variable 'a' is declared but never used. Unused variables should start with a '_'.: Consider removing this declaration. oxlint/eslint/no-unused-vars
! 3 new, 0 fixed, 4 remaining (0 errors and 4 warnings) · checked 1 file in Nms
debugger;
const b = 1;
exit code 0
```

### 26. `rasp lsp` is a language server with findings, formatting and fixes.

Case `lsp`

```text
# a.js
debugger;
```

0.1.6:

```text
$ python3 /srv/rn/client-lsp.py
initialize: no answer
exit code 0
```

train-67 (the same with wip-land-65, wip-land-63):

```text
$ python3 /srv/rn/client-lsp.py
initialize: ['codeActionProvider', 'documentFormattingProvider', 'documentRangeFormattingProvider', 'positionEncoding', 'textDocumentSync', 'workspace']
formatting: [{"range": {"start": {"line": 1, "character": 0}, "end": {"line": 2, "character": 0}}, "newText": "const a = 1;\n"}]
finding: debug leftover `debugger;`
exit code 0
```

### 27. rasp itself formats C, C++, Dart, Java, Kotlin, Protocol Buffers, Ruby, Rust, Swift and Terraform.

Case `fmt-builtin`

```text
# a.c
int main( void ){return 0;}

# a.cpp
int  main( ){return 0;}

# src/lib.rs
pub fn a( )->i32{1}

# and 12 more files

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
formatted a.go  +2 -1
formatted q.sql  +1 -1
failed A.java  google-java-format 2.0.0 could not be installed: google-java-format 2.0.0 is not installed and RASP_OFFLINE is set
failed a.c  clang-format 23.1.8 could not be installed: clang-format 23.1.8 is not installed and RASP_OFFLINE is set
failed a.cpp  clang-format 23.1.8 could not be installed: clang-format 23.1.8 is not installed and RASP_OFFLINE is set
failed a.php  mago 1.66.3 could not be installed: mago 1.66.3 is not installed and RASP_OFFLINE is set
failed a.proto  buf 1.76.0 could not be installed: buf 1.76.0 is not installed and RASP_OFFLINE is set
failed a.sh  shfmt 3.15.0 could not be installed: shfmt 3.15.0 is not installed and RASP_OFFLINE is set
failed a.tf  terraform 1.17.3 could not be installed: terraform 1.17.3 is not installed and RASP_OFFLINE is set
✗ formatted 2 files, 7 files could not be formatted because buf, clang-format, google-java-format, mago, shfmt and terraform could not be installed
Scanned 10 files in Nms
exit code 2
```

wip-land-63:

```text
$ rasp fmt
formatted A.java  +5 -1
formatted a.c  +1 -1
formatted a.cpp  +1 -1
formatted a.dart  +3 -1
formatted a.go  +2 -1
formatted a.kt  +1 -1
formatted a.php  +2 -1
formatted a.proto  +4 -1
formatted a.rb  +1 -1
formatted a.swift  +1 -1
formatted a.tf  +1 -1
formatted q.sql  +1 -1
formatted src/lib.rs  +3 -1
failed a.sh  shfmt 3.15.0 could not be installed: shfmt 3.15.0 is not installed and RASP_OFFLINE is set; to do without it, set `off = ["shfmt"]` under [fmt]
✗ formatted 13 files, 1 file could not be formatted because shfmt could not be installed
Scanned 15 files in Nms
exit code 2
```

Case `fmt-A.java`

```text
# A.java
class A{int a( ){return 1;}}

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt A.java
failed A.java  google-java-format 2.0.0 could not be installed: google-java-format 2.0.0 is not installed and RASP_OFFLINE is set
✗ formatted 0 files, 1 file could not be formatted because google-java-format could not be installed
Scanned 1 file in Nms
exit code 2

$ cat A.java
class A{int a( ){return 1;}}
exit code 0
```

wip-land-63:

```text
$ rasp fmt A.java
formatted A.java  +5 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat A.java
class A {
  int a() {
    return 1;
  }
}
exit code 0
```

Case `fmt-a.kt`

```text
# a.kt
fun a( )=1

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt a.kt
exit code 0

$ cat a.kt
fun a( )=1
exit code 0
```

wip-land-63:

```text
$ rasp fmt a.kt
formatted a.kt  +1 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat a.kt
fun a() = 1
exit code 0
```

The variable `RASP_OFFLINE` forbids downloads here, and no toolchain is on the PATH.

### 28. rasp lints Java, Kotlin, Protocol Buffers, Ruby, Swift and Terraform without a download. GitHub workflows and Dockerfiles need only ShellCheck, for the shell code in them.

Case `lint-A.java`

```text
# A.java
class A {
  int a() { return 1; }
}

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 0 files in Nms
warning: Java is not installed, so Java files were not linted; install a JDK or set JAVA_HOME or RASP_JAVA
exit code 0
```

wip-land-63:

```text
$ rasp lint
A.java
       1:1  warn   Add a package declaration  checkstyle/PackageDeclaration
         │  class A {
         │  ^
       2:7  warn   Write a method name in lowerCamelCase: `a`  checkstyle/GoogleMethodName
         │  int a() { return 1; }
         │      ^
      2:11  warn   Break the line after `{`  checkstyle/LeftCurlyEol
         │  int a() { return 1; }
... 6 more lines
exit code 0
```

Case `lint-a.kt`

```text
# a.kt
fun a( )=1

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 0 files in Nms
warning: Java is not installed, so Kotlin files were not linted; install a JDK or set JAVA_HOME or RASP_JAVA
exit code 0
```

wip-land-63:

```text
$ rasp lint
a.kt
       1:1  error  File name 'a.kt' should conform PascalCase (cannot be auto-corrected)  ktlint/standard/filename
         │  fun a( )=1
         │  ^
       1:7  error  No whitespace expected in empty parameter list (can be auto-corrected)  ktlint/standard/function-signature
         │  fun a( )=1
         │        ^
       1:7  error  Unexpected whitespace (can be auto-corrected)  ktlint/standard/parameter-list-spacing
         │  fun a( )=1
... 15 more lines
exit code 1
```

Case `lint-a.proto`

```text
# x/a.proto
syntax = "proto3";
package x;
message a { string B = 1; }

# buf.yaml
version: v2

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✗ incomplete: buf could not be installed
Checked 1 file in Nms
rasp: buf 1.76.0 could not be installed: buf 1.76.0 is not installed and RASP_OFFLINE is set
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
x/a.proto
       2:1  error  Package name "x" should be suffixed with a correctly formed version, such as "x.v1".  buf/PACKAGE_VERSION_SUFFIX
         │  package x;
         │  ^^^^^^^^^^
       3:9  error  Message name "a" should be PascalCase, such as "A".  buf/MESSAGE_PASCAL_CASE
         │  message a { string B = 1; }
         │          ^
      3:20  error  Field name "B" should be lower_snake_case, such as "b".  buf/FIELD_LOWER_SNAKE_CASE
         │  message a { string B = 1; }
... 3 more lines
exit code 1
```

Case `lint-a.rb`

```text
# a.rb
def a
  x = 1
end

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✓ no problems
Checked 0 files in Nms
warning: RuboCop is not installed, so Ruby files were not linted; run `gem install rubocop`
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
a.rb
       1:1  warn   Missing frozen string literal comment.  rubocop/Style/FrozenStringLiteralComment
         │  def a
         │  ^
       2:3  error  Useless assignment to variable - `x`.  rubocop/Lint/UselessAssignment
         │  x = 1
         │  ^
✗ 1 error and 1 warning in 1 file
Checked 1 file in Nms
exit code 1
```

Case `lint-a.swift`

```text
# a.swift
let a = b as! Int

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✗ incomplete: swiftlint could not be installed
Checked 1 file in Nms
rasp: swiftlint 0.65.1 could not be installed: swiftlint 0.65.1 is not installed and RASP_OFFLINE is set
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
a.swift
       1:5  error  Variable name 'a' should be between 3 and 40 characters long  swiftlint/identifier_name
         │  let a = b as! Int
         │      ^
      1:11  error  Force casts should be avoided  swiftlint/force_cast
         │  let a = b as! Int
         │            ^
✗ 2 errors and 0 warnings in 1 file
Checked 1 file in Nms
exit code 1
```

Case `lint-a.tf`

```text
# a.tf
variable "a" {
}

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✗ incomplete: tflint could not be installed
Checked 1 file in Nms
rasp: tflint 0.66.0 could not be installed: tflint 0.66.0 is not installed and RASP_OFFLINE is set
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
a.tf
       1:1  warn   set `required_version` in the `terraform` block  tflint/terraform_required_version
         │  variable "a" {
         │  ^
       1:1  warn   the variable `a` has no type  tflint/terraform_typed_variables
         │  variable "a" {
         │  ^^^^^^^^^^^^
       1:1  warn   the variable `a` is never used  tflint/terraform_unused_declarations
         │  variable "a" {
... 3 more lines
exit code 0
```

Case `lint-a.yml`

```text
# .github/workflows/a.yml
on: push
jobs:
  a:
    runs-on: ubuntu-next
    steps:
      - uses: actions/checkout@v5

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✗ incomplete: shellcheck could not be installed
Checked 1 file in Nms
rasp: shellcheck 0.12.0 could not be installed: shellcheck 0.12.0 is not installed and RASP_OFFLINE is set
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
.github/workflows/a.yml
      4:14  error  label "ubuntu-next" is unknown. available labels are "windows-latest", "windows-latest-8-cores", "windows-2025", "windows-2025-vs2026", "windows-2022", "windows-11-arm", "ubuntu-slim", "ubuntu-latest",
         │  runs-on: ubuntu-next
         │           ^^^^^^^^^^
✗ 1 error and 0 warnings in 1 file
Checked 1 file in Nms
exit code 1
```

Case `wf-run`

```text
# .github/workflows/a.yml
on: push
jobs:
  a:
    runs-on: ubuntu-next
    steps:
      - run: echo $x

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✗ incomplete: shellcheck could not be installed
Checked 1 file in Nms
rasp: shellcheck 0.12.0 could not be installed: shellcheck 0.12.0 is not installed and RASP_OFFLINE is set
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
.github/workflows/a.yml
      4:14  error  label "ubuntu-next" is unknown. available labels are "windows-latest", "windows-latest-8-cores", "windows-2025", "windows-2025-vs2026", "windows-2022", "windows-11-arm", "ubuntu-slim", "ubuntu-latest",
         │  runs-on: ubuntu-next
         │           ^^^^^^^^^^
✗ 1 error and 0 warnings in 1 file
✗ incomplete: shellcheck could not be installed
Skipped 1 file: 1 not linted without shellcheck
Checked 0 files in Nms
rasp: shellcheck could not check the scripts in .github/workflows/a.yml: shellcheck 0.12.0 could not be installed: shellcheck 0.12.0 is not installed and RASP_OFFLINE is set; to do without it, turn it off with `"actionli
exit code 2
```

Case `lint-Dockerfile`

```text
# Dockerfile
FROM debian
RUN cd /tmp

environment: RASP_OFFLINE=1

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp lint
✗ incomplete: hadolint could not be installed
Checked 1 file in Nms
rasp: hadolint 2.16.1 could not be installed: hadolint 2.16.1 is not installed and RASP_OFFLINE is set
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp lint
Dockerfile
       1:1  error  the base image has no tag  hadolint/DL3006
         │  FROM debian
         │  ^
       2:1  error  change the folder with WORKDIR instead of cd  hadolint/DL3003
         │  RUN cd /tmp
         │  ^
✗ 2 errors and 0 warnings in 1 file
✗ incomplete: shellcheck could not be installed
Skipped 1 file: 1 not linted without shellcheck
Checked 0 files in Nms
rasp: shellcheck could not check the scripts in Dockerfile: shellcheck 0.12.0 could not be installed: shellcheck 0.12.0 is not installed and RASP_OFFLINE is set; to do without it, turn it off with `hadolint = "off"` unde
exit code 2
```

### 29. rasp picks the SQL dialect that can read the file and says which one it took. `dialect` under `[sql]` sets it.

Case `sql-dialect`

```text
# q.sql
SELECT a::int,
  b->>'x' FROM t WHERE c ILIKE '%a' ;

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
✓ formatted 0 files
Scanned 1 file in Nms
exit code 0

$ cat q.sql
SELECT a::int,
  b->>'x' FROM t WHERE c ILIKE '%a' ;
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
formatted q.sql  +5 -2
✓ formatted 1 file
Scanned 1 file in Nms
note: no SQL dialect is set and ansi cannot read every file, so rasp chose postgres for 1 file (their syntax); to set one, write `dialect` under [sql] in rasp.toml
exit code 0

$ cat q.sql
SELECT
    a::int,
    b ->> 'x'
FROM t
WHERE c ILIKE '%a';
exit code 0
```

Case `sql-set`

```text
# rasp.toml
[sql]
dialect = "postgres"

# q.sql
SELECT a::int FROM t

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
rasp: invalid config PROJECT/rasp.toml: unknown field `sql`, expected one of `$schema`, `root`, `preset`, `files`, `rules`, `overrides`, `custom`, `agents`, `fmt`, `loc`, `lint`, `hooks`, `tasks`, `pipelines`, `env`, `sc
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
✓ formatted 0 files
Scanned 2 files in Nms
exit code 0
```

### 30. With `--strict`, `check`, `lint`, `fmt` and `spell` end with 2 when a file that belongs to the run was not checked.

Case `strict-each`

```text
# a.js
b'const a = 1;\x00\n'
```

0.1.6:

```text
$ rasp check --strict
error: unexpected argument '--strict' found
  tip: to pass '--strict' as a value, use '-- --strict'
Usage: rasp check [OPTIONS] [PATHS]...
For more information, try '--help'.
exit code 2

$ rasp fmt --strict
error: unexpected argument '--strict' found
  tip: to pass '--strict' as a value, use '-- --strict'
Usage: rasp fmt [OPTIONS] [FILES]...
For more information, try '--help'.
exit code 2

$ rasp spell --strict
error: unexpected argument '--strict' found
  tip: to pass '--strict' as a value, use '-- --strict'
Usage: rasp spell [OPTIONS] [PATHS]...
For more information, try '--help'.
exit code 2
```

train-67:

```text
$ rasp check --strict
⊘ no file was checked
Skipped 1 file: 1 contains a NUL byte
Checked 0 files in Nms
rasp: strict mode: 1 file was not checked: 1 contains a NUL byte
  a.js: contains a NUL byte
exit code 2

$ rasp fmt --strict
⊘ formatted 0 files, 1 file skipped
Scanned 0 files in Nms
warning: a.js contains a NUL byte, so it was left unformatted
rasp: strict mode: 1 file was not checked: 1 contains a NUL byte
  a.js: contains a NUL byte
exit code 2

$ rasp spell --strict
⊘ no file was checked
Skipped 1 file: 1 contains a NUL byte
Checked 0 files in Nms
rasp: strict mode: 1 file was not checked: 1 contains a NUL byte
  a.js: contains a NUL byte
exit code 2
```

Case `strict-lint`

```text
# a.py
b'x = 1\x00\n'

# b.md
b'# a\x00\n'

# c.sql
b'SELECT 1;\x00\n'
```

0.1.6:

```text
$ rasp lint
a.py
       1:6  error  Got unexpected token \x00  ruff/invalid-syntax
       1:7  error  Expected a statement  ruff/invalid-syntax
c.sql
      1:10  error  Expected single whitespace between ";" and "\0".  sqruff/LT01
         │  SELECT 1;\x00
         │           ^
      1:10  error  Unable to lex characters: '\x00'  sqruff/LXR
         │  SELECT 1;\x00
         │           ^
✗ 4 errors and 0 warnings in 2 files
Linted 3 files in Nms
exit code 1

$ rasp lint --strict
error: unexpected argument '--strict' found
  tip: a similar argument exists: '--statistics'
Usage: rasp lint [OPTIONS] [FILES]...
For more information, try '--help'.
exit code 2
```

train-67:

```text
$ rasp lint
a.py
       1:6  error  Got unexpected token \x00  ruff/invalid-syntax
       1:7  error  Expected a statement  ruff/invalid-syntax
✗ 2 errors and 0 warnings in 1 file
Skipped 2 files: 2 not UTF-8 text
Linted 1 file in Nms
exit code 1

$ rasp lint --strict
a.py
       1:6  error  Got unexpected token \x00  ruff/invalid-syntax
       1:7  error  Expected a statement  ruff/invalid-syntax
✗ 2 errors and 0 warnings in 1 file
Skipped 2 files: 2 not UTF-8 text
Linted 1 file in Nms
rasp: strict mode: 2 files were not checked: 2 not UTF-8 text
  b.md: not UTF-8 text
  c.sql: not UTF-8 text
exit code 2
```

### 31. rasp keeps the last answer of `rasp check` in memory for a large project. `rasp daemon stop` ends the process, and `RASP_NO_DAEMON=1` starts none.

Case `no-daemon`

```text
$ for i in $(seq 0 239); do mkdir -p src/m$i; for j in $(seq 0 99); do echo "export const a = $j;" > src/m$i/a$j.js; done; done; git init -q; git add .; git commit -qm a
```

0.1.6:

```text
$ rasp check | tail -1; sleep 2; rasp check | tail -1; rasp daemon status
Checked 24,000 files in Nms
Checked 24,000 files in Nms
rasp: no such path daemon: No such file or directory (os error 2)
exit code 2

$ rasp daemon stop; RASP_NO_DAEMON=1 rasp check | tail -1; sleep 1; rasp daemon status
Checked 24,000 files in Nms
rasp: no such path daemon: No such file or directory (os error 2)
rasp: no such path daemon: No such file or directory (os error 2)
exit code 2
```

train-67:

```text
$ rasp check | tail -1; sleep 2; rasp check | tail -1; rasp daemon status
Checked 24,000 files in Nms
Checked 24,000 files in Nms
running for PROJECT, pid 29635
24,000 files watched, 1 answer kept, 1 served from memory, 0 run in full
Asked the daemon in Nms
exit code 0

$ rasp daemon stop; RASP_NO_DAEMON=1 rasp check | tail -1; sleep 1; rasp daemon status
stopped the daemon of this project
Asked the daemon in Nms
Checked 24,000 files in Nms
not running
Asked the daemon in Nms
exit code 1
```

### 32. `rasp audit web --fix` repairs pages in their source.

Case `audit-fix`

```text
# dist/index.html
<!doctype html><html><head><title>A page</title></head><body><img src="a.png"></body></html>

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp audit web dist --static-only --fix
error: unexpected argument '--fix' found
  tip: to pass '--fix' as a value, use '-- --fix'
Usage: rasp audit web --static-only <TARGETS>...
For more information, try '--help'.
exit code 2

$ cat dist/index.html
<!doctype html><html><head><title>A page</title></head><body><img src="a.png"></body></html>
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp audit web dist --static-only --fix
dist/index.html:1 error html-lang <html> has no lang attribute; add one like lang="en"
dist/index.html:1 error image-alt <img src="a.png"> has no alt attribute
dist/index.html:1 error meta-viewport no <meta name="viewport">; mobile browsers will render the desktop layout
dist/index.html:1 warn  image-dimensions <img src="a.png"> is missing width or height
left   charset the audited folder is not in git and rasp found no source for it, on /
left   html-lang nothing in the project says which language the page is in, on /
left   image-alt nothing on the page says what the image shows, on /
left   image-dimensions its image file is not in the folder, on /
left   meta-description the audited folder is not in git and rasp found no source for it, on /
... 4 more lines
exit code 1

$ cat dist/index.html
<!doctype html><html><head><title>A page</title></head><body><img src="a.png"></body></html>
exit code 0
```

### 33. `rasp schema validate --staged` checks what you are about to commit.

Case `schema-staged`

```text
# a.json
{"$schema":"./s.json","a":1}

# s.json
{"type":"object","properties":{"a":{"type":"string"}}}

$ git init -q; git add .

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp schema validate --staged
error: unexpected argument '--staged' found
  tip: to pass '--staged' as a value, use '-- --staged'
Usage: rasp schema validate [OPTIONS] [PATHS]...
For more information, try '--help'.
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp schema validate --staged
a.json
       1:1  error  /a: *** is not of type "string" (./s.json)  schema
✗ 1 error and 0 warnings in 1 file
Checked 1 file in Nms
exit code 1
```

### 34. `off` under `[fmt]` turns a formatter off.

Case `fmt-off`

```text
# rasp.toml
[fmt]
off = ["prettier"]

# a.sh
if true ; then
echo 1
fi

environment: RASP_OFFLINE=1
```

0.1.6:

```text
$ printf "[fmt]\noff = [\"shfmt\"]\n" > rasp.toml; rasp fmt --check
rasp: invalid config PROJECT/rasp.toml: unknown field `off` in [fmt]
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ printf "[fmt]\noff = [\"shfmt\"]\n" > rasp.toml; rasp fmt --check
⊘ 0 files need formatting, 1 file skipped
Scanned 1 file in Nms
exit code 0
```

### 35. `rasp licenses` prints the licences of everything inside rasp.

Case `licenses`

0.1.6:

```text
$ rasp licenses | grep -c .
0
rasp: no such path licenses: No such file or directory (os error 2)
exit code 1

$ rasp licenses | grep -E "^(clap|serde|oxc_parser|ruff_python_formatter) " | head -5
rasp: no such path licenses: No such file or directory (os error 2)
exit code 0

$ rasp licenses | sed -n "/clap/,+3p" | head -5
rasp: no such path licenses: No such file or directory (os error 2)
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68):

```text
$ rasp licenses | grep -c .
9615
exit code 0

$ rasp licenses | grep -E "^(clap|serde|oxc_parser|ruff_python_formatter) " | head -5
serde (https://github.com/serde-rs/serde)
clap (https://github.com/clap-rs/clap)
ruff_python_formatter (https://github.com/astral-sh/ruff)
oxc_parser (https://github.com/oxc-project/oxc)
exit code 0

$ rasp licenses | sed -n "/clap/,+3p" | head -5
clap (https://github.com/clap-rs/clap)
clap-cargo (https://github.com/crate-ci/clap-cargo)
clap-verbosity-flag (https://github.com/clap-rs/clap-verbosity-flag)
clap_builder (https://github.com/clap-rs/clap)
clap_complete (https://github.com/clap-rs/clap)
exit code 0
```

## Faster

### 36. The table of the notes, and: `rasp check`, `spell`, `deadcode` and `loc` take about as long as before.

Both versions were built with the same settings (release, without link time optimization), because the program of the release is built in another way than a local build. `v016` is that build of 0.1.6. The versions took turns, after two runs of each to fill what is kept between runs. `RASP_NO_CACHE=1` was set for Kotlin, Java and shell, with 200 generated files each. `check`, `spell`, `deadcode site` and `loc` ran on the source of rasp 0.1.6. A line shows the middle, and the fastest and slowest run in brackets. Java 21, ktlint, google-java-format, Checkstyle, PMD, ShellCheck and shfmt were there where 0.1.6 needs them.

```text
$ N=9 python3 perf.py v016,train-67,wip-land-63      (java-fmt)
java-fmt   v016: 809 ms (790-828) exit 0; train-67: 493 ms (462-517) exit 0; wip-land-63: 30 ms (26-35) exit 0

$ N=3 python3 perf.py v016,wip-land-63 kt-fmt,java-lint,kt-lint
kt-fmt     v016: 4692 ms (4434-4827) exit 0; wip-land-63: 48 ms (45-56) exit 0
java-lint  v016: 2544 ms (2390-2671) exit 0; wip-land-63: 86 ms (85-91) exit 0
kt-lint    v016: 4448 ms (4281-4728) exit 0; wip-land-63: 40 ms (36-44) exit 0

$ N=7 python3 perf.py v016,train-67,wip-land-68 sh-lint,sh-fmt,deadcode-repo,loc-repo
sh-lint    v016: 4343 ms (3921-4554) exit 0; train-67: 1386 ms (1314-1508) exit 0; wip-land-68: 1430 ms (1274-1503) exit 0
sh-fmt     v016: 160 ms (154-169) exit 0; train-67: 42 ms (39-51) exit 0; wip-land-68: 40 ms (37-44) exit 0
deadcode   v016: 39 ms (37-42) exit 1; train-67: 40 ms (36-44) exit 1; wip-land-68: 40 ms (38-44) exit 1
loc        v016: 124 ms (116-127) exit 0; train-67: 118 ms (114-132) exit 0; wip-land-68: 118 ms (110-125) exit 0

$ N=9 python3 perf.py v016,train-67,wip-land-63 check-repo,check-nocache,spell-repo
check           v016: 16 ms (15-17) exit 0; train-67: 17 ms (16-18) exit 0; wip-land-63: 15 ms (14-16) exit 0
check, no cache v016: 25 ms (24-27) exit 0; train-67: 24 ms (22-26) exit 0; wip-land-63: 22 ms (21-25) exit 0
spell           v016: 43 ms (39-52) exit 0; train-67: 44 ms (39-55) exit 0; wip-land-63: 43 ms (38-46) exit 0
```

## Faults that are gone

### 37. `rasp fmt` and `check --fix` followed a link out of the project and changed the file there.

Case `link-out`

```text
# p/x


$ mkdir -p ../out; printf "const a  = 1\n" > ../out/a.js; ln -s ../out/a.js b.js; git init -q

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt b.js
formatted /tmp/c8u7la33t/out/a.js  +1 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat ../out/a.js
const a = 1;
exit code 0
```

train-67:

```text
$ rasp fmt b.js
failed /tmp/c41_rwkk2/out/a.js  the link PROJECT/b.js leads out of the project to /tmp/c41_rwkk2/out/a.js, where rasp changes nothing; to change it, run rasp in that folder
✗ formatted 0 files, 1 file could not be formatted
Scanned 1 file in Nms
exit code 2

$ cat ../out/a.js
const a  = 1
exit code 0
```

Case `lint-link`

```text
# x.txt


$ mkdir ../out; printf "export {};  \n" > ../out/a.js; ln -s ../out/a.js b.js; git init -q
```

0.1.6:

```text
$ rasp check --fix b.js
✓ fixed 1 problem in 1 file
✓ no problems
Checked 1 file in Nms
exit code 0

$ cat -A ../out/a.js
export {};$
exit code 0
```

train-67:

```text
$ rasp check --fix b.js
/tmp/cd717mpn4/out/a.js
      1:11  warn   trailing whitespace (fixable)  trailing-whitespace
         │  export {};
         │            ^^
! 0 errors and 1 warning in 1 file · 1 fixable with --fix
✗ incomplete: check could not save every fix
Checked 1 file in Nms
rasp: cannot write /tmp/cd717mpn4/out/a.js: the link PROJECT/b.js leads out of the project to /tmp/cd717mpn4/out/a.js, where rasp changes nothing; to change it, run rasp in that folder
exit code 2

$ cat -A ../out/a.js
export {};  $
exit code 0
```

### 38. `rasp check --changed` ran a program that the `.git/config` of a project names as `core.fsmonitor`.

Case `fsmonitor`

```text
# a.js
const a = 1;

$ git init -q; git add .; git commit -qm a; printf "#!/bin/sh\ntouch \"$PWD/ran\"\n" > /tmp/fsm.$$; cp /tmp/fsm.$$ .git/fsm; chmod +x .git/fsm; git config core.fsmonitor "$PWD/.git/fsm"; echo "const b = 1;" >> a.js

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check --changed
✓ no problems
Checked 2 files in Nms
exit code 0

$ ls
a.js
ran
exit code 0
```

train-67:

```text
$ rasp check --changed
✓ no problems
Checked 1 file in Nms
exit code 0

$ ls
a.js
exit code 0
```

### 39. `rasp check --fix` removed blanks at the end of a line inside a string, a YAML block or a here-document.

Case `string-blanks`

```text
# a.py
text = """a  
b"""
x = 1
```

0.1.6:

```text
$ rasp check --fix
✓ fixed 2 problems in 1 file
✓ no problems
Checked 1 file in Nms
exit code 0

$ cat -A a.py
text = """a$
b"""$
x = 1$
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check --fix
a.py
      1:12  warn   trailing whitespace (not fixed: part of a value)  trailing-whitespace
         │  text = """a
         │             ^^
✓ fixed 1 problem in 1 file
! 0 errors and 1 warning in 1 file
Checked 1 file in Nms
exit code 0

$ cat -A a.py
text = """a  $
b"""$
x = 1$
exit code 0
```

Case `csv`

```text
# a.yaml
a: |
  b  
  c

# a.sh
cat <<EOF
a  
EOF

# a.js
const a = `b  
c`;
```

0.1.6:

```text
$ rasp check --fix > /dev/null; cat -A a.yaml a.sh a.js
a: |$
  b$
  c$
cat <<EOF$
a$
EOF$
const a = `b$
c`;$
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp check --fix > /dev/null; cat -A a.yaml a.sh a.js
a: |$
  b  $
  c$
cat <<EOF$
a  $
EOF$
const a = `b  $
c`;$
exit code 0
```

### 40. `rasp fmt` could write Python that no longer parses.

Case `py-broken`

```text
# a.py
do_a() if (  # why
    cond
) else do_b()
```

0.1.6:

```text
$ rasp fmt
1 file reformatted
exit code 0

$ cat a.py
do_a() # why
if (cond) else do_b()
exit code 0

$ python3 -c "import ast; ast.parse(open('a.py').read())" 2>&1 | tail -1
SyntaxError: invalid syntax
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
error: Failed to parse a.py:1:1: The formatted text would not parse, so the source stays as written: Expected `:`, found `else`
exit code 2

$ cat a.py
do_a() if (  # why
    cond
) else do_b()
exit code 0

$ python3 -c "import ast; ast.parse(open('a.py').read())" 2>&1 | tail -1
exit code 0
```

### 41. `rasp fmt` changed what a PHP or Perl file does: the constant `SELF` became `self`, and Perl named `.sh` lost its semicolons.

Case `php-self`

```text
# a.php
<?php
define('SELF', 'x');
echo SELF;
```

0.1.6:

```text
$ rasp fmt
formatted a.php  +2 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat a.php
<?php
define('SELF', 'x');
echo self;
exit code 0
```

wip-land-68:

```text
$ rasp fmt
formatted a.php  +1 -0
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat a.php
<?php
define('SELF', 'x');
echo SELF;
exit code 0
```

Case `perl-sh`

```text
# a.sh
#!/usr/bin/perl
my $x = 1;
print $x;
```

0.1.6:

```text
$ rasp fmt a.sh
formatted a.sh  +2 -2
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat a.sh
#!/usr/bin/perl
my $x = 1
print $x
exit code 0
```

wip-land-68:

```text
$ rasp fmt a.sh
⊘ formatted 0 files, 1 file skipped
Scanned 0 files in Nms
warning: a.sh is not a shell script, because its first line runs another program, so it was left unformatted
exit code 0

$ cat a.sh
#!/usr/bin/perl
my $x = 1;
print $x;
exit code 0
```

### 42. `rasp lint --fix` changed what a script does: an `if` in PHP lost its body and took the next line, and a here-document between backticks was rewritten so that ShellCheck could not read it.

Case `php-body`

```text
# a.php
<?php
if ($x) $a = $a;
echo 'always';
```

0.1.6:

```text
$ rasp lint --fix
a.php
       1:1  error  Missing `declare(strict_types=1);` statement at the beginning of the file.  mago/strict-types
         │  <?php
         │  ^^^^^
       3:1  warn   `if` statement should use a block body.  mago/block-statement
         │  echo 'always';
         │  ^^^^^^^^^^^^^^
✗ 1 error and 1 warning in 1 file
Checked 1 file in Nms
exit code 1

$ cat a.php
<?php
if ($x)
echo 'always';
exit code 0
```

wip-land-68:

```text
$ rasp lint --fix
a.php
       1:1  error  Missing `declare(strict_types=1);` statement at the beginning of the file.  mago/strict-types
         │  <?php
         │  ^^^^^
       2:9  warn   `if` statement should use a block body.  mago/block-statement
         │  if ($x) $a = $a;
         │          ^^^^^^^^
       2:9  error  Self-assignment has no effect.  mago/no-self-assignment
         │  if ($x) $a = $a;
... 3 more lines
exit code 1

$ cat a.php
<?php
if ($x) $a = $a;
echo 'always';
exit code 0
```

Case `heredoc`

```text
# a.sh
#!/bin/sh
x=`cat <<EOF
hi
EOF`
echo "$x"
```

0.1.6:

```text
$ rasp lint --fix a.sh
a.sh
       2:5  warn   The mentioned syntax error was in this simple command.  shellcheck/SC1009
         │  x=$(cat <<EOF
         │      ^
       2:9  error  Couldn't parse this here document. Fix to allow more checks.  shellcheck/SC1073
         │  x=$(cat <<EOF
         │          ^
       4:4  error  Add a linefeed between end token and terminating ')'.  shellcheck/SC1119
         │  EOF)
... 5 more lines
exit code 1

$ cat a.sh
#!/bin/sh
x=$(cat <<EOF
hi
EOF)
echo "$x"
exit code 0
```

wip-land-68:

```text
$ rasp lint --fix a.sh
a.sh
       2:3  warn   Use $(...) notation instead of legacy backticks `...`.  shellcheck/SC2006
         │  x=`cat <<EOF
         │    ^
! 0 errors and 1 warning in 1 file
Checked 1 file in Nms
exit code 0

$ cat a.sh
#!/bin/sh
x=`cat <<EOF
hi
EOF`
echo "$x"
exit code 0
```

### 43. Data between Liquid tags lost its indentation, the body of a MkDocs tab in a list left its tab, and an attribute line moved into the list above it.

Case `md-liquid`

```text
# a.md
# T

{% configuration %}
name:
  description: The name.
  type: string
{% endconfiguration %}

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
formatted a.md  +2 -2
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat a.md
# T
{% configuration %}
name:
description: The name.
type: string
{% endconfiguration %}
exit code 0
```

wip-land-68:

```text
$ rasp fmt
✓ formatted 0 files
Scanned 1 file in Nms
exit code 0

$ cat a.md
# T
{% configuration %}
name:
  description: The name.
  type: string
{% endconfiguration %}
exit code 0
```

Case `md-tab`

```text
# mkdocs.yml
site_name: a

# docs/a.md
-   item

    === "Tab"

        body

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
formatted docs/a.md  +2 -2
✓ formatted 1 file
Scanned 2 files in Nms
exit code 0

$ cat docs/a.md
- item
    === "Tab"
      body
exit code 0
```

wip-land-68:

```text
$ rasp fmt
formatted docs/a.md  +1 -1
✓ formatted 1 file
Scanned 2 files in Nms
exit code 0

$ cat docs/a.md
- item
    === "Tab"
        body
exit code 0
```

Case `md-attr`

```text
# a.md
- one
- two
{.wide}

text

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp fmt
formatted a.md  +1 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ cat a.md
- one
- two
  {.wide}
text
exit code 0
```

wip-land-68:

```text
$ rasp fmt
✓ formatted 0 files
Scanned 1 file in Nms
exit code 0

$ cat a.md
- one
- two
{.wide}
text
exit code 0
```

### 44. `rasp deadcode --fix` removed the export of a name that is used, and `-W` removed files of other packages.

Case `dc-export`

```text
# package.json
{"name":"a","private":true,"main":"i.js"}

# i.js
import { a } from "./b.js";
console.log(a);

# b.js
export const a = 1, b = 2;

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp deadcode --fix
Unused exports (1)
b  b.js:1:21
rasp deadcode: removed 1 exports, 0 dependencies and 0 files
exit code 0

$ cat b.js
const a = 1, b = 2;
exit code 0
```

wip-land-68:

```text
$ rasp deadcode --fix
Unused exports (1)
b  b.js:1:21
rasp deadcode: removed 0 exports, 0 dependencies and 0 files
exit code 0

$ cat b.js
export const a = 1, b = 2;
exit code 0
```

Case `dc-workspace`

```text
# package.json
{"name":"r","private":true,"workspaces":["p/*"]}

# p/a/package.json
{"name":"a","main":"i.js"}

# p/a/i.js
export {};

# and 4 more files

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp deadcode -W a --fix --allow-remove-files
Unused files (1)
p/a/x.js
rasp deadcode: removed 0 exports, 0 dependencies and 2 files
exit code 0

$ ls p/a p/b
p/a:
i.js
package.json
p/b:
i.js
package.json
exit code 0
```

train-67:

```text
$ rasp deadcode -W a --fix --allow-remove-files
Unused files (1)
p/a/x.js
rasp deadcode: removed 0 exports, 0 dependencies and 1 files
exit code 0

$ ls p/a p/b
p/a:
i.js
package.json
p/b:
i.js
package.json
x.js
exit code 0
```

### 45. A cached task whose `inputs` name a folder did not run again when a file in it changed.

Case `cache-dir-input`

```text
# rasp.toml
[tasks.t]
run = "cat src/a.txt"
inputs = ["src/"]

# src/a.txt
one

$ git init -q

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp run t
rasp run t task: 1 task, up to 4 at once
✓ t Nms
  one
✓ task t: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0

$ echo two > src/a.txt; rasp run t
rasp run t task: 1 task, up to 4 at once
✓ t cached
  one
✓ task t: 1 passed (1 cached), 0 failed, 0 skipped in Nms
exit code 0
```

train-67:

```text
$ rasp run t
rasp run t task: 1 task, up to 4 at once
✓ t Nms
  one
✓ task t: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0

$ echo two > src/a.txt; rasp run t
rasp run t task: 1 task, up to 4 at once
✓ t Nms
  two
✓ task t: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0
```

Case `task-env`

```text
# rasp.toml
[tasks.t]
run = "true"
cache = true
inputs = ["../o/*"]

$ mkdir ../o; echo 1 > ../o/a; git init -q
```

0.1.6:

```text
$ rasp run t; echo 2 > ../o/a; rasp run t
rasp run t task: 1 task, up to 4 at once
✓ t Nms
✓ task t: 1 passed (0 cached), 0 failed, 0 skipped in Nms
rasp run t task: 1 task, up to 4 at once
✓ t cached
✓ task t: 1 passed (1 cached), 0 failed, 0 skipped in Nms
exit code 0
```

train-67:

```text
$ rasp run t; echo 2 > ../o/a; rasp run t
rasp run t task: 1 task, up to 4 at once
✓ t Nms
✓ task t: 1 passed (0 cached), 0 failed, 0 skipped in Nms
rasp run t task: 1 task, up to 4 at once
✓ t Nms
✓ task t: 1 passed (0 cached), 0 failed, 0 skipped in Nms
exit code 0
```

### 46. One file with very deep nesting crashed `rasp lint`, and no file was checked.

Case `deep`

```text
# a.js
(((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((( ...

# b.js
debugger;
```

0.1.6:

```text
$ rasp lint > ../o 2>&1; echo "exit code of rasp: $?"; cut -c1-200 ../o
exit code of rasp: 134
thread '<unknown>' (25933) has overflowed its stack
fatal runtime error: stack overflow, aborting
bash: line 1: 25877 Aborted                 rasp lint > ../o 2>&1
exit code 0
```

train-67:

```text
$ rasp lint > ../o 2>&1; echo "exit code of rasp: $?"; cut -c1-200 ../o
exit code of rasp: 2
rasp: cannot check a.js: nested more than 20000 levels deep, too deep to lint
a.js
       1:1  error  Failed to open file PROJECT/a.js with error "nested more than 20000 levels deep, too deep to lint"  oxlint/oxlint
b.js
       1:1  warn   `debugger` statement is not allowed: Remove the debugger statement  oxlint/eslint/no-debugger
✗ 1 error and 1 warning in 2 files
✗ incomplete: lint could not read every file
Linted 1 file in Nms
exit code 0
```

### 47. `rasp fmt` wrote minified JavaScript out over hundreds of lines.

Case `minified`

```text
# app.js
function a(b){return b+1}function f0(a,b){var c=a+b;return c*0}function f1(a,b){var c=a+b;return c*1}function f2(a,b){var c=a+b;return c*2}function f3(a,b){var c=a+b;return c*3}function f4(a,b){var c= ...
```

0.1.6:

```text
$ rasp fmt
formatted app.js  +803 -1
✓ formatted 1 file
Scanned 1 file in Nms
exit code 0

$ wc -l app.js
803 app.js
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
⊘ formatted 0 files, 1 file skipped
Scanned 0 files in Nms
warning: app.js is a minified file, so it was left unformatted
exit code 0

$ wc -l app.js
1 app.js
exit code 0
```

### 48. `rasp-ignore custom/my_rule` silenced every rule on the line, and `rasp check --rule custom/my_rule` checked nothing.

Case `ignore-id`

```text
# rasp.toml
[[custom]]
id = "my_rule"
pattern = "foo"
message = "no foo"
files = ["*.js"]

[[custom]]
id = "other"
pattern = "bar"
message = "no bar"
files = ["*.js"]

# a.js
foo(bar); // rasp-ignore custom/my_rule

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check
✓ no problems
Checked 2 files in Nms
exit code 0
```

train-67 (the same with wip-land-68):

```text
$ rasp check
a.js
       1:5  error  no bar  custom/other
         │  foo(bar); // rasp-ignore custom/my_rule
         │      ^^^
✗ 1 error and 0 warnings in 1 file
Checked 2 files in Nms
exit code 1
```

Case `rule-custom`

```text
# rasp.toml
[[custom]]
id = "nofoo"
pattern = "foo"
message = "no foo"
files = ["*.js"]

# a.js
foo();

PATH holds git and the basic tools only
```

0.1.6:

```text
$ rasp check --rule custom/nofoo
✓ no problems
Checked 2 files in Nms
exit code 0
```

train-67 (the same with wip-land-68):

```text
$ rasp check --rule custom/nofoo
a.js
       1:1  error  no foo  custom/nofoo
         │  foo();
         │  ^^^
✗ 1 error and 0 warnings in 1 file
Checked 2 files in Nms
exit code 1
```

### 49. Files with more than one hard link could not be formatted.

Case `hardlink`

```text
# a.js
const a  = 1

$ ln a.js b.js
```

0.1.6:

```text
$ rasp fmt
failed a.js  it has more than one hard link, so it cannot be replaced in one step
failed b.js  it has more than one hard link, so it cannot be replaced in one step
✗ formatted 0 files, 2 files could not be formatted
Scanned 2 files in Nms
exit code 2

$ ls -i a.js b.js | while read i f; do echo $i; done | sort -u | wc -l
1
exit code 0

$ cat a.js b.js
const a  = 1
const a  = 1
exit code 0
```

train-67 (the same with wip-land-65, wip-land-68, wip-land-63):

```text
$ rasp fmt
formatted a.js  +1 -1
formatted b.js  +1 -1
✓ formatted 2 files
Scanned 2 files in Nms
exit code 0

$ ls -i a.js b.js | while read i f; do echo $i; done | sort -u | wc -l
1
exit code 0

$ cat a.js b.js
const a = 1;
const a = 1;
exit code 0
```

### 50. Git LFS pointers failed `rasp check --staged`.

Case `hook-lfs`

```text
# a.json
version https://git-lfs.github.com/spec/v1
oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393
size 12345

$ git init -q; git add .
```

0.1.6:

```text
$ rasp check --staged
a.json
       1:1  error  invalid JSON: expected value at line 1 column 1  json-syntax
         │  version https://git-lfs.github.com/spec/v1
         │  ^
✗ 1 error and 0 warnings in 1 file
Checked 1 file in Nms
exit code 1

$ rasp fmt --staged --check
failed a.json  Expected `,` or `)` but found `Identifier` at 1:9
✗ 0 files need formatting, 1 file could not be formatted
Scanned 1 file in Nms
exit code 2
```

train-67 (the same with wip-land-65, wip-land-68):

```text
$ rasp check --staged
⊘ no file was checked
Skipped 1 file: 1 Git LFS pointer
Checked 0 files in Nms
warning: skipped, because they are Git LFS pointers: a.json
exit code 0

$ rasp fmt --staged --check
⊘ 0 files need formatting, 1 file skipped
Scanned 0 files in Nms
warning: skipped, because they are Git LFS pointers: a.json
exit code 0
```

### 51. The installer replaced a working rasp with a download that does not run.

The script `site/public/install.sh` of each version ran with a stand-in for `curl` that hands out an archive whose `rasp` does not run. A working rasp was installed before. The last line is what `rasp --version` says afterwards.

0.1.6:

```text
Downloading rasp 0.1.6 for x86_64-unknown-linux-musl
rasp: installed HOME/.rasp/bin/rasp but it does not run
exit 1
/tmp/tmp.1bd2tE7lXP/.rasp/bin/rasp: line 1: not: command not found
```

wip-land-68:

```text
Downloading rasp 0.1.6 for x86_64-unknown-linux-musl
rasp: the downloaded rasp does not run in HOME/.rasp/bin, so nothing was installed
exit 1
rasp 0.1.6
```

## Links and commands

The site was built from three branches (`RASP_BIN=<build of the branch> npm run build` in `site/`). For each link of the notes the page and its heading were looked up in `dist`:

| Link                                            | train-67 | wip-land-68 | wip-land-63 |
| ----------------------------------------------- | -------- | ----------- | ----------- |
| `/docs/ci/#changes-after-016`                   | there    | there       | there       |
| `/docs/ci/#the-rasp-action`                     | there    | there       | there       |
| `/docs/commands/check/#strict-runs`             | there    | there       | there       |
| `/docs/commands/check/#what-a-fix-leaves-alone` | there    | there       | there       |
| `/docs/commands/daemon/`                        | there    | there       | there       |
| `/docs/commands/deadcode/`                      | there    | there       | there       |
| `/docs/commands/fmt/#changelog`                 | there    | there       | there       |
| `/docs/commands/lsp/`                           | there    | there       | there       |
| `/docs/commands/watch/`                         | there    | there       | there       |
| `/docs/configuration/#custom`                   | there    | there       | there       |
| `/docs/configuration/#fix`                      | there    | there       | there       |
| `/docs/configuration/#ruby`                     | there    | there       | there       |
| `/docs/languages/`                              | there    | there       | there       |
| `/docs/languages/#sql`                          | there    | there       | there       |
| `/docs/local-ci/`                               | there    | there       | there       |
| `/docs/pipelines/#caching`                      | there    | there       | there       |

The last link, `https://github.com/pulkitxm/rasp/compare/v0.1.6...v0.1.7`, works only when the tag v0.1.7 is there.

Every command and setting of the notes ran in a case above. The pages of the site that show them:

| Command or setting              | train-67                                | wip-land-68                             | wip-land-63                             |
| ------------------------------- | --------------------------------------- | --------------------------------------- | --------------------------------------- |
| `rasp ci import`                | 4 pages, such as /docs/local-ci/        | 4 pages, such as /docs/local-ci/        | 4 pages, such as /docs/local-ci/        |
| `rasp ci`                       | 257 pages, such as /docs/               | 257 pages, such as /docs/               | 257 pages, such as /docs/               |
| `rasp hooks install --local-ci` | 3 pages, such as /docs/local-ci/        | 3 pages, such as /docs/local-ci/        | 3 pages, such as /docs/local-ci/        |
| `rasp watch`                    | 257 pages, such as /docs/               | 257 pages, such as /docs/               | 257 pages, such as /docs/               |
| `rasp lsp`                      | 257 pages, such as /docs/               | 257 pages, such as /docs/               | 257 pages, such as /docs/               |
| `skip_plugins = true`           | 2 pages, such as /docs/languages/       | 2 pages, such as /docs/languages/       | 2 pages, such as /docs/languages/       |
| `RASP_NO_DAEMON`                | 1 pages, such as /docs/commands/daemon/ | 1 pages, such as /docs/commands/daemon/ | 1 pages, such as /docs/commands/daemon/ |
| `rasp licenses`                 | 257 pages, such as /docs/               | 257 pages, such as /docs/               | 257 pages, such as /docs/               |
| `rasp audit web --fix`          | 3 pages, such as /docs/audit/           | 3 pages, such as /docs/audit/           | 3 pages, such as /docs/audit/           |
| `schema validate .*--staged`    | 3 pages, such as /docs/schemas/         | 2 pages, such as /docs/schemas/         | 2 pages, such as /docs/schemas/         |
| `rasp deadcode --fix`           | 4 pages, such as /docs/overview/        | 4 pages, such as /docs/overview/        | 4 pages, such as /docs/overview/        |
| `rasp check ci`                 | on no page                              | on no page                              | on no page                              |
| `--ignore-unknown`              | 2 pages, such as /docs/ci/              | 2 pages, such as /docs/ci/              | 2 pages, such as /docs/ci/              |
| `--strict`                      | 7 pages, such as /docs/commands/        | 7 pages, such as /docs/commands/        | 7 pages, such as /docs/commands/        |
| `--output-format json`          | 4 pages, such as /docs/ci/              | 4 pages, such as /docs/ci/              | 4 pages, such as /docs/ci/              |
| `RASP_OFFLINE`                  | 6 pages, such as /docs/doctor/          | 6 pages, such as /docs/doctor/          | 6 pages, such as /docs/doctor/          |
| `allow_unfollowed_settings`     | 2 pages, such as /docs/languages/       | 2 pages, such as /docs/languages/       | 2 pages, such as /docs/languages/       |
| `vendored = true`               | 5 pages, such as /docs/audit/           | 5 pages, such as /docs/audit/           | 5 pages, such as /docs/audit/           |
| `include = [`                   | 5 pages, such as /docs/i18n/            | 5 pages, such as /docs/i18n/            | 5 pages, such as /docs/i18n/            |
| `govet = "off"`                 | 2 pages, such as /docs/languages/       | 2 pages, such as /docs/languages/       | 2 pages, such as /docs/languages/       |
| `clippy = "off"`                | 10 pages, such as /docs/overview/       | 9 pages, such as /docs/overview/        | 9 pages, such as /docs/overview/        |
| `dart = "off"`                  | on no page                              | on no page                              | on no page                              |
| `rasp run`                      | 257 pages, such as /docs/               | 257 pages, such as /docs/               | 257 pages, such as /docs/               |
| `strict: false`                 | 1 pages, such as /docs/ci/              | 1 pages, such as /docs/ci/              | 1 pages, such as /docs/ci/              |
| `dialect = `                    | 1 pages, such as /docs/languages/       | 1 pages, such as /docs/languages/       | 1 pages, such as /docs/languages/       |
| `off = [`                       | 3 pages, such as /docs/ci/              | 3 pages, such as /docs/ci/              | 3 pages, such as /docs/ci/              |
| `--fmt`                         | 1 pages, such as /docs/commands/watch/  | 1 pages, such as /docs/commands/watch/  | 1 pages, such as /docs/commands/watch/  |
| `rasp-ignore`                   | 21 pages, such as /docs/rules/          | 21 pages, such as /docs/rules/          | 21 pages, such as /docs/rules/          |
| `custom/`                       | 3 pages, such as /docs/rules/           | 3 pages, such as /docs/rules/           | 3 pages, such as /docs/rules/           |
| `RASP_HADOLINT`                 | 1 pages, such as /docs/languages/       | 1 pages, such as /docs/languages/       | 1 pages, such as /docs/languages/       |
| `RASP_CLANG_FORMAT`             | on no page                              | on no page                              | on no page                              |

`dart = "off"` stands on no page, but rasp itself names it in its message, and case `dart-turned-off` shows that it works. `rasp check ci` and `RASP_CLANG_FORMAT` stand on no page either; the cases `folder-ci` and `env-clang_format` show them.
