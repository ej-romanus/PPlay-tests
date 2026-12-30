# evalf.py net kind clips [q,q]: today, the step by hand, and the learned one, on films it has never seen. kind x: ordinary films with all their colour
import sys; from post import *; import foll
from multiprocessing import get_context
A=np.arange(20,32); B=[1,6,10]
def task(a):
    n,kind,q,p=a; torch.set_grad_enabled(False); k='h' if kind=='h' else 's'; n_=n+('x' if kind=='x' else ''); Y,C=masters(n_,k,A)
    if kind=='x': v=torch.from_numpy(np.load(R+f'm/{n_}_t.npy',mmap_mode='r')[A].astype(np.float32))/65535; ref=(size(v.permute(0,3,1,2)**2,'k4',MO,S).clamp(min=0)**.5).permute(0,2,3,1).clamp(0,1)
    else: ref=truth(n,k,A)
    o,mb=enc(n_,k,2160,'x265',q,threads=1); y,c=dec(o,2160,A); l=torch.round(fromlight(size(tolight(y,k),'k4',MO,S),k)); t=size(c,'c4',MO,S/2,csh(k)); m=foll.load(p); L,T_=[],[]
    for i in range(len(l)): u,w=m(l[i:i+1,None],t[i:i+1]); L.append(u[:,0]); T_.append(w)
    s=lambda l,t:(lambda p:f'{film(p,ref,k):.4f} {still(p[B],ref[B],k):.4f}')(rgb(torch.round(l),torch.round(t),k))
    return '\t'.join([os.path.basename(p)[:-3],n_,k,str(q),f'{mb:.0f}',f'today {s(l,t)}',f'by hand {s(l,cells2(l[:,None],t,e2=10.,r0=.25))}',f'learned {s(torch.cat(L),torch.cat(T_))}'])
if __name__=='__main__':
    p,k,cl=sys.argv[1:4]; qs=[int(v) for v in (sys.argv[4] if len(sys.argv)>4 else '12,16,20,24').split(',')]
    for n in cl.split(','): raw(n+('x' if k=='x' else ''),'h' if k=='h' else 's',2160)
    with get_context('spawn').Pool(int(os.environ.get('P','4'))) as pool, open(f'out/ev_{os.path.basename(p)[:-3]}.txt','a') as f:
        for r in pool.imap_unordered(task,[(n,k,q,p) for n in cl.split(',') for q in qs]): print(r,file=f,flush=True); print(r,flush=True)
