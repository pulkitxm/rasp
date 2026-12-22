# YAML: a comment below a block text in a list stays a comment

```text
script:
  - |
      make test
    # make lint
  - make build
```

Prettier 3.10.3 gives the comment the indentation of the text, and `# make lint` becomes a line of the script. rasp puts the comment below the dash of its item:

```yaml
script:
  - |
    make test
  # make lint
  - make build
```
