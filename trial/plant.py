import sys
path, old, new = sys.argv[1:]
text = open(path, encoding="utf-8").read()
assert text.count(old) == 1, text.count(old)
open(path, "w", encoding="utf-8", newline="\n").write(text.replace(old, new))
