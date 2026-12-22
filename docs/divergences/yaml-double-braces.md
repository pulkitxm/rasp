# YAML: template values in double braces stay together

Go templates, Jinja and Helm write a value as `{{ name }}`. Without quotes, YAML reads that as a mapping inside a mapping, and Prettier 3.10.3 prints a space between the braces. The file is no template any more then. rasp prints a value that is wrapped in `{{` and `}}` as written.

With the source:

```text
replicas:   {{ .Values.replicas }}
```

Prettier prints:

```text
replicas: { { .Values.replicas } }
```

rasp prints:

```text
replicas: {{ .Values.replicas }}
```
