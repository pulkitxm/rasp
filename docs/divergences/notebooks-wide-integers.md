# Notebooks: integers keep every digit

ruff 0.17.7 writes a notebook again from numbers of 64 bits, so an integer in a saved output or in the metadata that does not fit is rounded. rasp puts the digits back.

With the source:

```json
{ "id": 123456789012345678901234567890 }
```

ruff prints `{ "id": 1.2345678901234568e29 }`, rasp prints the source as it is.
