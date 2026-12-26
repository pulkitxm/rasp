## 919

a comment behind the end of a c++ namespace stays, where rasp fmt used to replace it with the name of the namespace.

```text
# before
$ tail -n 1 kettle.cpp
} // TODO: remove this once the old lid is gone
$ rasp fmt
formatted kettle.cpp  +2 -2
✓ formatted 1 file
Scanned 2 files in 130ms
$ tail -n 1 kettle.cpp
}  // namespace kettle

# after
$ tail -n 1 kettle.cpp
} // TODO: remove this once the old lid is gone
$ rasp fmt
formatted kettle.cpp  +2 -2
✓ formatted 1 file
Scanned 2 files in 11ms
$ tail -n 1 kettle.cpp
}  // TODO: remove this once the old lid is gone
```

rasp init downloads the tools of a project at the same time, no longer one after the other.

```text
# before
$ ls
Cup.java
Dockerfile
Tea.kt
pour.sh
tea.md
tea.php
$ rm -rf ~/.cache/rasp/tools
$ rasp init | tail -n 1
Set up 6 ecosystems in 5.21s

# after
$ rm -rf ~/.cache/rasp/tools
$ rasp init | tail -n 1
Set up 6 ecosystems in 1.08s
```

## 921

code between two hugo tags keeps its indentation and its stars.

```text
# before
$ rasp fmt --diff
--- a/tea.md
+++ b/tea.md
@@ -2,5 +2,5 @@
 
 {{< code-toggle file=tea >}}
 [params]
-  pattern = *mint* * green
+pattern = _mint_ * green
 {{< /code-toggle >}}
would reformat tea.md  +1 -1
✗ 1 file needs formatting
Scanned 1 file in 3ms

# after
$ rasp fmt --diff
✓ 0 files need formatting
Scanned 1 file in 3ms
```

the first rasp init also says what rasp finds in the project and how much of it rasp can fix.

```text
# before
$ rasp init
no ecosystem here needs an external tool; run `rasp init --agents` to wire coding agents or `rasp init --ci github` to add a CI workflow
Looked for ecosystems in 2ms

# after
$ rasp init
no ecosystem here needs an external tool; run `rasp init --agents` to wire coding agents or `rasp init --ci github` to add a CI workflow
`rasp` finds 2 errors and 2 warnings here:
  conflict-markers: 2 errors
  debug-leftovers: 1 warning
  trailing-whitespace: 1 warning
`rasp --fix` fixes 1 of them; run `rasp` to see each one
Looked for ecosystems in 4ms
```

## 923

a package that turns a rule off in its own rasp.toml is left alone by a run from the top folder too.

```text
# before
$ cat packages/tools/rasp.toml
[rules]
todo-comments = "off"
$ rasp
packages/tools/lid.ts
      1:24  error  TODO marker  todo-comments
         │  export const lids = 2; // TODO: count again
         │                         ^^^^^^^^^^^^^^^^^^^^

✗ 1 error and 0 warnings in 1 file
Checked 4 files in 1ms

# after
$ rasp
✓ no problems
Checked 4 files in 2ms
```

rasp fmt from the top folder follows the quotes that a package sets for itself.

```text
# before
$ cat packages/tools/rasp.toml
[fmt]
single_quote = true
$ rasp fmt --diff
--- a/packages/tools/lid.ts
+++ b/packages/tools/lid.ts
@@ -1 +1 @@
-export const lid = 'red';
+export const lid = "red";
would reformat packages/tools/lid.ts  +1 -1
✗ 1 file needs formatting
Scanned 4 files in 4ms

# after
$ rasp fmt --diff
✓ 0 files need formatting
Scanned 4 files in 1ms
```
## 919

a comment behind the end of a c++ namespace stays, where rasp fmt used to replace it with the name of the namespace.

```text
# before
$ rasp fmt --diff
--- a/kettle.cpp
+++ b/kettle.cpp
@@ -1,3 +1,3 @@
 namespace kettle {
-int boil(int cups){return cups*3;}
-} // TODO: remove this once the old lid is gone
+int boil(int cups) { return cups * 3; }
+}  // namespace kettle
would reformat kettle.cpp  +2 -2
✗ 1 file needs formatting
Scanned 2 files in 153ms

# after
$ rasp fmt --diff
--- a/kettle.cpp
+++ b/kettle.cpp
@@ -1,3 +1,3 @@
 namespace kettle {
-int boil(int cups){return cups*3;}
-} // TODO: remove this once the old lid is gone
+int boil(int cups) { return cups * 3; }
+}  // TODO: remove this once the old lid is gone
would reformat kettle.cpp  +2 -2
✗ 1 file needs formatting
Scanned 2 files in 8ms
```

rasp init downloads the tools of a project at the same time, no longer one after the other.

```text
# before
$ ls
Cup.java
Dockerfile
Tea.kt
pour.sh
tea.md
tea.php
$ rm -rf ~/.cache/rasp/tools
$ rasp init | tail -n 1
Set up 6 ecosystems in 5.32s

# after
$ rm -rf ~/.cache/rasp/tools
$ rasp init | tail -n 1
Set up 6 ecosystems in 1.33s
```

## 921

code between two hugo tags keeps its indentation and its stars.

```text
# before
$ rasp fmt --diff
--- a/tea.md
+++ b/tea.md
@@ -2,5 +2,5 @@
 
 {{< code-toggle file=tea >}}
 [params]
-  pattern = *mint* * green
+pattern = _mint_ * green
 {{< /code-toggle >}}
would reformat tea.md  +1 -1
✗ 1 file needs formatting
Scanned 1 file in 2ms

# after
$ rasp fmt --diff
✓ 0 files need formatting
Scanned 1 file in 5ms
```

the first rasp init also says what rasp finds in the project and how much of it rasp can fix.

```text
# before
$ rasp init | grep -v '^shell: '
Set up 1 ecosystem in 2ms

# after
$ rasp init | grep -v '^shell: '
`rasp` finds 2 errors and 2 warnings here:
  conflict-markers: 2 errors
  debug-leftovers: 1 warning
  trailing-whitespace: 1 warning
`rasp --fix` fixes 1 of them; run `rasp` to see each one
`rasp lint` also runs the linters of the ecosystems above
Set up 1 ecosystem in 7ms
```
## 923

a package that turns a rule off in its own rasp.toml is left alone by a run from the top folder too.

```text
# before
$ cat packages/tools/rasp.toml
[rules]
todo-comments = "off"
$ rasp
packages/tools/lid.ts
      1:24  error  TODO marker  todo-comments
         │  export const lids = 2; // TODO: count again
         │                         ^^^^^^^^^^^^^^^^^^^^

packages/web/tea.ts
      1:24  error  TODO marker  todo-comments
         │  export const cups = 2; // TODO: ask how many
         │                         ^^^^^^^^^^^^^^^^^^^^^

✗ 2 errors and 0 warnings in 2 files
Checked 4 files in 8ms

# after
$ rasp
packages/web/tea.ts
      1:24  error  TODO marker  todo-comments
         │  export const cups = 2; // TODO: ask how many
         │                         ^^^^^^^^^^^^^^^^^^^^^

✗ 1 error and 0 warnings in 1 file
Checked 4 files in 1ms
```

rasp fmt from the top folder follows the quotes that a package sets for itself.

```text
# before
$ cat packages/tools/rasp.toml
[fmt]
single_quote = true
$ rasp fmt --diff
--- a/packages/tools/lid.ts
+++ b/packages/tools/lid.ts
@@ -1 +1 @@
-export const lid = 'red';
+export const lid = "red";
would reformat packages/tools/lid.ts  +1 -1
✗ 1 file needs formatting
Scanned 4 files in 960µs

# after
$ rasp fmt --diff
✓ 0 files need formatting
Scanned 4 files in 1ms
```

## 929

markdown that an editor sends through stdin stays a list, where rasp fmt used to format it as python.

```text
# before
$ cat tea.md
# Tea
*  green
*  black
$ rasp fmt --stdin-filepath tea.md - < tea.md
# Tea
*green
*black

# after
$ rasp fmt --stdin-filepath tea.md - < tea.md
# Tea

- green
- black
```

rasp lint finds the include folder of a c++ project by itself.

```text
# before
$ find . -name "*.h" -o -name "*.cpp"
./src/main.cpp
./include/tea/cups.h
$ rasp lint
src/main.cpp
      1:10  error  'tea/cups.h' file not found  clang-tidy/clang-diagnostic-error
         │  #include "tea/cups.h"
         │           ^

✗ 1 error and 0 warnings in 1 file
Checked 2 files in 806ms
warning: clang-tidy could not find headers included in 1 file, because there is no compile_commands.json with the include folders; CMake writes one with -DCMAKE_EXPORT_COMPILE_COMMANDS=ON and Meson always does

# after
$ rasp lint
✓ no problems
Checked 2 files in 56ms
```
