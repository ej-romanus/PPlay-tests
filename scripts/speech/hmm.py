from app import *
EPS=2e-5; KAP=.01
def lines_at(lines,r):
    a=np.round(np.array([l[0] for l in lines])*r*25).astype(int); b=np.round(np.array([l[1] for l in lines])*r*25).astype(int); o=[]; end=-10**9; seen=set()
    for s,t in sorted(set(zip(a.tolist(),b.tolist()))):
        if t<=s: continue
        o.append((s,t,min(t,max(s,end)))); end=max(end,t)
    return o
D=np.arange(-S,S+1)
def emit(tr,n,l,t0):
    C,B,E=tr; PAD=(len(B)-n)//2; a,b,c=(q-t0+PAD for q in l); L=len(B)
    return C[np.clip(b+D,0,L)]-C[np.clip(c+D,0,L)]+B[np.clip(a+D,0,L-1)]+E[np.clip(b+D,0,L-1)]
def follow(P,tr,n,ls,t0,eps=EPS,kap=KAP,keep=False):
    # ls: per rate the lines; -> likelihood that it belongs here at all, rate, delay at the end
    M=2*S+1; al=[]; null=P['n'][0]+P['n'][1]*np.sqrt(n/25)-np.log(M)+np.log(.3); path=[]
    for q,l in enumerate(ls):
        x=np.full(M,PRI[q])
        for i in l:
            if i[1]+S<=t0 or i[0]-S>=t0+n: continue
            m=x.max(); p=np.exp(x-m); s=p.sum(); p=(1-eps-2*kap)*p+eps*s/M; p[1:]+=kap*np.exp(x[:-1]-m); p[:-1]+=kap*np.exp(x[1:]-m)
            x=np.log(p+1e-300)+m+emit(tr,n,i,t0)
            if keep: path.append((i,x-x.max()))
        al.append(x)
    a=np.array(al); m=max(a.max(),null); z=np.log(np.exp(a-m).sum()+np.exp(null-m))+m; q,k=np.unravel_index(a.argmax(),a.shape)
    return np.exp(a[q,max(0,k-10):k+11]-z).sum(),q,(k-S)/25
