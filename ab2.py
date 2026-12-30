# ab2.py: which of the learned shares brings the gain: more of light's detail (al), of its finest (be), or less of colour's own (ga)
import sys; from post import *; import foll2
from multiprocessing import get_context
A=np.arange(20,32); B=[1,6,10]
class Mix(foll2.Foll2):
    def __init__(s,parts): super().__init__(light=0); s.p=parts
    def shares(s,*a):
        o=[m.shares(*a) for m in s.p[0]]; return tuple(o[s.p[1][i]][i] for i in range(3))+(None,)
def task(a):
    n,q=a; torch.set_grad_enabled(False); torch.set_num_threads(1); k='h'; Y,C=masters(n,k,A); ref=truth(n,k,A)
    o,mb=enc(n,k,2160,'x265',q,threads=1); y,c=dec(o,2160,A); l=torch.round(fromlight(size(tolight(y,k),'k4',MO,S),k)); t=size(c,'c4',MO,S/2,csh(k)); raw_=rgb(l,torch.round(t),k)
    m=foll2.load(f'n/q_h_{n[:3]}.pt'); hand=foll2.Foll2(light=0); r=torch.tensor([float(mb)])
    def T(net): return torch.cat([net(y[i:i+1,None],c[i:i+1],l[i:i+1,None],t[i:i+1],k,r)[1] for i in range(len(l))])
    s=lambda t:(lambda p:f'{film(p,ref,k):.4f} {still(p[B],ref[B],k):.4f}')(rgb(l,torch.round(t),k))
    out=[n,str(q),f'{mb:.0f}','hand '+s(T(hand)),'learned '+s(T(m))]
    for name,w in (('al',(1,0,0)),('be',(0,1,0)),('ga',(0,0,1)),('al+be',(1,1,0))): out.append(name+' '+s(T(Mix(((hand,m),w)))))
    h_,l_=hand.shares(y[5:6,None],c[5:6],k,r),m.shares(y[5:6,None],c[5:6],k,r)
    for i,nm in enumerate(('al','be','ga')):
        u,v=h_[i].flatten(),l_[i].flatten(); w=u.abs()+1e-3; out.append(f'{nm}: |hand| {u.abs().mean():.3f} |learned| {v.abs().mean():.3f} slope {float((u*v).sum()/(u*u).sum()):.2f}')
    return '\t'.join(out)
if __name__=='__main__':
    J=[(n,q) for n,q in (('spa1',20),('mer1',16),('spa3',20),('spa1',24))]
    with get_context('spawn').Pool(2) as pool, open('out/ab2.txt','w') as f:
        for r in pool.imap_unordered(task,J): print(r,file=f,flush=True)
