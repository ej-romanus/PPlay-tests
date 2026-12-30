from where import DATA, HERE
from prof import *
cs2=cs[:600]; Q=35+(pq-3)*50
wy=ys
def picks(x,sd,dn,n=24,var=.2,thr=.55,floor=48,jit=0,rng=np.random.default_rng(1)):
    x=x.copy(); x[sd]=-9; x[dn]=-9; x[Q<floor]=-9
    if jit: x=x+rng.random(len(x))*jit
    left=list(np.argsort(-x)[:n*5]); out=[]; cl=np.zeros(len(S))
    if not var: return left[:n]
    while len(out)<n:
        k=max(left,key=lambda i:x[i]-var*max(0,cl[i]-thr)); left.remove(k); out.append(k); cl=np.maximum(cl,s[k])
    return out
def run(label,f,**kw):
    L=[];Dd=[];V=[]
    for li,di in cs2:
        sd=li[:10]; dn=di[:len(di)//2]; dt=set(di[len(di)//2:]); rest=set(li[10:]); t=picks(f(sd,dn),sd,dn,**kw)
        L.append(np.mean([i in rest for i in t])); Dd.append(np.mean([i in dt for i in t])); V.append(1-s[np.ix_(t,t)][np.triu_indices(len(t),1)].mean())
    print(f'{label:32s} liked {np.mean(L):.3f} disliked {np.mean(Dd):.4f} variety {np.mean(V):.3f}',flush=True)
b=mk(.25,neg=.2)
run('all',b); run('+daily chance .05',b,jit=.05); run('no variety',b,var=0); run('variety .4',b,var=.4); run('no floor',b,floor=0); run('floor 55',b,floor=55); run('floor 62',b,floor=62)
run('no dislikes',mk(.25)); run('no closest',mk(0,neg=.2)); run('no quality',mk(.25,neg=.2,qa=0)); run('no fame',mk(.25,neg=.2,pb=0))
rc=.05*np.maximum(0,1-(2023-wy)/12); run('newer first',lambda a,c:b(a,c)+rc)
