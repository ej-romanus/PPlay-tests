import sys; sys.path.insert(0,'.')
from post import *; import foll2
from multiprocessing import get_context
A=np.arange(20,32); B=[1,6,10]
def task(a):
    n,q=a; torch.set_grad_enabled(False); torch.set_num_threads(1); k='h'; Y,C=masters(n,k,A); ref=truth(n,k,A)
    o,mb=enc(n,k,2160,'x265',q,threads=1); y,c=dec(o,2160,A); l=torch.round(fromlight(size(tolight(y,k),'k4',MO,S),k)); t=size(c,'c4',MO,S/2,csh(k))
    film_=n[:3].replace('lev','sol'); m=foll2.load(f'n/f_h_{film_}.pt'); hand=foll2.Foll2(light=0)
    st=[]
    def by(ma,ml,rate,keep=None):
        L,T=[],[]
        for i in range(len(l)):
            r=torch.tensor([float(rate)]); arg=(y[i:i+1,None],c[i:i+1],l[i:i+1,None],t[i:i+1],k,r)
            u=ma(*arg); v=ml(*arg) if ml is not None else None
            T.append(u[1]); L.append((v[0] if v is not None else l[i:i+1,None])[:,0])
        return torch.cat(L),torch.cat(T)
    s=lambda l,t:(lambda p:f'{film(p,ref,k):.4f} {still(p[B],ref[B],k):.4f}')(rgb(torch.round(l),torch.round(t),k))
    sh=m.shares(y[:1,None],c[:1],k,torch.tensor([float(mb)]))[3]
    q_=torch.tensor([.1,.5,.9])
    return '\t'.join([n,str(q),f'{mb:.0f}','today '+s(l,t),'hand '+s(*by(hand,None,mb)),'learned '+s(*by(m,m,mb)),'learned colour '+s(*by(m,None,mb)),'hand+learned light '+s(*by(hand,m,mb)),'light d1 '+str([round(float(v),2) for v in torch.quantile(sh[:,0].flatten(),q_)]),'d2 '+str([round(float(v),2) for v in torch.quantile(sh[:,1].flatten(),q_)])])
if __name__=='__main__':
    for n in ('spa1','lev1'): raw(n,'h',2160)
    with get_context('spawn').Pool(4) as pool:
        for r in pool.imap_unordered(task,[(n,q) for n in ('spa1','lev1') for q in (24,20,16)]): print(r,flush=True)
