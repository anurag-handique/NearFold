# same questions through ONNX Runtime GenAI. usage: onnx_qa.py <model dir> <name> [ids]
import sys,time,json,re,onnxruntime_genai as og,qa
d,name=sys.argv[1:3];only=sys.argv[3].split(",") if len(sys.argv)>3 else None
t=time.time();c=og.Config(d);c.clear_providers()
m=og.Model(c);tk=og.Tokenizer(m);load=time.time()-t
out=open(f"{qa.OUT}/{name}.jsonl","w");pp=[];tg=[]
for q in qa.Q:
    if only and q["id"] not in only: continue
    ids,u=qa.prompt(q)
    p=f"<|im_start|>system\n{qa.SYS}<|im_end|>\n<|im_start|>user\n{u}<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n"
    x=tk.encode(p);g=og.GeneratorParams(m);g.set_search_options(max_length=len(x)+400,do_sample=False)
    guided=True
    try: g.set_guidance("json_schema",json.dumps(qa.SCHEMA))
    except Exception as e: guided=False;print("no guidance",e)
    G=og.Generator(m,g);t0=time.time();G.append_tokens(x);G.generate_next_token();t1=time.time();n=1
    while not G.is_done(): G.generate_next_token();n+=1
    t2=time.time();r=tk.decode(G.get_sequence(0)[len(x):])
    k=re.search(r"\{.*\}",r,re.S)
    try: o=json.loads(k[0]);o["sources"][:0];o["found"];o["answer"]
    except Exception: o=None
    pp.append(len(x)/(t1-t0));tg.append((n-1)/max(t2-t1,1e-6))
    out.write(json.dumps(dict(id=q["id"],k=q["k"],ids=ids,raw=r,secs=round(t2-t0,2),timings=dict(prompt_n=len(x),prompt_per_second=pp[-1],predicted_n=n,predicted_per_second=tg[-1]),guided=guided,**qa.score(q,ids,o)),ensure_ascii=False)+"\n");out.flush();del G
pk=[l.split()[1] for l in open("/proc/self/status") if l.startswith("VmHWM")][0]
pp.sort();tg.sort();print(json.dumps(dict(name=name,load_s=load,VmHWM=int(pk),pp=pp[len(pp)//2],tg=tg[len(tg)//2])))
