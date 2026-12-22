# PHP: `lint --fix` leaves out fixes that can change the program

mago 1.66.3 calls some fixes safe that change what a program does. rasp reports these findings, and `lint --fix` leaves the code as it is:

| Rule                                                           | What the fix does                                                                                                                                    |
| -------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| `inline-variable-return`                                       | removes the assignment in `$cache = load(); return $cache;`, also when `$cache` is static, global or a reference, so the value is lost               |
| `prefer-static-closure`                                        | adds `static` to closures that are bound to an object later, such as Laravel macros, or that call `self::method()`, and PHP then stops with an error |
| `lowercase-keyword`                                            | writes the constant `SELF`, which every CodeIgniter 3 project defines, as `self`                                                                     |
| `no-short-opening-tag`                                         | writes `<?if` as `<?phpif`                                                                                                                           |
| `no-redundant-string-concat`                                   | writes `"$" . "name"` as `"$name"`, a variable                                                                                                       |
| `no-empty-comment`                                             | writes `return/**/1` as `return1`                                                                                                                    |
| `no-redundant-yield-from`                                      | changes the keys of `yield from [1]; yield from [2];`                                                                                                |
| `constant-condition`                                           | removes `if (false) { yield 1; }`, which makes the function a generator                                                                              |
| `prefer-early-continue`                                        | turns `if ($a < $b)` into `if ($a >= $b) { continue; }`, which differs for `NAN` and for arrays with different keys                                  |
| `use-compound-assignment`, `prefer-null-coalescing-assignment` | call a function in `$list[f()] = $list[f()] + 1` once and not twice                                                                                  |
| `no-redundant-nullsafe`                                        | writes `$user?->{$user->key()} ?? 1` with `->`, and the call on `null` is then an error                                                              |
| `no-protected-in-final`                                        | makes a property private that a trait declares as protected, which PHP refuses                                                                       |

rasp applies only the fixes on a tested list, so a fix of a new or rarely used rule is also left out.
