from where import DATA, HERE
from hy import *
def hybrid(p,w,dim):
    e=debias(E,p); K=np.hstack([e*np.sqrt(1-w),C*np.sqrt(w)]); K-=K.mean(0)*0.0
    Vt=np.linalg.svd(K[np.random.default_rng(0).choice(nI,6000,False)],full_matrices=False)[2]; return unit(K@Vt[:dim].T), np.std(K)
if __name__=='__main__':
    pop=np.log(d[S]+20); pop=(pop-pop.mean())/pop.std(); q=(pq-pq.mean())/pq.std()
    H=None
    for dim in(32,48,64):
        h,_=hybrid(.9,.5,dim); h=np.round(h*127/np.abs(h).max())/127; h=unit(h)[S]; s=h@h.T; score(s,f'hybrid {dim} int8')
        if dim==48:H=s
    for a in(.03,.06,.1):
        for b in(0,.03,.06,.1): score(H+a*q+b*pop,f'48 quality {a} pop {b}')
