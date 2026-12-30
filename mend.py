# mend.py name kind hold [k=v ...]: a network that mends a 4K stream before PPlay sizes it: light folded by 4 and colour by 2 on one grid of 960 x 540, both come back corrected.
import sys,os,time,math,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
import j; from j import mat,KR,csh,S
torch.set_grad_enabled(True)
class Mend(nn.Module):
    def __init__(s,f=48,l=5,k=4,only='',g=4.,res=0,up=0,inv=0):
        super().__init__(); s.k,s.g,s.only,s.res,s.inv=k,g,only,res,inv; i=k*k+2*(k//2)**2; s.up=up; s.nl=k*k; s.c=nn.ModuleList([nn.Conv2d(i,f,3,padding=1)]+[nn.Conv2d(f,f,3,padding=1) for _ in range(l-2)]+[nn.Conv2d(f,3*k*k if up else i,3,padding=1)])
        for c in s.c: nn.init.kaiming_normal_(c.weight,nonlinearity='relu'); nn.init.zeros_(c.bias)
        with torch.no_grad(): s.c[-1].weight*=.02
    def first(s):   # what the first layer makes of colour doesn't depend on which colour it is, only on how it changes
        w=s.c[0].weight; n=s.nl; q=(s.k//2)**2; b,r=w[:,n:n+q],w[:,n+q:]; return torch.cat([w[:,:n],b-b.mean((1,2,3),keepdim=True),r-r.mean((1,2,3),keepdim=True)],1)
    def forward(s,y,c):   # y [B 1 H W] and c [B 2 H/2 W/2] about 0..1 and -.5...5
        k=s.k; q=F.pixel_unshuffle(c,k//2) if k>2 else c; x=a=torch.cat([F.pixel_unshuffle(y,k)-.5,q*s.g],1)
        for i,m in enumerate(s.c[:-1]):
            if s.inv and not i: z=F.relu(F.conv2d(x,s.first(),m.bias,padding=1))
            else: z=F.relu(m(x))
            x=z+x if s.res and i else z
        x=s.c[-1](x)*.1; L=F.pixel_shuffle(x[:,:s.nl],k)
        if s.up: return (y if s.only=='c' else y+L),(c,F.pixel_shuffle(x[:,s.nl:],k)/s.g)    # the film's own colour, and as many dots as light has to add to it
        K=F.pixel_shuffle(x[:,s.nl:],k//2) if k>2 else x[:,s.nl:]
        return (y if s.only=='c' else y+L),(c if s.only=='l' else c+K/s.g)
def work(m): return sum(c.weight.numel() for c in m.c)/m.k**2/1000
def unpq(v): p=v.clamp(min=1e-3)**(1/78.84375); return ((p-.8359375).clamp(min=1e-6)/(18.8515625-18.6875*p))**(1/.1593017578125)*1e4
def pq(l): p=(l.clamp(min=1e-4)/1e4)**.1593017578125; return ((.8359375+18.8515625*p)/(1+18.6875*p))**78.84375
def size(x,name,m,step,sh,hold=.5):
    for ax in (0,1):
        y=x.transpose(-1,-2) if ax==0 else x; M,lo=mat(name,y.shape[-2],m,step,sh[1-ax]); M=M.to(x.device); q=M@y
        if hold: v=y[...,lo.to(x.device),:]; q=(1-hold)*q+hold*torch.minimum(torch.maximum(q,v.amin(-2)),v.amax(-2))
        x=q.transpose(-1,-2) if ax==0 else q
    return x
def show(y,c,k,m):   # as PPlay sizes it -> R'G'B' [B 3 m m]
    l=unpq(y) if k=='h' else y.clamp(min=1e-5)**2; l=size(l[:,0],'k4',m,S,(0.,0.)); l=pq(l) if k=='h' else l.clamp(min=1e-6)**.5; more=None
    if isinstance(c,tuple): c,more=c
    t=size(c,'c4',m,S/2,csh(k)); t=t if more is None else t+size(more,'k4',m,S,(0.,0.),0); kr,kb=KR[k]; b,r=t[:,0]*876/876,t[:,1]; R=l+2*(1-kr)*r; B=l+2*(1-kb)*b; return torch.stack([R,(l-kr*R-kb*B)/(1-kr-kb),B],1).clamp(1e-4,1)
def best(v,m): return pq(size(unpq(v),'k4',m,S,(0.,0.))).clamp(1e-4,1)   # the master itself, all its colour sized as light
def tile(x): b,c,h,w=x.shape; n=int(b**.5); m=b//n; return x[:n*m].reshape(n,m,c,h,w).permute(2,0,3,1,4).reshape(1,c,1,n*h,m*w)
def apply(m,y,c):   # numbers of ten bits [T H W], [T 2 h w]
    L,K=[],[]
    with torch.no_grad():
        for i in range(len(y)): a,b=m((y[i:i+1,None]-64)/876,(c[i:i+1]-512)/896); L.append(a[:,0]); K.append(b[1] if m.up else b)
    return torch.cat(L)*876+64,torch.cat(K)*896+(0 if m.up else 512)
def load(p): d=torch.load(p,map_location='cpu'); o=d['o']; m=Mend(o['f'],o['l'],o['k'],o['only'],o['g'],o['res'],o.get('up',0),o.get('inv',0)); m.load_state_dict(d['w']); return m
def main():
    name,kind,hold=sys.argv[1:4]; o=dict(f=48,l=5,k=4,only='',g=4.,res=0,mins=60.,b=16,p=192,lr=1.5e-3,eye=1.,plain=1.,late=.3,seed=1,data='',start='',ema=.999,up=0,true=0,inv=0,slow=0.)
    for a in sys.argv[4:]: q,v=a.split('=',1); o[q]=type(o[q])(v)
    torch.manual_seed(o['seed']); rng=np.random.default_rng(o['seed']); dev='mps' if torch.backends.mps.is_available() else 'cpu'
    A=np.load(o['data'],mmap_mode='r'); fl=np.load(o['data'][:-4]+'_f.npy'); W,H=1536,1024; TT=np.load(o['data'][:-4]+'_t.npy',mmap_mode='r') if o['true'] else None; w=np.array([1/np.sum(fl==f) for f in fl]); FILMS=['cosmos','meridian','nocturne','sol_levante','sparks']
    if hold in FILMS: w[fl==FILMS.index(hold)]=0
    w/=w.sum()
    m=Mend(o['f'],o['l'],o['k'],o['only'],o['g'],o['res'],o.get('up',0),o['inv']); 
    if o['start']: m.load_state_dict(torch.load(o['start'],map_location='cpu')['w'])
    m=m.to(dev).to(memory_format=torch.channels_last); E={k:v.detach().clone() for k,v in m.state_dict().items()}; opt=torch.optim.Adam(m.parameters(),o['lr'],betas=(.9,.99)); print(name,o,f'{work(m):.1f} thousand sums a dot of light',len(A),dev,flush=True); met=j.meter(kind) if dev=='cpu' else None
    if dev!='cpu':
        import pycvvdp; met=pycvvdp.cvvdp(display_name=None,display_photometry=j.met(kind).display_photometry,display_geometry=j.met(kind).display_geometry,device=torch.device(dev))
    p=o['p']; mm=int(p/S/4)*4; t0=time.time(); n=0; sm=np.zeros(4); every=200
    def crop(a,y,x): L=a[:W*H].reshape(H,W)[y:y+p,x:x+p]; C=a[W*H:].reshape(2,H//2,W//2)[:,y//2:(y+p)//2,x//2:(x+p)//2]; return L.astype(np.float32),C.astype(np.float32)
    while True:
        el=(time.time()-t0)/60/o['mins']
        if el>=1: break
        for g in opt.param_groups: g['lr']=o['lr']*min(1,n/300)*(.5+.5*math.cos(math.pi*el))+1e-6
        y,c,Y,C,V=[],[],[],[],[]
        for _ in range(o['b']):
            i=rng.choice(len(A),p=w); f=rng.integers(4); q=rng.integers(1,5); yy,xx=int(rng.integers(0,(H-p)//8+1))*8,int(rng.integers(0,(W-p)//8+1))*8; a,b=crop(A[i,q,f],yy,xx); a2,b2=crop(A[i,0,f],yy,xx)
            if o['true']: V.append(TT[i,f,yy:yy+p,xx:xx+p].astype(np.float32))
            y.append(a); c.append(b); Y.append(a2); C.append(b2)
        g=lambda t,s_,of:((torch.from_numpy(np.stack(t))-of)/s_).to(dev); y,c,Y,C=g(y,876,64)[:,None],g(c,896,512),g(Y,876,64)[:,None],g(C,896,512); L,K=m(y,c); e=12
        ch=lambda d,s_:(torch.sqrt(d*d+s_*s_)-s_).mean(); a1=ch((L-Y)[...,e:-e,e:-e],1e-3); a2=ch((K-C)[...,e//2:-e//2,e//2:-e//2],5e-4) if not o['up'] else torch.zeros(()); P=show(L,K,kind,mm); V_=torch.from_numpy(np.stack(V)).to(dev).permute(0,3,1,2)/65535 if o['true'] else None
        if o['up'] and o['true']:   # colour with as many dots as light
            kr,kb=KR[kind]; ty=(V_*torch.tensor([kr,1-kr-kb,kb],device=V_.device)[:,None,None]).sum(1); full=torch.stack([(V_[:,2]-ty)/(2*(1-kb)),(V_[:,0]-ty)/(2*(1-kr))],1); base=size(c,'cat',p,.5,csh(kind)); a2=ch((base+K[1]-full)[...,e:-e,e:-e],5e-4)
        with torch.no_grad(): Q=best(V_,mm) if o['true'] else show(Y,C,kind,mm)
        b_=6
        l=o['plain']*(a1+3*a2+(P-Q)[...,b_:-b_,b_:-b_].abs().mean()+o['slow']*F.avg_pool2d((P-Q)[...,b_:-b_,b_:-b_],8).abs().mean())*30; ey=torch.zeros(())
        if o['eye'] and el>o['late']: ey=met.loss(tile(P[...,b_:-b_,b_:-b_]),tile(Q[...,b_:-b_,b_:-b_]),dim_order='BCFHW').mean(); l=l+o['eye']*ey
        opt.zero_grad(set_to_none=True); l.backward(); gn=torch.nn.utils.clip_grad_norm_(m.parameters(),1.)
        if torch.isfinite(gn): opt.step()
        else: sm[3]+=1
        n+=1
        with torch.no_grad():
            u=min(o['ema'],n/(n+10))
            for k_,v in m.state_dict().items(): E[k_].lerp_(v,1-u)
        sm[:3]+=float(a1),float(a2),float(ey)
        if n%every==0: print(n,f'{time.time()-t0:.0f}s light {sm[0]/every*876:.3f} colour {sm[1]/every*896:.3f} eye {sm[2]/every:.4f} bad {int(sm[3])}',flush=True); sm[:]=0; torch.save(dict(o=o,w={k_:v.cpu() for k_,v in E.items()}),f'out/{name}.pt')
    torch.save(dict(o=o,w={k_:v.cpu() for k_,v in E.items()}),f'out/{name}.pt'); print('done',n,flush=True)
if __name__=='__main__': main()
