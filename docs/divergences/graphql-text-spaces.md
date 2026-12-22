# GraphQL: a text value keeps the spaces at its ends

In a `"""` string, GraphQL drops the common indentation and the blank lines at both ends. Other spaces at the start and at the end of a line are part of the value. Prettier 3.10.3 removes them, which changes what a query or a default value sends.

With the source:

```text
{
  search(prefix: """  a""")
}
```

Prettier prints:

```text
{
  search(
    prefix: """
    a
    """
  )
}
```

rasp prints such a value as it is written. In a description these spaces mean nothing, so rasp removes them as Prettier does.
