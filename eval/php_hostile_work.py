import os, subprocess, sys, time, shutil
from pathlib import Path
H=Path(sys.argv[1])/"hostile"
R=sys.argv[2]
shutil.rmtree(H, ignore_errors=True)
def n(o,c,d): return f"<?php\n$a = {o*d}1{c*d};\n"
def b(o,c,d): return f"<?php\n{o*d}{c*d}\n"
for k in map(int, sys.argv[3:]):
    files={"operators":"<?php\n$a = $b"+" . $b"*20000*k+";\n","calls":"<?php\n$a"+"->b()"*20000*k+";\n","brackets":n("[","]",20000*k),"round":n("(",")",20000*k),
    "closures":n("fn($x) => f(",")",2000*k),"not":n("!","",20000*k),"braces":b("{","}",10000*k),"ifs":b("if ($a) {","}",5000*k),"elses":"<?php\nif ($a) {}"+" else if ($a) {}"*5000*k+"\n",
    "functions":b("function a() {","}",3000*k),"open":b("if ($a) { while (1) { [","",5000*k),"types":"<?php\nfunction a("+"?"*10000*k+"int $a) {}\n","comment":"<?php\n/** @param "+"array<"*5000*k+"int $a */\nfunction a($a) {}\n"}
    for name,text in files.items():
        d=H/f"{name}{k}"; (d/".git").mkdir(parents=True); (d/"a.php").write_text(text); (d/"b.php").write_text("<?php\n\ndeclare(strict_types=1);\n\neval('a();');\n"); (d/"rasp.toml").write_text("[limits]\ntimeout = 20\n")
        t=time.time(); p=subprocess.run([R,"lint","--no-cache","."],cwd=d,capture_output=True,text=True,env={**os.environ,"NO_COLOR":"1"})
        out=p.stdout+p.stderr
        print(f"{name}{k} code {p.returncode} {time.time()-t:.1f}s b.php:{'no-eval' in out}", *[l[:260] for l in p.stderr.splitlines()[:3]], sep="\n   ",flush=True)
shutil.rmtree(H)
