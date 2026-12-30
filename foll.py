# foll.py name kind hold [k=v ...]: how much of light's detail colour gets, learned. The sums per block stay as the shader has them; only what is made of them is learned.
import sys,time,math,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
import j; from j import mat,KR,csh,S
from mend import size,unpq,pq,best,tile
torch.set_grad_enabled(True)
P5=[.4436,.1533,-.0426,.0522,-.0141,.0044]
def lpk():
    a,b,c,d,e,f=P5; K=torch.tensor([[f,e,c,e,f],[e,d,b,d,e],[c,b,a,b,c],[e,d,b,d,e],[f,e,c,e,f]]); K[2,2]+=1-K.sum(); return K[None,None]
LP=lpk()
def box(x,r): return F.avg_pool2d(F.pad(x,(r,)*4,mode='replicate'),2*r+1,1)
def tent(v,cell):
    H,W=v.shape[-2:]; v=F.avg_pool2d(F.pad(v,(0,(-W)%cell,0,(-H)%cell),mode='replicate'),cell); T=torch.tensor([.25,.5,.25]); T=T[:,None]*T; b,c,h,w=v.shape; return F.conv2d(F.pad(v.reshape(b*c,1,h,w),(1,)*4,mode='replicate'),T[None,None]).reshape(b,c,h,w)
class Foll(nn.Module):
    def __init__(s,f=24,light=0,cell=8):
        super().__init__(); s.light,s.cell=light,cell; s.a=nn.Sequential(nn.Linear(14,f),nn.ReLU(),nn.Linear(f,f),nn.ReLU(),nn.Linear(f,5)); s.b=nn.Sequential(nn.Linear(9,f),nn.ReLU(),nn.Linear(f,f),nn.ReLU(),nn.Linear(f,3)) if light else None
        for m in (s.a,s.b):
            if m is not None: nn.init.zeros_(m[-1].weight); nn.init.zeros_(m[-1].bias)
    def forward(s,L,t):   # L [B 1 H W], t [B 2 H W], numbers of ten bits
        H,W=L.shape[-2:]; M=lambda v:tent(v,s.cell); up=lambda v:F.interpolate(v,scale_factor=s.cell,mode='bilinear',align_corners=False)[...,:H,:W]
        L_=L-512; t_=t-512; g=F.conv2d(F.pad(L_,(2,)*4,mode='replicate'),LP); g3=box(g,1); g9=box(g3,2); d1=L_-g; d2=g-g3; d3=g3-g9; t3=box(t_,1); t9=box(t3,2); h2=t_-t3; h3=t3-t9
        mg,mt=M(g),M(t_); var=(M(g*g)-mg*mg).clamp(min=0); cov=M(g*t_)-mg*mt; vt=(M(t_*t_)-mt*mt).clamp(min=0); a=(cov/(var+5)).clamp(-4,4)
        N,D,E=M(d2*h2),M(d2*d2),M(h2*h2); N3,D3,E3=M(d3*h3),M(d3*d3),M(h3*h3); V1=M(d1*d1); R2=(cov*cov/((var+5)*(vt+4))).clamp(0,1); r2=(N*N/((D+.5)*(E+.5))).clamp(0,1); r3=(N3*N3/((D3+.5)*(E3+.5))).clamp(0,1)
        soft=1-(a*N/(a*a*D+5)).clamp(0,1); soft3=1-(a*N3/(a*a*D3+5)).clamp(0,1); lg=lambda v:torch.log2(v+.25)/6; B,_,h,w=mg.shape; e=lambda v:v.expand(B,2,h,w)
        x=torch.stack([R2,r2,r3,soft,soft3,lg(e(var)),lg(vt),lg(e(D)),lg(E),lg(E3),lg(e(V1)),a.abs().clamp(max=2),e(mg)/512,R2.flip(1)],-1); o=s.a(x); a_=a*1
        al=a_*(1+soft+o[...,0]*2); be=a_*(1.5*soft+.5*R2+o[...,1]*2); de=a_*o[...,2]*2; ga=.5*R2+o[...,3]; ge=o[...,4]
        d=up(al)*d1+up(be)*d2+up(de)*d3-up(ga)*h2-up(ge)*h3; t=t+d.clamp(-60,60)
        if s.light:
            l3=box(L_,1); q1=L_-l3; q2=l3-box(l3,2); l9=box(L_,3); q3=(L_-l9).abs(); Q1,Q2=M(q1*q1),M(q2*q2); vl=(M(L_*L_)-M(L_)**2).clamp(min=0); y=torch.cat([lg(Q1),lg(Q2),lg(vl),M(L_)/512,lg(M(q1*q2).abs()),torch.sign(M(q1*q2))*lg(M(q1*q2).abs()),lg(vt.sum(1,keepdim=True)),M(q3)/64,lg(M(q3*q3))],1).permute(0,2,3,1); o=s.b(y).permute(0,3,1,2)
            L=L+(up(o[:,:1])*q1+up(o[:,1:2])*q2+up(o[:,2:3])*(l3-l9)).clamp(-40,40)
        return L,t
def load(p): d=torch.load(p,map_location='cpu'); o=d['o']; m=Foll(o['f'],o['light']); m.load_state_dict(d['w']); return m
def rgbof(L,t,k): kr,kb=KR[k]; y=(L[:,0]-64)/876; b,r=(t[:,0]-512)/896,(t[:,1]-512)/896; R=y+2*(1-kr)*r; B=y+2*(1-kb)*b; return torch.stack([R,(y-kr*R-kb*B)/(1-kr-kb),B],1).clamp(1e-4,1)
def main():
    name,kind,hold=sys.argv[1:4]; o=dict(f=24,light=0,mins=40.,b=9,p=256,lr=2e-3,seed=1,data='',plain=3.)
    for a in sys.argv[4:]: q,v=a.split('=',1); o[q]=type(o[q])(v)
    k='h' if kind=='h' else 's'; torch.manual_seed(o['seed']); rng=np.random.default_rng(o['seed']); A=np.load(o['data'],mmap_mode='r'); TT=np.load(o['data'][:-4]+'_t.npy',mmap_mode='r'); fl=np.load(o['data'][:-4]+'_f.npy'); W,H=1536,1024
    w=np.array([1/np.sum(fl==f) for f in fl]); FILMS=['cosmos','meridian','nocturne','sol_levante','sparks']
    if hold in FILMS: w[fl==FILMS.index(hold)]=0
    w/=w.sum(); m=Foll(o['f'],o['light']); opt=torch.optim.Adam(m.parameters(),o['lr'],betas=(.9,.99)); E={k_:v.detach().clone() for k_,v in m.state_dict().items()}; met=j.meter(k); p=o['p']; mm=int(p/S/4)*4; t0=time.time(); n=0; s1=s2=0.; e=12; print(name,o,len(A),flush=True)
    while True:
        el=(time.time()-t0)/60/o['mins']
        if el>=1: break
        for g in opt.param_groups: g['lr']=o['lr']*min(1,(n+1)/100)*(.5+.5*math.cos(math.pi*el))+1e-6
        y,c,V=[],[],[]
        for _ in range(o['b']):
            i=rng.choice(len(A),p=w); f=rng.integers(4); q=rng.integers(1,5); yy,xx=int(rng.integers(0,(H-p)//8+1))*8,int(rng.integers(0,(W-p)//8+1))*8; a=A[i,q,f]; y.append(a[:W*H].reshape(H,W)[yy:yy+p,xx:xx+p].astype(np.float32)); c.append(a[W*H:].reshape(2,H//2,W//2)[:,yy//2:(yy+p)//2,xx//2:(xx+p)//2].astype(np.float32)); V.append(TT[i,f,yy:yy+p,xx:xx+p].astype(np.float32))
        with torch.no_grad():
            y=(torch.from_numpy(np.stack(y))[:,None]-64)/876; c=torch.from_numpy(np.stack(c)); v=torch.from_numpy(np.stack(V)).permute(0,3,1,2)/65535
            l=size(unpq(y) if k=='h' else y.clamp(min=0)**2,'k4',mm,S,(0.,0.)); L=torch.round((pq(l) if k=='h' else l.clamp(min=0)**.5)*876+64); t=size(c,'c4',mm,S/2,csh(k)); Q=best(v,mm) if k=='h' else (size(v**2,'k4',mm,S,(0.,0.)).clamp(min=0)**.5).clamp(1e-4,1); Q=tile(Q[...,e:-e,e:-e])
        P=tile(rgbof(*m(L,t),k)[...,e:-e,e:-e]); ey=met.loss(P,Q,dim_order='BCFHW').mean(); l1=(P-Q).abs().mean()
        opt.zero_grad(set_to_none=True); (ey+o['plain']*l1).backward(); gn=torch.nn.utils.clip_grad_norm_(m.parameters(),1.)
        if torch.isfinite(gn): opt.step()
        n+=1; s1+=float(ey); s2+=float(l1)
        with torch.no_grad():
            u=min(.995,n/(n+10))
            for k_,x in m.state_dict().items(): E[k_].lerp_(x,1-u)
        if n%50==0: print(n,f'{time.time()-t0:.0f}s eye {s1/50:.4f} plain {s2/50:.5f}',flush=True); s1=s2=0.; torch.save(dict(o=o,w=E),f'out/{name}.pt')
    torch.save(dict(o=o,w=E),f'out/{name}.pt'); print('done',n,flush=True)
if __name__=='__main__': main()
