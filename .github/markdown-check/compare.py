import collections, random, sys

def read(name):
    rows = {}
    for line in open(name, encoding="utf-8"):
        file, number, rule, column, detail = (line.rstrip("\n").split("\t") + [""] * 5)[:5]
        rows.setdefault((file, int(number), rule), []).append((column, detail))
    return rows

official, own = read(sys.argv[1]), read(sys.argv[2])
most = int(sys.argv[3])
failed = {row[0] for row in official if row[2] == "FAILED"}
print("markdownlint failed on", len(failed))
official = {row: found for row, found in official.items() if row[0] not in failed}
own = {row: found for row, found in own.items() if row[0] not in failed}
same = official.keys() & own.keys()
lost, extra = official.keys() - own.keys(), own.keys() - official.keys()
print("==", sys.argv[2], "same", len(same), "missing", len(lost), "extra", len(extra))
table = collections.defaultdict(lambda: [0, 0, 0, 0])
shifted = []
for sort, rows in enumerate((same, lost, extra)):
    for row in rows:
        table[row[2]][sort] += 1
def in_units(row, columns):
    file, number, _ = row
    lines = open(file, encoding="utf-8", errors="replace").read().replace("\r\n", "\n").split("\n")
    text = lines[number - 1].lstrip("\ufeff") if number <= len(lines) else ""
    return {str(len(text[: int(one) - 1].encode("utf-16-le")) // 2 + 1) for one in columns}

for row in same:
    columns = {one[0] for one in official[row]} - {""}
    if columns and columns != {one[0] for one in own[row]} and columns != in_units(row, {one[0] for one in own[row]}):
        table[row[2]][3] += 1
        shifted.append(row)
for rule, (a, b, c, d) in sorted(table.items()):
    print(f"{rule} same {a:7} missing {b:6} extra {c:6} other column {d:6}" + (" <<<" if b or c else ""))
random.seed(1)
for title, rows, source in (("missing", lost, official), ("extra", extra, own), ("column", shifted, own)):
    by_rule = collections.defaultdict(list)
    for row in rows:
        by_rule[row[2]].append(row)
    for rule, rows in sorted(by_rule.items()):
        for row in sorted(random.sample(sorted(rows), min(most * (1 if title != 'column' else 1), len(rows)))):
            file, number, _ = row
            text = open(file, encoding="utf-8", errors="replace").read().split("\n")
            if len(text) < 12:
                print(title, rule, f"{file}:{number}", source[row][:2], [one[0] for one in official[row]] if title == "column" else "", repr("\n".join(text)[:300]))
                continue
            around = [text[at][:110] for at in range(max(0, number - 2), min(len(text), number + 1))]
            other = [one[0] for one in official[row]] if title == "column" else ""
            print(title, rule, f"{file}:{number}", source[row][:2], other, around)
