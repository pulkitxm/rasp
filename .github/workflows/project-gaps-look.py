import collections,pathlib,re,shutil,subprocess,sys
repos,work,fmt,lint=map(pathlib.Path,sys.argv[1:5])
shutil.rmtree(work,ignore_errors=True); work.mkdir()
src=[p for p in sorted(repos.rglob("*.swift")) if p.is_file() and b"swiftlint:" in p.read_bytes()]
(work/"c.json").write_text("{}"); (work/"l.yml").write_text("{}\n")
run=lambda *c,i:subprocess.run(list(map(str,c)),input=i.encode(),capture_output=True,check=True).stdout.decode()
out=work/"out"; out.mkdir()
run(fmt,"--configuration",work/"c.json","--out",out,i="\n".join(map(str,src))+"\n")
t=work/"t"; t.mkdir(); pairs=[]
for n,p in enumerate(src):
    o=out/f"{n}.out"
    if o.exists():
        q=t/f"{n}.swift"; q.write_bytes(o.read_bytes()); pairs.append((p,q))
def found(ps):
    r=collections.defaultdict(list)
    for l in run(lint,"--config",work/"l.yml",i="\n".join(map(str,ps))+"\n").splitlines():
        f=l.split("\t")
        if len(f)>3 and f[3]=="superfluous_disable_command": r[f[0]].append((int(f[1]),l))
    return r
b,a=found([p for p,_ in pairs]),found([q for _,q in pairs])
name=lambda l:re.search(r"'([^']+)'",l).group(1)
count=collections.Counter(); shown=0
print(len(pairs),"files; before",sum(map(len,b.values())),"after",sum(map(len,a.values())))
for p,q in pairs:
    left=collections.Counter(name(l) for _,l in b.get(str(p),[]))
    for line,l in a.get(str(q),[]):
        r=name(l)
        if left[r]: left[r]-=1; continue
        count[r]+=1
        if count[r]<=12:
            s=q.read_text().splitlines()
            o=p.read_text().splitlines(); key=s[line-1].split("swiftlint:")[-1] if "swiftlint:" in s[line-1] else None
            print(f"\n[{r}] {p.relative_to(repos)} line {line}")
            print("  after:"); print("\n".join("    "+x[:190] for x in s[max(0,line-3):line+4]))
            for i,x in enumerate(o):
                if "swiftlint:" in x and r in x and (key is None or key.strip()==x.split("swiftlint:")[-1].strip()):
                    print("  before:"); print("\n".join("    "+y[:190] for y in o[max(0,i-2):i+4])); break
print("COUNT",count)
