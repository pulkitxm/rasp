# GCC machine descriptions named `.md` are left alone

GCC keeps the description of each processor in `.md` files, which Prettier 3.10.3 reads as Markdown. It turns this:

```text
;; Registers from r0 to r15.
(define_predicate "low_register_operand"
  (and (match_code "reg")
       (match_test "REGNO (op) <= 15")))
```

into this:

```text
;; Registers from r0 to r15.
(define_predicate "low_register_operand"
(and (match_code "reg")
(match_test "REGNO (op) <= 15")))
```

rasp leaves a `.md` file alone when it starts with `;`, `/*` or `(define_` and has a line that starts with `(define_`.
