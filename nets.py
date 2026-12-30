# t2.py name k=v ...  One trainer for the container and the Mac. Networks that see the film folded (2x2 dots as four parts), its colour beside it if wanted.
import sys,time,os,math,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
HERE=os.path.dirname(os.path.abspath(__file__))
ZERO=False
def pad(x,p=1): return F.pad(x,(p,)*4) if ZERO else F.pad(x,(p,)*4,mode='replicate')
class Conv(nn.Module):
    def __init__(s,i,o,rep=0):
        super().__init__(); s.w=nn.Parameter(torch.empty(o,i,3,3)); s.b=nn.Parameter(torch.zeros(o)); nn.init.kaiming_normal_(s.w,nonlinearity='relu'); s.rep=rep
        if rep:
            m=int(rep*max(i,o)); s.a=nn.Parameter(torch.empty(m,i)); s.v=nn.Parameter(torch.empty(o,m,3,3)); s.one=nn.Parameter(torch.zeros(o,i))
            nn.init.normal_(s.a,std=i**-.5); nn.init.normal_(s.v,std=.1*(2/(9*m))**.5)
    def weight(s):
        w=s.w
        if s.rep: w=w+torch.einsum('okyx,ki->oiyx',s.v,s.a)+F.pad(s.one[...,None,None],(1,1,1,1))
        return w
    def forward(s,x): return F.conv2d(pad(x),s.weight(),s.b)
class Net(nn.Module):
    """mode L: brightness; J: brightness and colour; C: only colour comes out. k: how much is folded. long: what the first layer sees is added before the last."""
    def __init__(s,mode='L',f=48,l=8,k=2,rep=0,act='relu',skip=0):
        super().__init__(); s.mode,s.k,s.skip=mode,k,skip; i=k*k+(0 if mode=='L' else 2*(k//2)**2); s.nl=0 if mode=='C' else 4*k*k; s.nc=0 if mode=='L' else 2*k*k; s.i=i
        s.head=Conv(i,f,rep); s.body=nn.ModuleList([Conv(f,f,rep) for _ in range(l)]); s.tail=Conv(f,s.nl+s.nc,rep); s.act=nn.ModuleList([nn.PReLU(f,init=.1) if act=='prelu' else nn.ReLU() for _ in range(l-1)])
        with torch.no_grad(): s.body[-1].w*=.1; s.tail.w*=.1
    def start(s,W,b):
        """begins as the best plain way: the first parts of the trunk carry the film itself"""
        with torch.no_grad():
            s.head.w[:s.i]=0; s.head.b[:s.i]=0
            for q in range(s.i): s.head.w[q,q,1,1]=1
            s.tail.w.zero_(); s.tail.w[:,:s.i]=W; s.tail.b[:]=b; s.body[-1].w*=10; s.body[-1].w[:s.i]=0
            for c in (s.head,s.tail):
                if c.rep: c.one.zero_(); c.v.zero_()
    def feed(s,y,c): return F.pixel_unshuffle(y,s.k) if s.mode=='L' else torch.cat([F.pixel_unshuffle(y,s.k),c if s.k==2 else F.pixel_unshuffle(c,s.k//2)],1)
    def forward(s,y,c=None):
        a=x=s.head(s.feed(y,c)); n=len(s.body)
        for i in range(n):
            z=s.body[i](x)
            if i<n-1: z=s.act[i](z)
            x=x+z if s.skip and 0<i<n-1 and i%s.skip==0 else z
        x=s.tail(x+a); L=F.pixel_shuffle(x[:,:s.nl],2*s.k) if s.nl else None
        return L,(F.pixel_shuffle(x[:,s.nl:],s.k) if s.nc else None)
class Big(nn.Module):
    """ArtCNN's R8F64, brightness (L) or colour (C), from its own file"""
    def __init__(s,mode,path=''):
        super().__init__(); s.mode,s.k,s.nl,s.nc=mode,1,mode=='L',mode=='C'; s.c=nn.ModuleList([Conv(64,64) for _ in range(27)]); s.c[0]=Conv(1 if mode=='L' else 3,64); s.c[26]=Conv(64,4 if mode=='L' else 2); s.up={}
        if path:
            import onnx; from onnx import numpy_helper as nh
            I={i.name:nh.to_array(i) for i in onnx.load(path).graph.initializer}
            with torch.no_grad():
                for i,c in enumerate(s.c): c.w[:]=torch.tensor(I[f'kernel_oih_{i}']); c.b[:]=torch.tensor(I[f'const_{2*i+1}'])
    def forward(s,y,c=None):
        if s.mode=='C':
            h,w=y.shape[2:]
            if (h,w) not in s.up:
                def tap(n,a,m): i=np.arange(n)*.5+a; j=np.arange(m); d=np.abs(j[None]-i[:,None]); v=np.where(d<1,(1.5*d-2.5)*d*d+1,np.where(d<2,((-.5*d+2.5)*d-4)*d+2,0)); return torch.tensor((v/v.sum(1,keepdims=True)).astype(np.float32),device=y.device)
                s.up[h,w]=tap(h,-.25,h//2),tap(w,0,w//2).T
            A,B=s.up[h,w]; y=torch.cat([y,A@c.float()@B+.5],1)
        a=x=s.c[0](y)
        for b in range(8):
            i=1+3*b; x=x+s.c[i+2](F.silu(s.c[i+1](F.silu(s.c[i](x)))))
        x=s.c[26](s.c[25](x)+a); return (F.pixel_shuffle(x,2),None) if s.mode=='L' else (None,x-.5)
def make(o): return Big(o.get('mode','L'),o.get('from','')) if int(o.get('big8',0)) else Net(o.get('mode','L'),int(o.get('f',48)),int(o.get('l',8)),int(o.get('k',2)),float(o.get('rep',0)),o.get('act','relu'),int(o.get('skip',0)))
def work(m): return sum(c.w.numel() for c in m.modules() if isinstance(c,Conv))/m.k**2/1000
_L={}
def line(n,m,dev,crisp=True):
    if (n,m,dev) not in _L:
        by=n/m; w=1 if by<=1 else by; W=np.zeros((m,n),np.float32)
        for i in range(m):
            at=(i+.5)*by-.5; k=np.arange(int(np.floor(at-2*w)),int(np.ceil(at+2*w))+1); x=np.abs(k-at)/w
            v=np.where(x<1,(1.5*x-2.5)*x*x+1,np.where(x<2,((-.5*x+2.5)*x-4)*x+2,0)); np.add.at(W[i],np.clip(k,0,n-1),v/v.sum())
        _L[n,m,dev]=torch.tensor(W,device=dev)
    return _L[n,m,dev]
_S={}
def tight(n,m,dev,first):      # as PPlay does since the sizing round: the network's picture with Kaiser's window of three dots, the original with the fitted curve of six
    if (n,m,dev,first) not in _S:
        by=n/m; w=max(1,by); R=3 if first else 6; W=np.zeros((m,n),np.float32); a=np.load('/tmp/w/r4/light6_4.npy')
        for i in range(m):
            at=(i+.5)*by-.5; k=np.arange(int(np.ceil(at-R*w)),int(np.floor(at+R*w))+1); x=np.abs(k-at)/w
            v=np.where(x<3,np.sinc(1.04*x)*np.i0(4*np.sqrt(np.maximum(0,1-(x/3)**2))),0) if first else sum(a[j]*np.cos(np.pi*j*x/6) for j in range(8)); np.add.at(W[i],np.clip(k,0,n-1),v/v.sum())
        _S[n,m,dev,first]=torch.tensor(W,device=dev)
    return _S[n,m,dev,first]
def sized(x,h,w,first): return tight(x.shape[-2],h,str(x.device),first)@x@tight(x.shape[-1],w,str(x.device),first).T
def size(x,h,w): return line(x.shape[-2],h,str(x.device))@x@line(x.shape[-1],w,str(x.device)).T
class Muon:
    """Each layer's step made even in all directions (Keller Jordan's Muon), Adam for what is no matrix."""
    def __init__(s,m,lr,ad):
        s.p=[p for p in m.parameters() if p.ndim>=2]; s.m=[torch.zeros_like(p) for p in s.p]; s.lr=lr; s.f=1; s.a=torch.optim.Adam([p for p in m.parameters() if p.ndim<2],ad,betas=(.9,.99)); s.ad=ad
    def zero_grad(s):
        for p in s.p: p.grad=None
        s.a.zero_grad()
    def set(s,f):
        s.f=f
        for g in s.a.param_groups: g['lr']=s.ad*f
    @torch.no_grad()
    def step(s):
        for p,m in zip(s.p,s.m):
            m.mul_(.95).add_(p.grad); g=p.grad+.95*m; X=g.reshape(len(g),-1); t=X.shape[0]>X.shape[1]
            if t: X=X.T
            X=X/(X.norm()+1e-7)
            for _ in range(5): A=X@X.T; B=3.4445*X-4.7750*A@X+2.0315*A@(A@X); X=B
            if t: X=X.T
            p.add_(X.reshape(p.shape),alpha=-s.lr*s.f*p.reshape(len(p),-1).norm()/max(1,min(X.shape))**.5)
        s.a.step()
class Adam:
    def __init__(s,m,lr): s.o=torch.optim.Adam(m.parameters(),lr,betas=(.9,.99)); s.lr=lr
    def zero_grad(s): s.o.zero_grad()
    def set(s,f):
        for g in s.o.param_groups: g['lr']=s.lr*f
    def step(s): s.o.step()
def main():
    name=sys.argv[1]; o=dict(**{'from':''},mode='L',f=48,l=8,k=2,rep=0.,act='relu',skip=0,steps=4000,mins=0.,b=12,crop=86,lr=1e-3,opt='adam',hold='sol,sparks,meridian',big=.3,small=1.,low=20.,tex=0.,col=1.,seed=1,start='',lsq=1,any=0,clip=1.,data=HERE+'/all',draw=.7,aug=0.,zero=0,lowc=20.,flat=0,l1=0.,edge=0.,out=HERE+'/n',loss='char',wn=1,ema=.999,big8=0,kt=0.,kl=0.,teach=HERE+'/t')
    for a in sys.argv[2:]:
        k,v=a.split('=',1); o[k]=type(o[k])(v)
    dev='mps' if torch.backends.mps.is_available() else 'cpu'; torch.set_num_threads(int(os.environ.get('T','1'))); torch.manual_seed(o['seed']); rng=np.random.default_rng(o['seed'])
    films=['cosmos','nocturne','Chimera','Netflix','sol','sparks','meridian','more','draw']; hold=[films.index(h) for h in o['hold'].split(',') if h]
    import warnings; warnings.filterwarnings('ignore'); A=o['data']; z={k:np.load(f'{A}/{k}.npy',mmap_mode='r') for k in 'ycYCfTU'}; f_=np.array(z['f']); keep=np.flatnonzero(~np.isin(f_,hold)); w=np.array([1,1,.5,1,1,1,1.,1,o['draw']])[f_[keep]]; w/=w.sum()
    D={k:torch.from_numpy(z[k]) for k in 'ycYCTU'}; D={k:v.to(dev) for k,v in D.items()}
    global ZERO; ZERO=bool(o['zero'])
    m=make(o); n86=o['crop']; S=88
    def batch(B,lsq=False):
        i=torch.from_numpy(keep[rng.choice(len(keep),B,p=w)]).to(dev); fl=int(rng.integers(2)); up=int(rng.integers(2)); y0=int(rng.integers(0,(S-n86)//2+1))*2; s=fl; h=n86
        g=lambda t,sc,of:(t.float()-of)/sc
        y=g(D['y'][i,y0:y0+h,s:s+h],876,64)[:,None]; Y=g(D['Y'][i,2*y0:2*(y0+h),2*s:2*(s+h)],876,64)[:,None]; C=g(D['C'][i,:,y0:y0+h,s:s+h],896*16,512*16); c=g(D['c'][i,:,y0//2:(y0+h)//2,s:s+h//2],896,512)
        q=[y,c,Y,C]+([g(D['T'][i,:,y0:y0+h,s:s+h],896*16,512*16)] if o['kt'] else [])+([g(D['U'][i,2*y0:2*(y0+h),2*s:2*(s+h)],876*16,64*16)[:,None]] if o['kl'] else [])
        if fl: q=[t.flip(3) for t in q]
        if up: q=[t.flip(2) for t in q]
        if o['aug'] and not lsq:
            # fainter and elsewhere between dark and bright, as in quiet places; other colours, by turning them around
            on=(torch.rand(B)<o['aug']).float(); a=1-on*(1-torch.exp(torch.rand(B)*math.log(1/.04)-math.log(1/.04))); mid=(q[0].mean((1,2,3)).cpu()); to=mid+on*(torch.rand(B)*(1-a)*.9+.02*(1-a)-mid*(1-a)); a=a.to(dev)[:,None,None,None]; b_=(to.to(dev)-mid.to(dev)*a[:,0,0,0])[:,None,None,None]
            sw=torch.rand(B)<.3*(o['aug']>0); g1=torch.where(torch.rand(B,2)<.3,-1.,1.)[:,:,None,None].to(dev); col=[1,3]+([4] if o['kt'] else []); 
            for k in range(len(q)):
                if k in col: t=q[k]; t=torch.where(sw[:,None,None,None].to(dev),t.flip(1),t)*g1; q[k]=t*a
                else: q[k]=q[k]*a+b_
        if o['flat'] and not lsq:
            # calm places, whose right answer is known: nearly one colour, or a slope as in a sky
            F_=int(o['flat']); h=q[0].shape[2]; r=lambda *k: torch.rand(*k)
            def plane(n,step,x0,y0):
                yy=(torch.arange(n)*step+y0)[:,None]/h; xx=(torch.arange(n)*step+x0)[None]/h; return yy,xx
            base=torch.cat([r(F_,1)**1.5,(r(F_,2)-.5)*.5*(r(F_,1)<.4)+(torch.randn(F_,2)*.006)],1); k=(r(F_,3,2)-.5)*torch.tensor([.3,.06,.06])[None,:,None]*(r(F_,1,1)<.6); wv=torch.randn(F_,3)*torch.tensor([.02,.006,.006]); ph=r(F_,3)*6
            def make_(n,step,x0,y0,parts):
                yy,xx=plane(n,step,x0,y0); return torch.stack([base[:,c,None,None]+k[:,c,0,None,None]*yy+k[:,c,1,None,None]*xx+wv[:,c,None,None]*torch.sin(3*(xx+yy)+ph[:,c,None,None]) for c in parts],1)
            Q=lambda t,s: torch.round(t*s)/s
            q[0][:F_]=Q(make_(h,1,0,0,[0]),219.); q[1][:F_]=Q(make_(h//2,2,0,.5,[1,2]),224.); q[2][:F_]=make_(2*h,.5,-.25,-.25,[0]); C_=make_(h,1,0,0,[1,2]); q[3][:F_]=C_
            if o['kt']: q[4][:F_]=C_
            if o['kl']: q[-1][:F_]=q[2][:F_]
        return q
    if o['start']: m.load_state_dict(torch.load(o['start'],map_location='cpu')['w'])
    elif o['lsq'] and not o['big8']:
        A=0;R=0
        for _ in range(12):
            y,c,Y,C=[t.cpu() for t in batch(32)][:4]; x=m.feed(y,c); u=F.unfold(pad(x),3).transpose(1,2).reshape(-1,x.shape[1]*9); u=torch.cat([u,torch.ones(len(u),1)],1)
            t=[F.pixel_unshuffle(Y,2*m.k)] if m.nl else []
            if m.nc: t.append(F.pixel_unshuffle(C,m.k))
            t=torch.cat(t,1); t=t.permute(0,2,3,1).reshape(-1,t.shape[1]); A=A+(u.T@u).double(); R=R+(u.T@t).double()
        W=torch.linalg.solve(A+1e-4*len(u)*12*1e-2*torch.eye(len(A)),R).float(); m.start(W[:-1].T.reshape(-1,m.i,3,3),W[-1])
    m=m.to(dev)
    if dev=='cpu': m=m.to(memory_format=torch.channels_last)
    opt=Muon(m,o['lr'],1e-3) if o['opt']=='muon' else Adam(m,o['lr']); E=[p.detach().clone() for p in m.parameters()]; P=list(m.parameters()); t0=time.time(); sm=torch.zeros(3,device=dev)
    ch=lambda d:(torch.sqrt(d*d+1e-6)-1e-3).mean() if o['loss']=='char' else 25*(d*d).mean()
    en=lambda v:F.avg_pool2d((v-F.avg_pool2d(v,5,1,2)).abs(),7,3)
    os.makedirs(o['out'],exist_ok=True); print(name,o,f'{work(m):.1f} thousand sums a dot',len(keep),'pieces',dev,flush=True)
    def save():
        d=dict(zip([k for k,_ in m.named_parameters()],[e.cpu().clone() for e in E])); torch.save(dict(o=o,w=d),f"{o['out']}/{name}.pt.new"); os.replace(f"{o['out']}/{name}.pt.new",f"{o['out']}/{name}.pt")
    n=0; e=2 if o['zero'] else 12; ec=1 if o['zero'] else 6; every=500; last=time.time()
    while True:
        n+=1; f=(time.time()-t0)/60/o['mins'] if o['mins'] else n/o['steps']
        if f>=1: break
        opt.set(min(1,f*30+.02)*(.5+.5*math.cos(math.pi*f))+1e-4)
        y,c,Y,C,*X=batch(o['b'])
        with torch.autocast('cpu',torch.bfloat16,enabled=dev=='cpu'): L,K=m(y,c)
        l=0
        if L is not None:
            L=L.float(); r=[1.26,1.575,1.9][int(rng.choice(3,p=[.6,.25,.15]))] if o['any'] else 1.26; N=int(n86*r); p,q=sized(L,N,N,True),sized(Y,N,N,False); d=(p-q)[...,10:-10,10:-10]; g=(L-Y)[...,e:-e,e:-e]
            a1=o['big']*ch(g)+o['small']*ch(d); l=l+a1+o['low']*(F.avg_pool2d(g,8)**2).mean(); sm[0]+=a1.detach()
            if o['kl']: V=X[-1]; l=(1-o['kl'])*l+o['kl']*(o['big']*ch((L-V)[...,e:-e,e:-e])+o['small']*ch((p-sized(V,N,N,False))[...,10:-10,10:-10]))
            if o['tex']: l=l+o['tex']*(en(p)-en(q))[...,3:-3,3:-3].abs().mean()
        if K is not None:
            K=K.float(); d=(K-C)[...,ec:-ec,ec:-ec]; a2=ch(d); l=l+o['col']*(a2+o['lowc']*(F.avg_pool2d(d,8)**2).mean())*(1-o['kt'])
            if o['kt']: l=l+o['col']*o['kt']*ch((K-X[0])[...,ec:-ec,ec:-ec])
            if o['l1']: l=l+o['l1']*F.avg_pool2d(K-C if not o['kt'] else K-C*(1-o['kt'])-X[0]*o['kt'],8).abs().mean()
            sm[1]+=a2.detach()
        if o['edge']:
            # the outermost dots, where zeros lie beside the picture
            rim=lambda t,n: torch.cat([t[...,:n,:].flatten(),t[...,-n:,:].flatten(),t[...,:n].flatten(),t[...,-n:].flatten()])
            l=l+o['edge']*(ch(rim(L-Y,4))+ch(rim(K-C,2)))
        opt.zero_grad(); l.backward()
        if o['clip'] and o['opt']!='muon': torch.nn.utils.clip_grad_norm_(P,o['clip'])
        opt.step()
        with torch.no_grad(): torch._foreach_lerp_(E,P,1-min(o['ema'],n/(n+10)))
        if n%every==0: print(n,f'{time.time()-t0:.0f}s {f:.3f} light {float(sm[0])/every*1000:.3f} colour {float(sm[1])/every*1000:.3f}',flush=True); sm.zero_(); save()
    save(); print('done',n,f'{time.time()-t0:.0f}s',flush=True)
if __name__=='__main__': main()
