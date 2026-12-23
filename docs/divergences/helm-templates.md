# Helm: chart templates are left alone

Files in the `templates` folder of a chart, next to its `Chart.yaml`, are Go templates that become YAML when Helm renders them. Prettier 3.10.3 formats the ones that happen to parse as YAML and reports the others as syntax errors. Its changes reach the rendered chart. With the source:

```text
password: '{{ .Values.password }}'
text: |
        {{ .Values.text | nindent 8 }}
```

Prettier prints:

```text
password: "{{ .Values.password }}"
text: |
  {{ .Values.text | nindent 8 }}
```

YAML reads a backslash in the first password as it is, and in the second as the start of an escape sequence. rasp formats `Chart.yaml` and the values files and leaves the templates as written. This holds for every file in that folder, whatever its extension, except Python files.
