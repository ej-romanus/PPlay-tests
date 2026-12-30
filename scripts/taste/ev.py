from where import DATA, HERE
import numpy as np, scipy.sparse as sp, json, gzip, time, polars as pl, math, re, os, sys

t0=time.time()
Z=np.load(DATA+'/w/m.npz'); ids=Z['ids']; uid,iid=Z['uid'],Z['iid']; nI=len(ids); nU=uid.max()+1
F=pl.read_parquet(DATA+'/w/films.parquet').filter(pl.col('movieId').is_in(ids.tolist())); 
order={m:i for i,m in enumerate(F['movieId'].to_list())}; perm=[order[m] for m in ids]
tt=['tt'+F['imdbId'][int(p)] for p in perm]; name=[F['title'][int(p)] for p in perm]; cnt=np.array([F['n'][int(p)] for p in perm]); mn=np.array([F['mean'][int(p)] for p in perm])
L=json.load(gzip.open(DATA+'/raw/cinemeta.json.gz')); T={}
for k,v in L.items():
    for x in v:
        a=T.setdefault(x['id'],dict(x)); g=k.split('|')[2]
        a.setdefault('gs',list(x.get('genres') or [])); 
        if g not in('None',) and not g.isdigit() and g not in a['gs']: a['gs'].append(g)
rng=np.random.default_rng(1); test=np.zeros(nU,bool); test[rng.choice(nU,12000,replace=False)]=True
X=sp.csr_matrix((Z['like'],(uid,iid)),shape=(nU,nI)); X.eliminate_zeros(); D=sp.csr_matrix((Z['dis'],(uid,iid)),shape=(nU,nI)); D.eliminate_zeros()
S=np.array([i for i in range(nI) if tt[i] in T and T[tt[i]]['type']=='movie']); inS=np.zeros(nI,bool); inS[S]=True
def gram():
    p=DATA+'/w/G.npy'
    if os.path.exists(p): return np.load(p)
    A=X[~test]; G=(A.T@A).toarray().astype(np.float32); np.save(p,G); return G
if __name__=='__main__':
    G=gram(); print(nU,nI,'in lists',len(S),time.time()-t0)
