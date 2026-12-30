from where import DATA, HERE
from ev import *
A=np.load(DATA+'/w/genome.npy').astype(np.float32); E=np.load(DATA+'/w/E0.4.npy').astype(np.float32); d=np.load(DATA+'/w/d.npy')
unit=lambda E:E/np.maximum(1e-9,np.linalg.norm(E,axis=1,keepdims=True))
yr=np.array([int((re.findall(r'\((\d{4})',s) or ['2000'])[-1]) for s in name])
# taste-free tags out: praise, awards, directors
bad=set(l for l in open(HERE+'/badtags.txt').read().split(';')) if os.path.exists(HERE+'/badtags.txt') else set()
tg=[l.split(',',1)[1].strip().strip('"') for l in open(DATA+'/ml/ml-latest/genome-tags.csv').read().splitlines()[1:]]
keep=np.array([t not in bad for t in tg]); print('tags',keep.sum())
B=A[:,keep]; B=(B-B.mean(0)); 
Uu,s,Vt=np.linalg.svd(B[np.random.default_rng(0).choice(nI,5000,False)],full_matrices=False); C=unit(B@Vt[:96].T)
def debias(E,p,h=2):
    U=unit(E); o=U.copy()
    for y in np.unique(yr):
        w=np.exp(-((yr-y)/h)**2/2); m=(U*w[:,None]).sum(0)/w.sum(); o[yr==y]-=p*m
    return unit(o)
tu=np.where(test)[0]; XS=X[tu][:,S].tocsr(); DS=D[tu][:,S].tocsr(); ys=yr[S]; pq=((mn*cnt+3.3*200)/(cnt+200))[S]
GC=unit(B)[S]; GC=GC@GC.T
r=np.random.default_rng(3); cases=[]
for u in range(XS.shape[0]):
    li=XS.indices[XS.indptr[u]:XS.indptr[u+1]]; di=DS.indices[DS.indptr[u]:DS.indptr[u+1]]
    if len(li)>=15: cases.append((r.permutation(li),di))
cases=cases[:4000]
def score(sim,label):
    out=[]
    for ks in(1,10):
        rec=[];far=[];auc=[];gc=[]
        for li,di in cases:
            sd=li[:ks]; rest=li[ks:]; s=sim[sd].sum(0); s=s.copy(); s[sd]=-1e9
            top=np.argpartition(-s,20)[:20]; rs=np.zeros(len(S),bool); rs[rest]=True
            rec.append(rs[top].sum()/min(20,len(rest)))
            if ks==1:
                f=np.abs(ys-ys[sd[0]])>3; s2=np.where(f,s,-1e9); t2=np.argpartition(-s2,20)[:20]; k=(rs&f).sum()
                if k>5: far.append(rs[t2].sum()/min(20,k))
            gc.append(GC[sd][:,top].mean())
            if len(di)>=3: a,b=s[rest],s[di]; auc.append((a[:,None]>b[None]).mean())
        out.append(f'k{ks}: rec {np.mean(rec):.3f}'+(f' far {np.mean(far):.3f}' if far else '')+f' auc {np.mean(auc):.3f} sense {np.mean(gc):.3f}')
    print(f'{label:30s}','  '.join(out),flush=True)
if __name__=='__main__':
    O=np.load(DATA+'/w/old.npy'); score(O,'today'); score(np.tile(np.log(d[S]),(len(S),1)),'popular'); score(np.tile(pq,(len(S),1)),'quality')
    c=C[S]@C[S].T; score(c,'genome')
    for p in(0,.5,.8,1):
        e=debias(E,p)[S]; e=e@e.T; score(e,f'cf debias {p}')
        for w in(.35,.5,.65): score((1-w)*e+w*c,f'   + genome {w}')
