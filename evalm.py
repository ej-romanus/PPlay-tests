# evalm.py net kind clip[,clip] [q,q]: streams before and after the network, on films it has never seen
import sys; import j; from j import *; import mend
from multiprocessing import get_context
A=np.arange(20,32); B=[1,6,10]
def task(a):
    n,k,codec,q,p=a; import torch; torch.set_grad_enabled(False); Y,C=masters(n,k,A); ref=truth(n,k,A); o,mb=enc(n,k,2160,codec,q,threads=1); y,c=dec(o,2160,A); m=mend.load(p); m.eval(); L,K=mend.apply(m,y,c); r=[]
    Z=torch.zeros_like(K) if m.up else c
    for nm,(a_,b_) in {'as it is':(y,Z),'mended':(L,K),'light':(L,Z),'colour':(y,K)}.items():
        if nm in ('light','colour') and q!=16: continue
        s=show3(a_,c,b_,k) if m.up else show4(a_,b_,k); r.append(f'{nm} {film(s,ref,k):.4f} {still(s[B],ref[B],k):.4f}')
    e=lambda a_,b_,t,u:f'{float(((t-u)**2).mean()/((a_-u)**2).mean()):.3f}'
    return '\t'.join([os.path.basename(p)[:-3],n,k,codec,str(q),f'{mb:.1f}',*r,'error of light left',e(y,0,L,Y)])
if __name__=='__main__':
    p,k,cl=sys.argv[1:4]; qs=[int(v) for v in (sys.argv[4] if len(sys.argv)>4 else '13,16,20,24').split(',')]; J=[(n,k,'x265',q,p) for n in cl.split(',') for q in qs]
    for n in cl.split(','): raw(n,k,2160)
    with get_context('spawn').Pool(int(os.environ.get('P','4'))) as pool, open(f'out/ev_{os.path.basename(p)[:-3]}.txt','a') as f:
        for r in pool.imap_unordered(task,J): print(r,file=f,flush=True); print(r,flush=True)
