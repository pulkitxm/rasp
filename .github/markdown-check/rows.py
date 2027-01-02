import json, sys

report = json.load(open(sys.argv[1], encoding="utf-8"))
print("files checked", report["filesChecked"], "skipped", len(report.get("skipped", [])), file=sys.stderr)
folder = sys.argv[2]
for item in report["diagnostics"]:
    family, _, rule = item["rule"].partition("/")
    if family == "markdown":
        detail = item["message"].replace("\n", " ").replace("\t", " ")
        print(f"{folder}/{item['path']}\t{item['line']}\t{rule}\t{item['column']}\t{detail}")
