import json, subprocess, sys

listed, out = sys.argv[1:]
recorded = json.load(open(listed, encoding="utf-8"))
texts = list(recorded["shown_by_github"])
html = {}
for text in texts:
    args = ["cmark-gfm", "--to", "html", "--unsafe"]
    for name in ["table", "strikethrough", "autolink", "tagfilter", "tasklist", "footnotes"]:
        args += ["-e", name]
    if len(text.encode()) % 2:
        args.append("--strikethrough-double-tilde")
    html[text] = subprocess.run(args, input=text.encode(), stdout=subprocess.PIPE, check=True).stdout.decode()
recorded["shown_by_github"] = html
json.dump(recorded, open(out, "w", encoding="utf-8"), ensure_ascii=False, indent=0, sort_keys=True)
print(len(html), "texts", len(recorded["shortened"]), "shortened", len(set(recorded["shortened"].values())), "short ones")
