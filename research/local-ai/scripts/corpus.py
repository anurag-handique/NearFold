# real, openly licensed text for the vector tests: docstrings and guides from installed BSD/Apache/MIT packages
import os,site,ast,glob,re,json,random
S=[];seen=set()
for f in glob.glob(site.getsitepackages()[0]+"/torch/**/*.py",recursive=True)+glob.glob(site.getsitepackages()[0]+"/transformers/**/*.py",recursive=True)+glob.glob(site.getsitepackages()[0]+"/numpy/**/*.py",recursive=True):
    try: T=ast.parse(open(f,errors="replace").read())
    except Exception: continue
    for n in ast.walk(T):
        if isinstance(n,(ast.FunctionDef,ast.ClassDef,ast.Module)) and (d:=ast.get_docstring(n)):
            w=d.split()
            for i in range(0,len(w),60):
                t=" ".join(w[i:i+60])
                if len(w[i:i+60])>=25 and t not in seen: seen.add(t);S.append(t[:600])
random.Random(0).shuffle(S);print(len(S));json.dump(S[:9200],open(os.environ["LAB"]+"/corpus.json","w"))
