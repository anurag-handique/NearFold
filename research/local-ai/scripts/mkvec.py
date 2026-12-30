# embeds the text from corpus.py; the first 100 become test searches
import os,json,time,numpy as np,embed,sys
S=json.load(open(os.environ["LAB"]+"/corpus.json"))[:6200]
s=embed.Server(os.environ["LLAMA_BIN"],"models/nomic-q8.gguf","mean");t=time.time();o=[]
for i in range(0,len(S),16):
    o.append(embed.post(s.port,["search_document: "+x for x in S[i:i+16]]))
    if time.time()-t>520: break
A=np.concatenate(o);print(A.shape,len(A)/(time.time()-t));s.close()
np.save(os.environ["LAB"]+"/queries.npy",A[:100]);np.save(os.environ["LAB"]+"/base.npy",A[100:])
