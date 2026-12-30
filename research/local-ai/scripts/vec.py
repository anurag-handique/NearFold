# vector search speed, size and recall. usage: vec.py <engine> <vectors> <dims>
# engines: vec0-f32 vec0-i8 vec0-bit vec1-flat vec1-ivf svec-i8 usearch-i8 usearch-f32; needs $LAB/base.npy and queries.npy from mkvec.py
import sys,time,os,sqlite3,numpy as np,json,subprocess
H=os.environ["LAB"];import apsw;SP=os.path.dirname(os.path.dirname(apsw.__file__))
def rss():
    return int([l for l in open("/proc/self/status") if l.startswith("VmHWM")][0].split()[1])//1024
def data(n,d):
    r=np.random.default_rng(0);X=np.load(H+"/base.npy")[:,:d].astype(np.float32);Qr=np.load(H+"/queries.npy")[:,:d].astype(np.float32)
    X/=np.linalg.norm(X,axis=1,keepdims=True);Qr/=np.linalg.norm(Qr,axis=1,keepdims=True)
    if n>len(X):
        # larger sets: blends of two nearby-topic real vectors plus noise (synthetic, reported as such)
        out=[X]
        while sum(map(len,out))<n:
            a=X[r.integers(0,len(X),50000)];b=X[r.integers(0,len(X),50000)];w=r.uniform(.6,.95,(50000,1)).astype(np.float32)
            y=w*a+(1-w)*b+r.normal(0,.25/np.sqrt(d),(50000,d)).astype(np.float32);out.append(y/np.linalg.norm(y,axis=1,keepdims=True))
        X=np.concatenate(out)[:n]
    else: X=X[:n]
    return X,Qr
def main(phase=None):
    eng,n,d=sys.argv[1],int(sys.argv[2]),int(sys.argv[3]);K=10;Z=f"/tmp/vb_{eng}_{n}_{d}.npz";phase=sys.argv[4] if len(sys.argv)>4 else "build"
    if phase=="query": z=np.load(Z);Qv=z["q"];T=z["t"];build=float(z["b"])
    else: X,Qv=data(n,d)
    if phase=="build":
        T=np.empty((len(Qv),K),int)
        for i,q in enumerate(Qv): T[i]=np.argpartition(-(X@q),K)[:K]
    f=f"/tmp/vb_{eng}_{n}_{d}.db"
    for s in ("","-wal","-journal"):
        if phase=="build" and os.path.exists(f+s): os.remove(f+s)
    t0=time.time();setts=[""]
    blob=lambda v:v.astype(np.float32).tobytes()
    if eng.startswith("usearch"):
        from usearch.index import Index
        dt="i8" if eng.endswith("i8") else "f32"
        ix=Index(ndim=d,metric="cos",dtype=dt,expansion_search=200)
        if phase=="build": ix.add(np.arange(n),X,threads=4);ix.save(f);build=time.time()-t0
        else: ix=Index.restore(f,view=False);ix.expansion_search=200;ask=lambda q,s:ix.search(q,K).keys.tolist()
    else:
        import apsw
        c=apsw.Connection(f);c.enable_load_extension(True);c.execute("pragma journal_mode=wal;pragma synchronous=normal")
        c.load_extension({"vec0":SP+"/sqlite_vec/vec0","vec1":SP+"/apsw/sqlite_extra_binaries/vec1.so","svec":SP+"/sqlite_vector/binaries/vector"}[eng.split("-")[0]])
        if phase=="build":
            c.execute("begin")
            if eng=="vec0-f32": c.execute(f"create virtual table t using vec0(e float[{d}] distance_metric=cosine)");ins="insert into t(rowid,e) values(?,?)"
            if eng=="vec0-i8": c.execute(f"create virtual table t using vec0(e int8[{d}] distance_metric=cosine)");ins="insert into t(rowid,e) values(?,vec_quantize_int8(?,'unit'))"
            if eng=="vec0-bit": c.execute(f"create virtual table t using vec0(e bit[{d}],+f blob)");ins="insert into t(rowid,e,f) values(?1,vec_quantize_binary(?2),?2)"
            if eng.startswith("vec1"): c.execute("create virtual table t using vec1(e)");ins="insert into t(rowid,e) values(?,?)"
            if eng.startswith("svec"): c.execute("create table t(id integer primary key,e blob)");ins="insert into t(id,e) values(?,?)"
            c.executemany(ins,((i,blob(X[i])) for i in range(n)));c.execute("commit")
            if eng=="vec1-flat": c.execute("""insert into t(cmd,arg) values('rebuild','{"index":"flat","distance":"cos"}')""")
            if eng=="vec1-ivf":
                c.execute("select vec1_config('nthread',4)").fetchall();nb=int(4*n**.5)
                c.execute(f"""insert into t(cmd,arg) select 'rebuild',(select vec1_train(e,'{{"distance":"cos","nbucket":{nb},"quantizer":"opq","codesize":{d//8}}}') from (select e from t order by random() limit {min(n,60000)}))""")
        if eng.startswith("svec"):
            c.execute(f"select vector_init('t','e','type=FLOAT32,dimension={d},distance=COSINE')").fetchall()
            if phase=="build": c.execute("select vector_quantize('t','e','qtype=INT8')").fetchall()
            else: c.execute("select vector_quantize_preload('t','e')").fetchall()
        if eng=="vec1-ivf": setts=[.02,.05,.15]
        if phase=="build": build=time.time()-t0
        sql={"vec0-f32":lambda s:"select rowid from t where e match ?1 and k=10","vec0-i8":lambda s:"select rowid from t where e match vec_quantize_int8(?1,'unit') and k=10",
          "vec0-bit":lambda s:"select rowid from (select rowid,f from t where e match vec_quantize_binary(?1) and k=200) order by vec_distance_cosine(f,?1) limit 10",
          "vec1-flat":lambda s:"select rowid from t(?1,'{\"K\":10}')","vec1-ivf":lambda s:f"select rowid from (select rowid,e from t(?1,'{{\"K\":100,\"nprobe\":{s}}}')) order by vec1_cos_distance(?1,e) limit 10",
          "svec-i8":lambda s:"select rowid from vector_quantize_scan('t','e',?1,10)"}[eng]
        ask=lambda q,s:[r[0] for r in c.execute(sql(s),(blob(q),))]
    if phase=="build":
        np.savez(Z,q=Qv,t=T,b=build)
        if not eng.startswith("usearch"): c.execute("pragma wal_checkpoint(truncate)").fetchall();c.close()
        subprocess.run([sys.executable,__file__,*sys.argv[1:4],"query"]);os.remove(f);os.remove(Z);return
    for s in setts:
        L=[];h=0;ask(Qv[0],s)
        for i,q in enumerate(Qv):
            t=time.time();r=ask(q,s);L.append(time.time()-t);h+=len(set(r)&set(T[i].tolist()))
        L.sort();print(json.dumps(dict(engine=eng,n=n,dims=d,setting=s,build_s=round(build,1),median_ms=round(1000*L[len(L)//2],1),p95_ms=round(1000*L[int(len(L)*.95)],1),recall10=round(h/len(Qv)/K,3),disk_mb=round(sum(os.path.getsize(f+x) for x in ("","-wal") if os.path.exists(f+x))/1e6),peak_mb=rss())),flush=True)
main()
