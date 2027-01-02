import os,subprocess,sys,tempfile,random,hashlib,json,shutil
B=sys.argv[1]; R=int(sys.argv[2]); N=12; random.seed(int(sys.argv[3]) if len(sys.argv)>3 else 1)
wrong=cached_total=warned=0
for turn in range(R):
    D=tempfile.mkdtemp(dir='/home'); L=tempfile.mkdtemp(dir='/home')
    def w(p,t): p=os.path.join(D,p); os.makedirs(os.path.dirname(p),exist_ok=True); open(p,'w').write(t)
    w('package.json','{ "private": true, "workspaces": ["libs/*"] }\n')
    w('rasp.toml','[tasks.test]\nrun = "sh t.sh"\ncache = true\nworkspaces = true\n')
    w('tsconfig.base.json','{ "compilerOptions": { "baseUrl": ".", "paths": { %s } } }\n'%', '.join('"@x/l%02d": ["libs/l%02d/src/index.ts"]'%(a,a) for a in range(N)))
    def state(a):
        h=hashlib.sha256()
        for b in ((a,a+1) if a%2==0 else (a,)): h.update(open(D+'/libs/l%02d/src/index.ts'%b,'rb').read())
        return h.hexdigest()
    writers=random.sample(range(N),3)
    for a in range(N):
        l='libs/l%02d'%a; b=a+1 if a%2==0 else a
        w(l+'/package.json','{ "name": "l%02d" }\n'%a); w(l+'/tsconfig.json','{ "extends": "../../tsconfig.base.json" }\n')
        w(l+'/src/index.ts',('import "@x/l%02d";\n'%b) if b!=a else 'export const a = 1;\n')
        s='cat src/index.ts %s | sha256sum | cut -d" " -f1 > %s/%d\nsleep 0.%02d\n'%('../l%02d/src/index.ts'%b if b!=a else '',L,a,random.choice([0,1,1,2,3,5,8]))
        if a in writers and True:
            t=random.randrange(N)
            if t not in(a,b): s+='[ -e %s/w%d ] || { echo "// %d" >> ../l%02d/src/index.ts; touch %s/w%d; }\nsleep 0.%02d\n'%(L,a,a,t,L,a,random.choice([0,2,4]))
        w(l+'/t.sh',s)
    subprocess.run('git init -q .; git add -A',shell=True,cwd=D)
    jobs=random.choice(['4','12','2'])
    o=subprocess.run([B,'run','test','-j',jobs],cwd=D,capture_output=True,text=True); warned+=(o.stdout+o.stderr).count('is not cached')
    v=json.loads(subprocess.run([B,'plan','test','--json'],cwd=D,capture_output=True,text=True).stdout)
    for n in v.get('nodes') or v['tasks']:
        if n['status']=='cached':
            a=int(n['package'][1:]); cached_total+=1
            if open('%s/%d'%(L,a)).read().strip()!=state(a): wrong+=1; print('WRONG',turn,n['package'],writers)
    shutil.rmtree(D); shutil.rmtree(L)
print(R,'runs',cached_total,'cached',warned,'not stored',wrong,'wrong')
