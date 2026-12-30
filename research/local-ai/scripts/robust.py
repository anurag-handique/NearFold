# behaviour under delete, update, reopen, sudden kill, wrong input. usage: robust.py <vec0|vec1>
import apsw,sys,os,subprocess,numpy as np,signal,time
SP=os.path.dirname(os.path.dirname(apsw.__file__));E=sys.argv[1];F=f"/tmp/rb_{E}.db";d=64
def op():
    c=apsw.Connection(F);c.enable_load_extension(True);c.load_extension(SP+("/sqlite_vec/vec0" if E=="vec0" else "/apsw/sqlite_extra_binaries/vec1.so"));c.execute("pragma journal_mode=wal");return c
knn="select rowid from t where e match ? and k=5" if E=="vec0" else "select rowid from t(?,5)"
b=lambda v:np.asarray(v,dtype=np.float32).tobytes()
if len(sys.argv)>2:
    c=op();r=np.random.default_rng(9);i=100000
    while True:
        c.execute("begin")
        for _ in range(200): c.execute("insert into t(rowid,e) values(?,?)",(i,b(r.normal(size=d))));i+=1
        c.execute("delete from t where rowid=?",(i-150,));c.execute("commit")
for s in ("","-wal","-shm"):
    if os.path.exists(F+s): os.remove(F+s)
c=op();r=np.random.default_rng(1);X=r.normal(size=(5000,d)).astype(np.float32)
c.execute(f"create virtual table t using vec0(e float[{d}])" if E=="vec0" else "create virtual table t using vec1(e)")
with c:
    for i,x in enumerate(X): c.execute("insert into t(rowid,e) values(?,?)",(i,b(x)))
if E=="vec1": c.execute("""insert into t(cmd,arg) values('rebuild','{"index":"flat","distance":"l2"}')""")
top=lambda c,x:[r[0] for r in c.execute(knn,(b(x),))]
print("self match",all(top(c,X[i])[0]==i for i in range(0,5000,250)))
c.execute("delete from t where rowid=250");print("deleted row gone",250 not in top(c,X[250]))
try: c.execute("update t set e=? where rowid=500",(b(X[250]),));print("update works",top(c,X[250])[0]==500)
except Exception as e: print("update error:",e)
for n,v in dict(short=b(X[0][:10]),empty=b"",odd=b"abc",nan=b([float("nan")]*d),text="hello",null=None).items():
    for w,q in (("insert","insert into t(rowid,e) values(999999,?)"),("search",knn)):
        try: x=list(c.execute(q,(v,)));print(f"  {n} {w}: accepted",x[:3]); w=="insert" and c.execute("delete from t where rowid=999999")
        except Exception as e: print(f"  {n} {w}: refused ({str(e)[:70]})")
try: c.execute("savepoint a");c.execute("insert into t(rowid,e) values(777777,?)",(b(X[1]),));c.execute("rollback to a");c.execute("release a");print("rollback clean",777777 not in top(c,X[1]))
except Exception as e: print("rollback error",e)
c.close();bad=0
for k in range(8):
    p=subprocess.Popen([sys.executable,__file__,E,"w"]);time.sleep(.6+.13*k);p.send_signal(signal.SIGKILL);p.wait()
    c=op();ok=c.execute("pragma integrity_check").fetchall()==[("ok",)] and top(c,X[750])[0]==750;bad+=not ok
    c.execute("delete from t where rowid>=100000");c.close()
print("sudden kill x8, failures:",bad)
