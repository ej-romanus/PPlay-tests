from where import DATA, HERE
from hy3 import *
h,_=hybrid(.9,.5,48); V52=unit(np.hstack([h,.35*F])); V52=np.round(V52*127/np.abs(V52).max()); V52=unit(V52)[S]
s=(V52@V52.T); z=lambda v:(v-v.mean())/v.std(); q=z(pq); pop=z(np.log(d[S]+20))
cs=[c for c in cases if len(c[0])>=45][:2500]; print(len(cs))
print('off-diagonal sim mean/sd',s[np.triu_indices(len(S),1)].mean(),s[np.triu_indices(len(S),1)].std())
def ev2(fn,label,ks=(3,10,30)):
    o=[]
    for k in ks:
        rec=[];auc=[];dd=[]
        for li,di in cs:
            sd=li[:k]; rest=li[k:]; dn=di[:len(di)//2]; dt=di[len(di)//2:]
            x=fn(sd,dn).copy(); x[sd]=-1e9; x[dn]=-1e9
            top=np.argpartition(-x,20)[:20]; rs=np.zeros(len(S),bool); rs[rest]=True; ds=np.zeros(len(S),bool); ds[dt]=True
            rec.append(rs[top].mean()); dd.append(ds[top].mean())
            if len(dt)>=3: a,b=x[rest],x[dt]; auc.append((a[:,None]>b[None]).mean())
        o.append(f'k{k} liked {np.mean(rec):.3f} disliked {np.mean(dd):.3f} auc {np.mean(auc):.3f}')
    print(f'{label:34s}','  '.join(o),flush=True)
def mk(a=0.,top=3,qa=.08,pb=.03,neg=0.):
    def f(sd,dn):
        m=s[sd]; x=m.mean(0)
        if a: t=np.sort(m,0)[-min(top,len(sd)):].mean(0); x=(1-a)*x+a*t
        if neg and len(dn): x=x-neg*np.sort(s[dn],0)[-min(3,len(dn)):].mean(0)
        return x+qa*q+pb*pop
    return f
if __name__=='__main__':
    ev2(mk(),'mean q.08 p.03')
    for a in(.25,.5,.75): ev2(mk(a),f'mix with top3 {a}')
    ev2(mk(.5,1),'mix top1 .5')
    for n in(.1,.2,.4): ev2(mk(.25,neg=n),f'top3 .25 minus dislikes {n}')
    for qa,pb in((.04,.03),(.12,.03),(.08,.06),(.12,.06)): ev2(mk(.25,qa=qa,pb=pb),f'top3 .25 q{qa} p{pb}')
