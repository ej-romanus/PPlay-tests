from where import DATA, HERE
from hy2 import *
voc=[l.strip().split('=') for l in open(HERE+'/vocab.txt') if l.strip()]; keys=[k for k,_ in voc]
V=np.stack([np.max([A[:,tg.index(t)] for t in v.split(',')],axis=0) for _,v in voc],1)   # film x key relevance
# the ones that say most about a film: relevance over what is usual, thresholded
mu,sd=V.mean(0),V.std(0); Zt=(V-mu)/sd
def binary(maxn=12,rel=.55,z=.9):
    b=np.zeros_like(V); 
    for i in range(nI):
        c=np.where((V[i]>rel)&(Zt[i]>z))[0]; c=c[np.argsort(-Zt[i][c])][:maxn]; b[i,c]=1
    return b
def fit(Bn,H,lam=5.,w=None):
    X1=np.hstack([Bn,np.ones((len(Bn),1))]); W=X1 if w is None else X1*w[:,None]
    return np.linalg.solve(W.T@X1+lam*np.eye(X1.shape[1]),W.T@H)
def apply(Bn,M): return unit(np.hstack([Bn,np.ones((len(Bn),1))])@M)
if __name__=='__main__':
    H,_=hybrid(.9,.5,48); r=np.random.default_rng(5); tr=r.random(nI)<.8
    for mx in(6,9,12):
        b=binary(mx); M=fit(b[tr],H[tr]); P=apply(b,M); cs=(P*H).sum(1); print(mx,'mean tags',b.sum(1).mean(),'cos train',cs[tr].mean(),'test',cs[~tr].mean())
        h=P[S]; score(h@h.T,f'  from tags only (max {mx})'); m=np.where(tr,1,0)[:,None]; 
    print([ (keys[i],int(binary()[:,i].sum())) for i in range(len(keys))])
    nm={n:i for i,n in enumerate(name)}
    for s in ['Whiplash (2014)','Superbad (2007)','Hereditary (2018)','Moonlight']: 
        b=binary(12); print(s,[keys[k] for k in np.where(b[nm[s]])[0]])
