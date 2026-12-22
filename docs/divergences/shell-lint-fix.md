# Shell: `lint --fix` leaves out fixes that can change the script

ShellCheck 0.12.0 offers fixes for a person to review, and most of them change what a script does. rasp reports these findings, and `lint --fix` leaves the script as it is:

```sh
files="a b"
rm -f $files

# with the fix of SC2086, which removes one file named "a b"
rm -f "$files"
```

`lint --fix` applies two fixes. `` `date` `` becomes `$(date)` (SC2006) when the command between the backticks holds no backslash, no `#` and no `case` and does not start with a parenthesis: ``"`basename \"$name\"`"`` and `"$(basename \"$name\")"` are different commands. `$name` becomes `${name}` (SC2250) when the project turns that rule on.
