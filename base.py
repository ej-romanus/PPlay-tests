# base.py clip kind [4|2]: where every stream stands today. clip kind what codec q Mbit/s film still | only light wrong, only colour wrong (stills)
import sys; from j import *
import nets as t3; t3.ZERO=True
def net(n='s1'): d=torch.load(R+f'n/{n}.pt'); m=t3.make(d['o']); m.load_state_dict(d['w']); return m
A=np.arange(20,32); B=[1,6,10]
JOBS={'4':[('x265',q) for q in (12,16,20,24)],'2':[('x264',q) for q in (12,16,20)]+[('x265',q) for q in (16,20,24)]}
if __name__=='__main__':
    n,k=sys.argv[1:3]; Y,C=masters(n,k,A); ref=show4(Y,C,k,ten=False); nn=net()
    for res,js in JOBS.items():
        if len(sys.argv)>3 and res not in sys.argv[3]: continue
        for codec,q in js:
            if k=='h' and codec=='x264': continue
            o,mb=enc(n,k,2160 if res=='4' else 1080,codec,q); y,c=dec(o,2160 if res=='4' else 1080,A); p=show4(y,c,k) if res=='4' else show2(nn,y,c,k); more=''
            if res=='4': more=f"{still(show4(y[B],C[B],k),ref[B],k):.3f}\t{still(show4(Y[B],c[B],k),ref[B],k):.3f}"
            print(n,k,'4K' if res=='4' else '1080p',codec,q,f'{mb:.1f}',f'{film(p,ref,k):.3f}',f'{still(p[B],ref[B],k):.3f}',more,sep='\t',flush=True)
