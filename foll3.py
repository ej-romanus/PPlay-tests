# foll3.py name kind hold [k=v ...]: as foll2.py, but only the shares in `only` are learned (a: more of light's detail, b: its finest, g: less of colour's own), the others stay as by hand. The network sees no brightness and no strength, only how things relate, so that it can't learn the films by heart; calm=... keeps it near the way by hand.
# foll2.py name kind hold [k=v ...]: colour follows light, learned. The sums come from the film's own dots as in PPFollower (blocks of 4 by 4 dots of colour), and a small network makes the shares of each block from them. It is told how large the file is.
import sys,time,math,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
import j; from j import KR,csh,S
from mend import size,unpq,pq,best,tile
from foll import rgbof
torch.set_grad_enabled(True)
A2,B2=.2307,-.0603; MID=1-2*(A2+B2)
def sep(x,t):  # t: middle, beside, two
    f=torch.tensor([t[2],t[1],t[0],t[1],t[2]]); c=x.shape[1]; x=F.conv2d(F.pad(x,(2,2,0,0),mode='replicate'),f[None,None,None].expand(c,1,1,5),groups=c); return F.conv2d(F.pad(x,(0,0,2,2),mode='replicate'),f[None,None,:,None].expand(c,1,5,1),groups=c)
NEAR=(MID,A2,B2); WIDE=((MID+2*A2)/3,(MID+A2+B2)/3,(A2+2*B2)/3)
def box(x): return F.avg_pool2d(F.pad(x,(1,)*4,mode='replicate'),3,1)
def halved(y,k):
    x=F.conv2d(F.pad(y,(1,1,0,0),mode='replicate'),torch.tensor([.25,.5,.25])[None,None,None],stride=(1,2)); f=torch.tensor([.25,.5,.25] if k=='h' else [0,.5,.5]); return F.conv2d(F.pad(x,(0,0,1,1),mode='replicate'),f[None,None,:,None],stride=(2,1))
Q=lambda v:F.avg_pool2d(v,2)
def fine(v): return v-F.interpolate(Q(v),scale_factor=2)
def tent(v): T=torch.tensor([.25,.5,.25]); T=T[:,None]*T; b,c,h,w=v.shape; return F.conv2d(F.pad(v.reshape(b*c,1,h,w),(1,)*4,mode='replicate'),T[None,None]).reshape(b,c,h,w)
_G={}
def at(v,k,full,out,step,n=4):
    b,c,h,w=v.shape; key=(k,full,out,step,h,w)
    if key not in _G:
        o=[]
        for f,m,s in ((full[0],out[0],0 if k=='h' else .5),(full[1],out[1],0)): lum=f/2-.5+(torch.arange(m)-(m/2-.5))*step; o.append(((lum-s)/2-(n-1)/2)/n)
        gy,gx=torch.meshgrid(o[0],o[1],indexing='ij'); _G[key]=torch.stack([(gx+.5)/w*2-1,(gy+.5)/h*2-1],-1)[None].float()
    return F.grid_sample(v,_G[key].expand(b,-1,-1,-1),mode='bilinear',padding_mode='border',align_corners=False)
lg=lambda v:torch.log2(v+.25)/6
class Foll2(nn.Module):
    def __init__(s,f=10,light=0,blind=0,only='b',top=1.):
        super().__init__(); s.light,s.blind,s.top=light,blind,top; s.only=torch.tensor([float(c in only) for c in 'abg']); s.a=nn.Sequential(nn.Linear(12,f),nn.ReLU(),nn.Linear(f,f),nn.ReLU(),nn.Linear(f,3)); s.b=nn.Sequential(nn.Linear(10,f),nn.ReLU(),nn.Linear(f,f),nn.ReLU(),nn.Linear(f,2)) if light else None
        for m in (s.a,s.b):
            if m is not None: nn.init.zeros_(m[-1].weight); nn.init.zeros_(m[-1].bias)
    def shares(s,y,c,k,rate):   # y [B 1 H W], c [B 2 H/2 W/2]: the film; rate [B]: Mbit/s as for all of a 4K picture at 24 a second
        h0,w0=c.shape[-2:]; pd=(0,(-w0)%4,0,(-h0)%4); q=F.pad(halved(y-512,k),pd,mode='replicate'); c=F.pad(c-512,pd,mode='replicate'); yp=F.pad(y,(0,2*pd[1],0,2*pd[3]),mode='replicate'); P=lambda v:F.avg_pool2d(v,4); fq,fc=fine(q),fine(c)
        m1,m2=P(q),P(c); v1=P(q*q)-m1*m1; cv=P(q*c)-m1*m2; v2=P(c*c)-m2*m2; D=P(fq*fq); N=P(fq*fc); E=P(fc*fc); V=F.avg_pool2d(fine(yp)**2,8)
        mg,mt=tent(m1),tent(m2); D,N,E,V=tent(D),tent(N),tent(E),tent(V); i1,i2,i3=tent(v1),tent(cv),tent(v2); var=(i1+tent(m1*m1)-mg*mg).clamp(min=0); cov=i2+tent(m1*m2)-mg*mt; vt=(i3+tent(m2*m2)-mt*mt).clamp(min=0)
        D3,N3,E3=(i1-D).clamp(min=0),i2-N,(i3-E).clamp(min=0); a=(cov/(var+5)).clamp(-4,4); R2=(cov*cov/((var+5)*(vt+4))).clamp(0,1); r2=(N*N/((D+.5)*(E+.5))).clamp(0,1); r3=(N3*N3/((D3+.5)*(E3+.5))).clamp(0,1)
        g0=1-(a*N/(a*a*D+3)).clamp(0,1); g3=1-(a*N3/(a*a*D3+3)).clamp(0,1); gone=g0*(5*R2).clamp(0,1); B,_,h,w=mg.shape; e=lambda v:v.expand(B,2,h,w); r=(torch.log2(rate/60)/3).clamp(-2,2)[:,None,None,None].expand(B,1,h,w)*(0 if s.blind else 1)
        x=torch.stack([R2,r2,r3,g0,g3,a.abs().clamp(max=2),R2.flip(1),r2.flip(1),lg(e(D))-lg(e(var)),lg(E)-lg(vt),lg(e(D3))-lg(e(var)),e(r)],-1); o=torch.tanh(s.a(x))*s.top*s.only.to(x.device); s.far=(o*o).mean()
        al=a*(1+gone+2*o[...,0]); be=a*(2.2*gone+.75*R2+2*o[...,1]); ga=.75*R2+o[...,2]; li=None
        if s.light: li=s.b(torch.cat([lg(D),lg(D3),lg(var),lg(V),mg/512,lg(E.sum(1,keepdim=True)),lg(E3.sum(1,keepdim=True)),lg(vt.sum(1,keepdim=True)),R2.amax(1,keepdim=True),r],1).permute(0,2,3,1)).permute(0,3,1,2)
        return al,be,ga,li
    def forward(s,y,c,L,t,k,rate):
        full,out=tuple(y.shape[-2:]),tuple(L.shape[-2:]); up=lambda v:at(v,k,full,out,S); al,be,ga,li=s.shares(y,c,k,rate); L_=L-512; g=sep(L_,NEAR); d1=L_-g; d2=g-sep(L_,WIDE); h2=t-box(t)
        t=t+(up(al)*d1+up(be)*d2-up(ga)*h2).clamp(-60,60)
        if li is not None: l=up(li); L=L+(l[:,:1]*d1+l[:,1:]*d2).clamp(-40,40)
        return L,t
def load(p): d=torch.load(p,map_location='cpu'); o=d['o']; m=Foll2(o['f'],o['light'],o['blind'],o['only'],o['top']); m.load_state_dict(d['w']); return m
def main():
    name,kind,hold=sys.argv[1:4]; o=dict(f=10,light=0,blind=0,only='b',top=1.,calm=.3,mins=8.,b=9,p=256,lr=2e-3,seed=1,data='',plain=3.,jit=.6)
    for a in sys.argv[4:]: q,v=a.split('=',1); o[q]=type(o[q])(v)
    k='h' if kind=='h' else 's'; torch.manual_seed(o['seed']); rng=np.random.default_rng(o['seed']); A=np.load(o['data'],mmap_mode='r'); TT=np.load(o['data'][:-4]+'_t.npy',mmap_mode='r'); fl=np.load(o['data'][:-4]+'_f.npy'); RA=np.load(o['data'][:-4]+'_r.npy'); W,H=1536,1024
    w=np.array([1/np.sum(fl==f) for f in fl]); FILMS=['cosmos','meridian','nocturne','sol_levante','sparks']
    if hold in FILMS: w[fl==FILMS.index(hold)]=0
    w/=w.sum(); m=Foll2(o['f'],o['light'],o['blind'],o['only'],o['top']); opt=torch.optim.Adam(m.parameters(),o['lr'],betas=(.9,.99)); E={k_:v.detach().clone() for k_,v in m.state_dict().items()}; met=j.meter(k); p=o['p']; mm=int(p/S/4)*4; t0=time.time(); n=0; s1=s2=s0=0.; e=12; print(name,o,len(A),flush=True)
    while True:
        el=(time.time()-t0)/60/o['mins']
        if el>=1: break
        for g in opt.param_groups: g['lr']=o['lr']*min(1,(n+1)/100)*(.5+.5*math.cos(math.pi*el))+1e-6
        y,c,V,r=[],[],[],[]
        for _ in range(o['b']):
            i=rng.choice(len(A),p=w); f=rng.integers(4); q=rng.integers(1,5); yy,xx=int(rng.integers(0,(H-p)//8+1))*8,int(rng.integers(0,(W-p)//8+1))*8; a=A[i,q,f]; y.append(a[:W*H].reshape(H,W)[yy:yy+p,xx:xx+p].astype(np.float32)); c.append(a[W*H:].reshape(2,H//2,W//2)[:,yy//2:(yy+p)//2,xx//2:(xx+p)//2].astype(np.float32)); V.append(TT[i,f,yy:yy+p,xx:xx+p].astype(np.float32)); r.append(RA[i,q]*2**(o['jit']*rng.standard_normal()))
        with torch.no_grad():
            Y=torch.from_numpy(np.stack(y))[:,None]; y=(Y-64)/876; c=torch.from_numpy(np.stack(c)); v=torch.from_numpy(np.stack(V)).permute(0,3,1,2)/65535; r=torch.tensor(r,dtype=torch.float32)
            l=size(unpq(y) if k=='h' else y.clamp(min=0)**2,'k4',mm,S,(0.,0.)); L=torch.round((pq(l) if k=='h' else l.clamp(min=0)**.5)*876+64); t=size(c,'c4',mm,S/2,csh(k)); T=best(v,mm) if k=='h' else (size(v**2,'k4',mm,S,(0.,0.)).clamp(min=0)**.5).clamp(1e-4,1); T=tile(T[...,e:-e,e:-e])
            if n%50==0: Z=tile(rgbof(L,t,k)[...,e:-e,e:-e]); s0=float(met.loss(Z,T,dim_order='BCFHW').mean())
        P=tile(rgbof(*m(Y,c,L,t,k,r),k)[...,e:-e,e:-e]); ey=met.loss(P,T,dim_order='BCFHW').mean(); l1=(P-T).abs().mean()
        opt.zero_grad(set_to_none=True); (ey+o['plain']*l1+o['calm']*m.far).backward(); gn=torch.nn.utils.clip_grad_norm_(m.parameters(),1.)
        if torch.isfinite(gn): opt.step()
        n+=1; s1+=float(ey); s2+=float(l1)
        with torch.no_grad():
            u=min(.995,n/(n+10))
            for k_,x in m.state_dict().items(): E[k_].lerp_(x,1-u)
        if n%50==0: print(n,f'{time.time()-t0:.0f}s eye {s1/50:.4f} plain {s2/50:.5f}',flush=True); s1=s2=0.; torch.save(dict(o=o,w=E),f'out/{name}.pt')
    torch.save(dict(o=o,w=E),f'out/{name}.pt'); print('done',n,flush=True)
if __name__=='__main__': main()
