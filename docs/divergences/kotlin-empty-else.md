# Kotlin: the semicolon of an empty `else` is not dropped

ktlint 2.0.0 removes the semicolon that ends an `else` without a body. The next statement then becomes that body. rasp leaves such a file as written and reports that it could not be formatted.

With the source:

```text
fun close(done: Boolean) {
    if (done) save() else;
    exit()
}
```

ktlint prints the following, which only calls `exit` when `done` is false:

```text
fun close(done: Boolean) {
    if (done) save() else
    exit()
}
```
