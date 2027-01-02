import collections, sys

def read(name):
    found = collections.defaultdict(lambda: collections.defaultdict(list))
    for line in open(name, encoding="utf-8"):
        path, number, rule, _, detail = line.rstrip("\n").split("\t", 4)
        folder, _, path = path.partition("/")
        found[rule][path].append((int(number), detail))
    return found

before, after = read(sys.argv[1]), read(sys.argv[2])
folder = sys.argv[3]
for rule in sorted(set(before) | set(after)):
    old, new = before[rule], after[rule]
    fresh = [path for path in new if path not in old]
    total = lambda found: sum(map(len, found.values()))
    print(f"{rule} before {total(old):8} after {total(new):8} files that were clean before {len(fresh):6}")
    for path in fresh[:4]:
        number, detail = new[path][0]
        text = open(f"{folder}/{path}", encoding="utf-8").read().split("\n")
        print("    ", f"{path}:{number}", detail[:100], [one[:90] for one in text[max(0, number - 2) : number + 1]])
