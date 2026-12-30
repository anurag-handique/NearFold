# retrieval quality: FTS5 variants vs embedding models vs both, on the question set
# usage: embed.py <llama bin dir>
import json,subprocess,sys,time,urllib.request,re,os,apsw,numpy as np
H=os.path.dirname(os.path.abspath(__file__))+"/../data";L=os.environ["LAB"]
P=[json.loads(l) for l in open(H+"/passages.jsonl")];Q=[q for q in map(json.loads,open(H+"/questions.jsonl")) if q["gold"]]
Q+=[dict(id="r%02d"%i,k="hard-"+k,gold=[g],q=q) for i,(k,g,q) in enumerate(l.rstrip("\n").split("\t") for l in open(H+"/hard-searches.tsv"))]
IDS=[p["id"] for p in P]
M={"embeddinggemma-300m":("models/embeddinggemma_q8_0/embeddinggemma-300M-Q8_0.gguf","mean",lambda q:"task: search result | query: "+q,lambda p:f"title: {p['t']} | text: {p['x']}"),
"qwen3-embedding-0.6b":("models/qwen3-embedding_0.6b-q8_0/Qwen3-Embedding-0.6B-Q8_0.gguf","last",lambda q:"Instruct: Given a question, retrieve the passage from personal files that answers it\nQuery:"+q,lambda p:p['t']+"\n"+p['x']),
"nomic-v2-moe-q8":("models/nomic-q8.gguf","mean",lambda q:"search_query: "+q,lambda p:"search_document: "+p["t"]+"\n"+p["x"]),
"granite-embedding-278m-q8":("models/granite-emb-q8.gguf","cls",lambda q:q,lambda p:p['t']+"\n"+p['x'])}
def post(port,texts):
    r=json.load(urllib.request.urlopen(urllib.request.Request(f"http://127.0.0.1:{port}/v1/embeddings",json.dumps({"input":texts}).encode(),{"Content-Type":"application/json"}),timeout=900))
    a=np.array([d["embedding"] for d in sorted(r["data"],key=lambda d:d["index"])],dtype=np.float32);return a/np.linalg.norm(a,axis=1,keepdims=True)
class Server:
    def __init__(s,B,f,pool,port=8095,ctx=2048):
        s.port=port;s.p=subprocess.Popen([B+"/llama-server","-m",L+"/"+f,"--embedding","--pooling",pool,"-c",str(ctx),"-b",str(ctx),"-ub",str(ctx),"-np","1","-t","4","--port",str(port),"--cache-ram","0"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        for _ in range(600):
            try: urllib.request.urlopen(f"http://127.0.0.1:{port}/health",timeout=1);return
            except Exception: time.sleep(.1)
        raise SystemExit("server did not start")
    def peak(s): return int(re.search(r"VmHWM:\s+(\d+)",open(f"/proc/{s.p.pid}/status").read())[1])//1024
    def close(s): s.p.terminate();s.p.wait()
def report(name,rank,extra=""):
    o={}
    for k in ("en","hi","x","hard-en","hard-hi","hard-x","all"):
        qs=[i for i,q in enumerate(Q) if k=="all" or q["k"]==k or (q["k"]=="inj" and k==("en" if q["id"]=="i01" else "hi"))]
        g=lambda n:sum(set(Q[i]["gold"])<=set(rank[i][:n]) for i in qs)
        f=sum(rank[i][:1]!=[] and rank[i][0] in Q[i]["gold"] for i in qs)
        o[k]=dict(n=len(qs),first=f,top3=g(3),top5=g(5))
    print(name,json.dumps(o),extra,flush=True)
def fts(tok):
    c=apsw.Connection(":memory:");c.execute(f"create virtual table f using fts5(t,x,tokenize=\"{tok}\")")
    for p in P:c.execute("insert into f values(?,?)",(p["t"],p["x"]))
    R=[]
    for q in Q:
        w=re.findall(r"[^\s?,.।]+",q["q"])
        if "trigram" in tok:w=[x for x in w if len(x)>2]
        e=" OR ".join('"'+x.replace('"','')+'"' for x in w)
        R.append([IDS[r[0]-1] for r in c.execute("select rowid from f where f match ? order by bm25(f) limit 50",(e,))])
    return R
def rrf(a,b):
    R=[]
    for x,y in zip(a,b):
        s={}
        for l in (x,y):
            for i,d in enumerate(l): s[d]=s.get(d,0)+1/(60+i)
        R.append(sorted(s,key=lambda d:-s[d]))
    return R
if __name__=="__main__":
    B=sys.argv[1];F={}
    for t in ["unicode61","unicode61 categories 'L* N* Co M*'","porter unicode61 categories 'L* N* Co M*'","trigram"]:
        F[t]=fts(t);report("FTS5 "+t,F[t])
    best=F["porter unicode61 categories 'L* N* Co M*'"]
    for n,(f,pool,fq,fp) in M.items():
        s=Server(B,f,pool);t=time.time();D=post(s.port,[fp(p) for p in P]) if n else 0;t1=time.time()-t
        lat=[];E=[]
        for q in Q:
            t=time.time();E.append(post(s.port,[fq(q["q"])])[0]);lat.append(time.time()-t)
        S=np.array(E)@D.T;R=[[IDS[j] for j in np.argsort(-r)] for r in S]
        report(n,R,f"dims={D.shape[1]} passages/s={len(P)/t1:.1f} query_ms={1000*np.median(lat):.0f} peakMB={s.peak()}")
        for d in (512,256,128):
            if "granite" in n: break
            a=D[:,:d]/np.linalg.norm(D[:,:d],axis=1,keepdims=True);b=np.array(E)[:,:d];report(f"  {n}@{d}",[[IDS[j] for j in np.argsort(-r)] for r in b@a.T])
        report(f"  {n}+FTS5",rrf(R,best));s.close()
