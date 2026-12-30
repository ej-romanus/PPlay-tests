# w1.py clip kind: what streams have left, moving and still, light and colour, from 30 and 45 cm; and two files of the same film together
import sys; from base import *; from multiprocessing import get_context
n,k=sys.argv[1:3]
def task(a):
    global Y,C,ref,nn
    try: ref
    except NameError: Y,C=masters(n,k,A); ref=show4(Y,C,k,ten=False); nn=net()
    if a[0]=='mix':
        _,q=a; f=[enc(n,k,2160,'x265',q,threads=1),enc(n,k,2160,'x265',q,'aq-mode=1:bframes=3:keyint=30:no-sao=1:psy-rd=1',threads=1),enc(n,k,2160,'av1',{16:22,20:28}[q],threads=1)]; D_=[dec(o,2160,A) for o,_ in f]; r=[]
        for nm,ix in (('A',[0]),('B',[1]),('AV1',[2]),('A+B',[0,1]),('A+AV1',[0,2]),('A+B+AV1',[0,1,2])):
            y=sum(D_[i][0] for i in ix)/len(ix); c=sum(D_[i][1] for i in ix)/len(ix); p=show4(y,c,k); r.append((n,k,'mix',nm,q,f'{sum(f[i][1] for i in ix):.1f}',f'{film(p,ref,k):.4f}',f'{still(p[B],ref[B],k):.4f}'))
        return r
    res,codec,q=a; o,mb=enc(n,k,res,codec,q,threads=1); y,c=dec(o,res,A); p=show4(y,c,k) if res==2160 else show2(nn,y,c,k); m=[f'{film(p,ref,k):.4f}',f'{still(p[B],ref[B],k):.4f}',f'{film(p,ref,k,45):.4f}']
    if res==2160: m+=[f'{still(show4(y[B],C[B],k),ref[B],k):.4f}',f'{still(show4(Y[B],c[B],k),ref[B],k):.4f}']; m+=[f'{float((y-Y).std()):.2f}',f'{float((c-C).std()):.2f}']
    return [(n,k,'4K' if res==2160 else '1080p',codec,q,f'{mb:.1f}',*m)]
if __name__=='__main__':
    raw(n,k,2160); raw(n,k,1080); J=[(2160,'x265',q) for q in (10,13,16,19,22,25)]+[(1080,'x265',q) for q in (13,16,19,22)]+([(1080,'x264',q) for q in (10,13,16,19,22)] if k=='s' else [])+[('mix',16),('mix',20)]
    with get_context('spawn').Pool(4) as p, open(f'out/w1_{n}_{k}.txt','w') as f:
        for r in p.imap_unordered(task,J):
            for l in r: print(*l,sep='\t',file=f,flush=True); print(*l,sep='\t',flush=True)
