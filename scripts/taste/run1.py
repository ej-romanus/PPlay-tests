from where import DATA, HERE
from ev import *
import scipy.linalg as sl
G=gram(); d=np.diag(G).copy()
# ---- old order
W={"Drama":0.45,"Comedy":0.7,"Action":0.75,"Adventure":0.75,"Thriller":0.8}; AP={"Animation","Documentary"}
CW=set("about after against also back been before between during find first from have into life must only over that their them they thi through time what when where which while will with woman world year young story take than more down each other".split())
def words(x):
    t=((x.get('description')or'')[:200]+' '+x['name']).lower(); o=set()
    for w in re.split(r'[^a-z\u00c0-\u024f]+',t):
        if len(w)>3:
            w=w[:-1] if w[-1]=='s' else w
            if w not in CW:o.add(w)
    return o
M=[T[tt[i]] for i in S]; n=len(S)
g=[set(x['gs']) for x in M]; ww=[words(x) for x in M]; mk=[set((x.get('director')or[])+(x.get('writer')or[])) for x in M]; ca=[set(x.get('cast')or[]) for x in M]
yr=[int((x.get('releaseInfo')or'0')[:4] or 0) for x in M]; ct=[(x.get('country')or'').split(',')[0].strip() for x in M]; rt=np.array([float(x.get('imdbRating')or 5.5) for x in M])
def gw(a): return sum(W.get(y,1) for y in a)
def old(a):
    s=np.full(n,-1.0); uses={}
    for w in ww[a]: uses[w]=sum(w in o for o in ww)
    for b in range(n):
        if a==b: continue
        q=gw(g[a]&g[b])/math.sqrt(gw(g[a])*gw(g[b])) if g[b] and g[a] else 0
        if g[a]&AP!=g[b]&AP:q*=.6
        if q<.5: continue
        v=q+min(.25,.15*len(mk[a]&mk[b])+.06*len(ca[a]&ca[b]))+min(.25,.022*sum(math.log(n/uses[w]) for w in ww[a]&ww[b]))
        v+=.08*max(0,1-abs(yr[a]-yr[b])/25)+(.1 if ct[a] and ct[a]!='United States' and ct[a]==ct[b] else 0)+.1*min(1,max(0,(rt[b]-5)/3.5))
        s[b]=v
    return s
p=DATA+'/w/old.npy'
if os.path.exists(p): O=np.load(p)
else:
    O=np.stack([old(a) for a in range(n)]).astype(np.float32); np.save(p,O)
print('old',time.time()-t0)
# ---- embeddings from the normalised gram
def emb(alpha,dim,shift=0.0):
    s=(d+shift)**-alpha; N=(G*s).T*s
    w,V=sl.eigh(N,subset_by_index=[nI-dim,nI-1]); w=w[::-1];V=V[:,::-1]
    return V*np.sqrt(np.maximum(w,0))
def ease(lam):
    P=np.linalg.inv(G+lam*np.eye(nI,dtype=np.float32)); B=-P/np.diag(P); np.fill_diagonal(B,0); return B
def unit(E): return E/np.maximum(1e-9,np.linalg.norm(E,axis=1,keepdims=True))
np.save(DATA+'/w/d.npy',d)
pos={i:k for k,i in enumerate(S)}
# ---- test pairs
tu=np.where(test)[0]; rng=np.random.default_rng(2)
XS=X[tu][:,S].tocsr(); DS=D[tu][:,S].tocsr()
def metrics(sim,label,kseed=1,k=20,agg=None):
    rec=[];nd=[];lk=0;ds=0;cov=set()
    r=np.random.default_rng(3); disc=1/np.log2(np.arange(k)+2)
    for u in range(XS.shape[0]):
        li=XS.indices[XS.indptr[u]:XS.indptr[u+1]]
        if len(li)<kseed+5: continue
        seeds=r.choice(li,kseed,replace=False); rest=set(li)-set(seeds)
        s=sim[seeds].sum(0).copy() if agg is None else agg(seeds); s[seeds]=-1e9
        top=np.argpartition(-s,k)[:k]; top=top[np.argsort(-s[top])]
        hit=np.array([t in rest for t in top]); rec.append(hit.sum()/min(k,len(rest))); nd.append((hit*disc).sum()/disc[:min(k,len(rest))].sum())
        di=set(DS.indices[DS.indptr[u]:DS.indptr[u+1]]); lk+=hit.sum(); ds+=sum(t in di for t in top); cov.update(top)
    print(f'{label:34s} seeds {kseed:2d} recall {np.mean(rec):.3f} ndcg {np.mean(nd):.3f} liked:disliked {lk/max(1,ds):.2f} covers {len(cov)} avg-imdb {rt[list(cov)].mean():.2f}')
if __name__=='__main__':
    for ks in (1,10):
        metrics(O,'today',ks)
        pop=np.tile(np.log(d[S]),(n,1)); metrics(pop,'popularity only',ks)
    for a in (.3,.4,.5):
        E=emb(a,64); np.save(DATA+f'/w/E{a}.npy',E); s=unit(E)[S]; q=s@s.T
        for ks in (1,10): metrics(q,f'emb a={a} 64 cosine',ks)
        q=E[S]@E[S].T
        for ks in (1,10): metrics(q,f'emb a={a} 64 dot',ks)
    print(time.time()-t0)
