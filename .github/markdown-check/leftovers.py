import json, os, sys

texts = [
    "# A\n\n:::note\n\n[foo]\n\n:::\n",
    "# A\n\n:::note[Some title that is far longer than the eighty characters that a line may have](#foo)\n\ntext\n\n:::\n",
    "# A\n\ntext\n- \n",
    "# A\n\ntext\n-\n\nmore\n",
    "# A\n\n- a\n\ntext\n10) b\n",
    "# A\n\ntext\n10) b\n",
    "# A\n\n- b\n<img src='x'>\n",
    "# A\n\n- b\n<b>x</b>\n",
    "# A\n\n> \n\n>\n",
    "# A\n\n>\n",
    "# A\n\n[a]: #b\nB\n--\n\n[a]\n",
    "# A\n\n[a]: #b\n---\n\n[a]\n",
    "# A\n\n[a]: #b\n===\n\n[a]\n",
    "# A\n\n- \n  a\n",
    "# A\n\n>     code\n",
    "# A\n\ntext\n\n1. \n\ntext\n",
    "# A\n\n>\t\tcode\n",
    "# A\n\n-\t\tcode\n",
    "# A\n\n1. B\n--\n",
    "# A\n\n* x *\n\n1. \n- \n",
    "# A\n\n![[[foo](uri1)](uri2)](uri3)\n",
    "# A\n\n[foo] [x](#a\n",
    "# A\n\n<del>*foo*</del>\n",
    "# A\n\n    code\n10) b\n",
    "# A\n\n- - b\n\n  text\n",
]
os.makedirs("left", exist_ok=True)
if sys.argv[1] == "write":
    for at, text in enumerate(texts):
        with open(f"left/{at:02}.md", "w") as file:
            file.write(text)
        print(f"left/{at:02}.md")
else:
    rows = []
    for name in sys.argv[2:4]:
        found = set()
        for line in open(name):
            file, number, rule = line.rstrip("\n").split("\t")[:3]
            found.add((file, int(number), rule))
        rows.append(found)
    for at, text in enumerate(texts):
        here = [sorted((number, rule) for file, number, rule in found if file == f"left/{at:02}.md") for found in rows]
        print("same  " if here[0] == here[1] else "DIFFER", json.dumps(text), "markdownlint", here[0], "rasp", here[1])
