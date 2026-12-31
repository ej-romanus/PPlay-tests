# tr15.py name k=v ... (tr14 with far fewer small steps for the processor, which kept the graphics chip waiting) : trains PPlay's network for anime. Starts from the one for films. Data: folders of pieces that make.py wrote, joined by "+" (name:weight)
import sys,os,glob,time,math,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
DEV=os.environ.get('DEV') or ('cuda' if torch.cuda.is_available() else 'mps' if torch.backends.mps.is_available() else 'cpu')        # tr13 = tr12 for a graphics chip: DEV=cuda, mps or cpu
HALF=torch.float16 if DEV=='cuda' else torch.bfloat16; AMX=DEV=='cuda' or (DEV=='cpu' and os.path.exists('/proc/cpuinfo') and 'amx_bf16' in open('/proc/cpuinfo').read()); H_=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H_); import t2
def stem(k): return k if k.islower() or sys.platform not in ('win32','darwin') else k+'_'        # Windows and the Mac take y.bin and Y.bin for one and the same file
FD={}
def rnd(*n): return torch.rand(*n,device=DEV)
_G={}
def fd(f):
    if f not in FD: FD[f]=os.open(f,os.O_RDONLY|getattr(os,'O_BINARY',0))
    return FD[f]
def load(names,held=0):
    """All pieces lie in one file for each kind, which the system reads as it needs them: they are more than fits into memory."""
    A=[]; W=[]
    for one in names.split('+'):
        n,_,w=one.partition(':'); fs=[f for f in sorted(glob.glob(f'{H_}/{n}/*.npz')) if not f.endswith('.tmp.npz')]; at=f'{H_}/{n}.all'; mark=f'{at}/{len(fs)}'
        if not os.path.exists(mark):
            os.makedirs(at,exist_ok=True); out={k:open(f'{at}/{stem(k)}.bin','wb') for k in 'ycYCMzus'}; c=0
            for f in fs:
                try: z=np.load(f); z={k:z[k] for k in z.files}
                except Exception: continue
                for k in z.keys()&out.keys(): out[k].write(z[k].astype(np.uint8 if k=='M' else np.int16).tobytes())
                c+=len(z['y'])
            for q in out.values(): q.close()
            open(mark,'w').write(str(c))
        c=int(open(mark).read()); S={'y':(96,96),'c':(2,48,48),'Y':(192,192),'C':(2,96,96),'z':(96,96),'u':(2,48,48),'s':(2,)}
        A.append({k:np.memmap(f'{at}/{stem(k)}.bin',np.int16,'r',shape=(c,*S[k])) if os.path.exists(f'{at}/{stem(k)}.bin') and os.path.getsize(f'{at}/{stem(k)}.bin') else None for k in S}); real=os.path.exists(f'{at}/{stem("M")}.bin') and os.path.getsize(f'{at}/{stem("M")}.bin')>0; A[-1]['M']=np.memmap(f'{at}/{stem("M")}.bin',np.uint8,'r',shape=(c,192,192)) if real else None; W.append(np.full(c,float(w or 1)/max(c,1)))
    s=sum(x.sum() for x in W); at=np.cumsum([0]+[len(x) for x in W])
    class All:
        def __init__(q,k): q.k=k
        # read by many at once: from a slow disk that is several times as fast as one after another
        def one(q,x):
            n=int(x); a=int(np.searchsorted(at,n,side='right')-1); m=A[a][q.k]
            if m is None: return np.full((192,192),255 if A[a]['Y'] is not None else 0,np.uint8) if q.k=='M' else np.full(S[q.k],-1 if q.k=='Y' else 99,np.int16)        # Y is -1: a piece of a film without an answer
            m_=m if q.k!='M' else A[a]['M']; size=int(np.prod(m_.shape[1:]))*m_.itemsize; r=np.frombuffer(os.pread(fd(m_.filename),size,(n-at[a])*size),m_.dtype).reshape(m_.shape[1:]) if hasattr(os,'pread') else np.array(m_[n-at[a]]); return np.minimum(r,250) if q.k=='M' else r
        def __getitem__(q,i): return torch.from_numpy(np.stack([q.one(x) for x in np.asarray(i)]))
    return {k:All(k) for k in 'ycYCMzus'},np.concatenate(W)/s
class Small(nn.Module):
    """the shape of ArtCNN C4F16, brightness only: what the graphics chip draws where there is no neural engine to do it"""
    def __init__(s,f=16):
        super().__init__(); s.c=nn.ModuleList([nn.Conv2d(1,f,3)]+[nn.Conv2d(f,f,3) for _ in range(5)]+[nn.Conv2d(f,4,3)])
    def forward(s,x,c=None):
        p=lambda x:F.pad(x,(1,1,1,1),mode='replicate'); a=x=s.c[0](p(x))
        for i in range(1,6):
            x=s.c[i](p(x))
            if i<5: x=F.relu(x)
        return F.pixel_shuffle(s.c[6](p(x+a)),2),None
def make(o): return Small(o['f']) if o['mode']=='A' else t2.make(o)
class Critic(nn.Module):
    """says which of two pictures looks more like a drawing with perfect lines; sees brightness and what is fine in it"""
    def __init__(s,f=32):
        super().__init__(); c=lambda i,o,st:nn.utils.parametrizations.spectral_norm(nn.Conv2d(i,o,3 if st==1 else 4,st,1)); s.n=nn.Sequential(c(2,f,1),nn.LeakyReLU(.2),c(f,f*2,2),nn.LeakyReLU(.2),c(f*2,f*2,1),nn.LeakyReLU(.2),c(f*2,f*4,2),nn.LeakyReLU(.2),c(f*4,f*4,1),nn.LeakyReLU(.2),c(f*4,1,1))
    def forward(s,L,up): return s.n(torch.cat([L*4-2,(L-up)*8],1))
def pool(X,k,s=1):
    """the largest of k x k dots around each (s=-1: the smallest)"""
    X=X if s>0 else -X; X=F.max_pool2d(X,k,1,k//2) if DEV=='cuda' or k<4 else F.max_pool2d(F.max_pool2d(X,(k,1),1,(k//2,0)),(1,k),1,(0,k//2)); return X if s>0 else -X
def gauss(X,g):
    if g not in _G: r=int(3*g+.5); w=torch.exp(-torch.arange(-r,r+1.)**2/2/g**2); w=(w/w.sum()).to(DEV); _G[g]=r,w[None,None,None],w[None,None,:,None]
    r,a,b=_G[g]; return F.conv2d(F.conv2d(F.pad(X,(r,)*4,mode='replicate'),a),b)
def bolder(Y,crisp,dark,faint=0,paint=0,C=None):
    """The answer with lines that are darker than a real drawing has them, faint ones more than others. Their edges stay as smooth as they were drawn: made steeper than that, they get steps, and that is seen at once."""
    n=(Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values[:,None,None,None]; low=(.015+11*n).clamp(max=.2)        # n: how much grain there is
    if crisp:        # a little steeper, at real edges only. A small amount keeps the shades between, so that slanted edges stay smooth: look at `steps` in score2.py before taking more than .8
        hi,lo=pool(Y,3),pool(Y,3,-1); u=((pool(Y,5)-pool(Y,5,-1)-low)/(.03+4*n)).clamp(0,1); Y=torch.minimum(torch.maximum(Y+crisp*u*(Y-gauss(Y,.8)),lo),hi)
    if not dark: return Y
    k=pool(pool(Y,9),9,-1)-Y; more=1+1.2*((.35-k)/.35).clamp(0,1) if faint else 1
    if paint:        # only what was drawn, not what was painted: a drawn line has hard edges. Soft streaks of paint (folds, bark, cracks) keep their shade
        g=torch.maximum(F.pad((Y[...,1:]-Y[...,:-1]).abs(),(0,1)),F.pad((Y[...,1:,:]-Y[...,:-1,:]).abs(),(0,0,0,1))); more=more*(((pool(g,5)-4*n).clamp(min=0)/(pool(k,5)+.004)-.34)/.2).clamp(0,1)
    if C is not None:        # Lines in a strong colour (red ones, say) keep it: darker, they would be black. Black ink on something colourful isn't meant: there the colour is no stronger, for its brightness, than around it
        a=F.avg_pool2d(Y,2).clamp(min=0); s=C.pow(2).sum(1,keepdim=True).sqrt(); m=lambda t:F.avg_pool2d(t,13,1,6,count_include_pad=False); q=((s/(a+.05)-(1.25*m(s)/(m(a)+.05)).clamp(min=.35))/.35).clamp(0,1); more=more*(1-F.interpolate(pool(q,3),scale_factor=2,mode='bilinear',align_corners=False))
    return torch.where(k>low,(Y-dark*more*(k-low)).clamp(min=0.).minimum(Y),Y)
def ends(Y):
    """where lines end, split or meet, 0..1: there brightness changes in every direction. The eye looks at such places first (tips of lashes)"""
    n=(Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values[:,None,None,None]; g=gauss(Y,.7); x=F.pad(g[...,2:]-g[...,:-2],(1,1,0,0))/2; y=F.pad(g[...,2:,:]-g[...,:-2,:],(0,0,1,1))/2; a,b,c=gauss(x*x,1.6),gauss(y*y,1.6),gauss(x*y,1.6); q=((a+b)/2-(((a-b)/2)**2+c*c+1e-12).sqrt()).clamp(min=0).sqrt(); u=(q-.008-1.5*n).clamp(min=0); return pool(u/(u+.03),5)
def hats(Y,k=9):
    """thin dark lines and thin bright gaps: how far they stand out"""
    return pool(pool(Y,k),k,-1)-Y,Y-pool(pool(Y,k,-1),k)
def trace(y,a=2.2,b=.006):
    """how far a thin line may stand out, dark and bright: only where the film itself shows a trace of one, however faint. Where two painted colours meet there is none, and an outline there would be made up"""
    U=F.interpolate(y,scale_factor=2,mode='bicubic',align_corners=False); n=(U-F.avg_pool2d(U,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values[:,None,None,None]; g=torch.where(n>.006,gauss(U,1.8),gauss(U,1.2)); return [pool(h,7)*a+b+3*n for h in hats(g,13)]
BLURS=(.5,.8,1.1,1.4,1.7,2.,2.4,2.8,3.3)
def asfilm(L,y):
    """made small again, and as blurred as the film, a picture has to be the film: shade that became part of a line, a line that got too dark, a white that got too bright, all of that shows here. L: enlarged, y: the film; gives for each dot of the film how far it is off, beyond its noise. How blurred the film is differs from piece to piece: the blur that fits best counts"""
    b,_,H,W=L.shape; d=L.device; x=torch.arange(-12,13,device=d,dtype=L.dtype); k=torch.stack([torch.exp(-x*x/(2*s*s)) for s in BLURS]); k=k/k.sum(1,keepdim=True); n=len(BLURS); low=lambda t:gauss(t,.8)
    with torch.no_grad():
        a=F.conv2d(F.pad(L,(12,12,12,12),mode='replicate'),k[:,None,None,:]); a=F.avg_pool2d(F.conv2d(a,k[:,None,:,None],groups=n),2)-y; e=(low(a.flatten(0,1)[:,None])[...,6:-6,6:-6]**2).mean((1,2,3)).view(b,n).argmin(1)
        z=(y-F.avg_pool2d(y,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values[:,None,None,None]
    q=k[e]; a=F.conv2d(F.pad(L.view(1,b,H,W),(12,12,12,12),mode='replicate'),q[:,None,None,:],groups=b); a=F.avg_pool2d(F.conv2d(a,q[:,None,:,None],groups=b),2).view(b,1,H//2,W//2)
    e=F.relu(low(a-y).abs()-.003-1.2*z)[...,6:-6,6:-6]; return e*(1+e/.015)        # one place that is far off is seen, a hundred that are a little off are not
STEPS=tuple(.2+.075*i for i in range(20)); _S={}
def toward(L,y,way=2,times=4,gain=1.4,soft=1.,low=1.15):
    """The step behind the network, as the app does it: ours made small and as blurred as the film again is compared with the film, and what is missing is given back. So a shade beside a line stays a shade, whatever the network took it for. The network learns through it. Everything but the last line is done at the film's size. way 2: once, simply, as the app does it. 1: in four rounds, a little closer but more work"""
    b,_,h,w=y.shape; d=L.device; n=len(STEPS); by=lambda t,q:F.conv2d(F.conv2d(F.pad(t.transpose(0,1),(q.shape[-1]//2,)*4,mode='replicate'),q[:,None,None,:],groups=b),q[:,None,:,None],groups=b).transpose(0,1)
    if (d,L.dtype) not in _S: x=torch.arange(-6,7,device=d,dtype=L.dtype); s=torch.tensor(STEPS,device=d,dtype=L.dtype)[:,None]; g_=lambda s:(lambda k:k/k.sum(1,keepdim=True))(torch.exp(-x*x/(2*s*s))); _S[d,L.dtype]=g_(s),g_(torch.sqrt(s*s+.18))
    k,q=_S[d,L.dtype]; a=F.avg_pool2d(L,2)
    with torch.no_grad():
        z=F.conv2d(F.conv2d(F.pad(a,(6,)*4,mode='replicate'),k[:,None,None,:]),k[:,None,:,None],groups=n)-y; e=(gauss(z.flatten(0,1)[:,None],.8)[...,4:-4,4:-4]**2).mean((1,2,3)).view(b,n).argmin(1)
        t=soft*(.002+(y-F.avg_pool2d(y,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values)[:,None,None,None]
    f=lambda v:v.sign()*F.relu(v.abs()-t); v=y-by(a,k[e]); out=0
    if way>1:
        t=t*.8; u=lambda v:F.interpolate(v,scale_factor=2,mode='bilinear',align_corners=False); R=L+u(1.5*f(gauss(v,.75)))
        return R if way==2 else torch.maximum(torch.minimum(R,torch.maximum(L,u(pool(a,5))+.002)),torch.minimum(L,u(pool(a,5,-1))-.002))        # 3: never brighter or darker than what ours already has close by. A film that was sharpened has bright rims, and those are not given back
    for _ in range(times): g=gain*f(gauss(v,low)); out=out+g; v=v-by(g,q[e])
    return L+F.interpolate(out,scale_factor=2,mode='bicubic',align_corners=False)
def faintly(L,Y):
    """edges of little contrast as steep as drawn. For the rest of the lesson they hardly count, because their whole height is small, and so faint lines stay fainter than they were drawn. What is only grain is left out"""
    with torch.no_grad():
        n=(Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values[:,None,None,None]; g=gauss(Y,2.5); m=1-((pool(g,9)-pool(g,9,-1)<(10*n).clamp(max=.05))&(n>.0006)).float(); t=(4*n).clamp(.008,.02)
        def edge(d): e=d.abs(); return d.sign(),e,(e>t)*torch.exp(-e/.03)
        X=edge(Y[...,1:]-Y[...,:-1]); Z=edge(Y[...,1:,:]-Y[...,:-1,:])
    f=lambda d,q,m:(F.relu(q[1]-d*q[0]-.002)*q[2]*m).sum()
    return (f(L[...,1:]-L[...,:-1],X,m[...,1:])+f(L[...,1:,:]-L[...,:-1,:],Z,m[...,1:,:]))/L[0].numel()
def cubic(t,d,dim):
    """each piece moved by its own part of a dot (Catmull-Rom)"""
    f=torch.floor(d); u=(d-f)[:,None,None,None]; n=t.shape[dim]; p=[2,2,0,0] if dim==3 else [0,0,2,2]; t=F.pad(t,p,mode='replicate'); w=[-.5*u+u*u-.5*u**3,1-2.5*u*u+1.5*u**3,.5*u+2*u*u-1.5*u**3,-.5*u*u+.5*u**3]
    # moved by d: new(x) = old(x-d); only |d| < 1
    o=0
    for k in range(4):
        a=t.narrow(dim,2-(k-1),n); b=t.narrow(dim,min(4,2-(k-1)+1),n); o=o+w[k]*torch.where((f<0)[:,None,None,None],b,a)
    return o
def left(t):
    t=F.pad(t,(1,0,0,0),mode='replicate'); t=(t[...,0:-1:2]+2*t[...,1::2]+torch.cat([t[...,2::2],t[...,-1:]],3)[...,:t.shape[3]//2])/4; return (t[...,0::2,:]+t[...,1::2,:])/2
def fringed(y,c,on,R):
    """Red and blue lie beside green, as many studios do it on purpose and as old films have it. y [B 1 h h], c [B 2 h/2 h/2]"""
    B=len(y); v=F.interpolate(c,scale_factor=(2,1),mode='bilinear',align_corners=False); u=torch.stack([v,(v+torch.cat([v[...,1:],v[...,-1:]],3))/2],4).flatten(3); r,b=u[:,1:]*1.5748+y,u[:,:1]*1.8556+y
    def way(): a,m=rnd(B)*2*math.pi,(.15+.8*rnd(B))*on; return m*torch.cos(a),m*torch.sin(a)
    rx,ry=way(); bx,by=way(); op=(rnd(B)<.4).float(); bx,by=bx*(1-op)-rx*op,by*(1-op)-ry*op
    dr=cubic(cubic(r,rx,3),ry,2)-r; db=cubic(cubic(b,bx,3),by,2)-b; l=.2126*dr+.0722*db
    return y+l,c+left(torch.cat([(db-l)/1.8556,(dr-l)/1.5748],1))
def swap(a,b):
    """puts a in the place of b. Windows refuses while anybody reads b (a virus scanner, a copy), so it tries for a few seconds"""
    for k in range(50):
        try: return os.replace(a,b)
        except PermissionError: time.sleep(.1)
    print('could not replace',os.path.basename(b),flush=True)
def tune(o,name):
    """what NAME.set holds (k=v ...) counts from now on, so that nothing has to start again"""
    f=f'{H_}/{name}.set'
    if os.path.exists(f):
        for a in open(f).read().split(): k,v=a.split('=',1); o[k]=type(o[k])(v)
        swap(f,f+'.done'); print('from now on',open(f+'.done').read().strip(),flush=True)
def main():
    name=sys.argv[1]; o=dict(data='d1',mins=20.,b=16,lr=4e-4,start='s2',f=48,l=5,edge=.12,line=3.,grad=.5,low=20.,lowc=60.,col=.4,l1=.6,gan=0.,ganfrom=.3,seed=1,flat=2,aug=.35,fringe=0.,crop=96,out='n',ema=.999,scr=0,steep=0.,see=64,crit='',power=1.,every=60.,crisp=0.,dark=0.,calm=0.,rim=0.,faint=0,still=0.,stillb=8,paint=1,tip=0.,thin=0.,faintw=.03,inv=0.,mass=0.,colg=0.,realw=1.,begin=0.,loose=2.2,two=0.,grey=0,even=0.,back=0.,weak=0.,step=0,teach='',teachw=1.,opt='adam',rep=0.,mlr=.02)
    for a in sys.argv[2:]: k,v=a.split('=',1); o[k]=type(o[k])(v)
    T=int(os.environ.get('T','4')); torch.set_num_threads(T); torch.backends.cudnn.benchmark=True; torch.manual_seed(o['seed']); rng=np.random.default_rng(o['seed']); t2.ZERO=True
    D_,w=load(o['data']); N=len(w); cw=np.cumsum(w); print(name,o,N,'pieces',flush=True)
    if o['start']:
        d=torch.load(f"{H_}/{o['out']}/{o['start']}.pt",map_location='cpu'); m=make(d['o']); m.load_state_dict(d['w']); oo=d['o']
    else: oo=dict(mode='J',f=o['f'],l=o['l'],k=2); m=make(oo)
    m=m.to(DEV).to(memory_format=torch.channels_last)
    if o['rep']:        # each layer's numbers come from two smaller layers one after the other while it learns, and are put together when it is saved: the network stays as large as it was
        r_=t2.make(dict(oo,rep=o['rep'])).to(DEV); own=dict(m.named_parameters())
        with torch.no_grad():
            for k,p in r_.named_parameters():
                if k in own: p.copy_(own[k])
                elif k.endswith('.v') or k.endswith('.one'): p.zero_()
        m=r_.to(memory_format=torch.channels_last)
    def plain(): return {k:(v.weight() if k.endswith('.w') else v.b) for n_,v in m.named_modules() if isinstance(v,t2.Conv) for k in (n_+'.w',n_+'.b')}|{k:p for k,p in m.named_parameters() if k.startswith('act.')} if o['rep'] else dict(m.named_parameters())
    NAMES=list(plain()); E=[p.detach().clone() for p in plain().values()]; P=list(m.parameters())
    if o['opt']=='muon': opt=t2.Muon(m,o['mlr'],o['lr']); opt.param_groups=opt.a.param_groups
    else: opt=torch.optim.Adam(P,o['lr'],betas=(.9,.99),fused=DEV=='cuda')
    TE=[]
    for t_ in filter(None,o['teach'].split('+')):        # larger networks (or several) whose own answer for the same piece counts too: what can be known from the film, no guess more
        d=torch.load(f"{H_}/{o['out']}/{t_}.pt",map_location='cpu'); q=make(d['o']); q.load_state_dict(d['w']); TE.append(q.to(DEV).to(memory_format=torch.channels_last).eval().requires_grad_(False))
    @torch.no_grad()
    def told(y,c):
        a=0; b=0
        for q in TE:
            for v in (0,1):
                p,k=q(y.flip(2),c.flip(2)) if v else q(y,c); p=p.float(); a=a+(p.flip(2) if v else p); b=b+(k.float().flip(2) if v else k.float())
        return a/len(TE)/2,b/len(TE)/2
    if o['gan']: Q=Critic().to(DEV); q_=torch.optim.Adam(Q.parameters(),2e-4,betas=(.5,.99))
    if o['gan'] and os.path.exists(f"{H_}/{o['out']}/{o['start']}.pt.critic"): Q.load_state_dict(torch.load(f"{H_}/{o['out']}/{o['start']}.pt.critic",map_location='cpu'))
    ch=lambda d:torch.sqrt(d*d+1e-6)-1e-3
    S=96; h=o['crop']
    # The next pieces are read while it learns from these.
    import threading,queue; from concurrent.futures import ThreadPoolExecutor
    Q_=queue.Queue(24); R_=np.random.default_rng(o['seed']+77)
    def ahead():
        with ThreadPoolExecutor(6) as p:
            jobs=[]
            while True:
                while len(jobs)<6: i=np.searchsorted(cw,R_.random(o['b'])*cw[-1]).clip(0,N-1); jobs.append(p.submit(lambda i=i:{k:(v[i].pin_memory() if DEV=='cuda' else v[i]) for k,v in D_.items()}))
                Q_.put(jobs.pop(0).result())
    threading.Thread(target=ahead,daemon=True).start()
    SX,SY=torch.tensor([1,-1],device=DEV),torch.tensor([-1,1],device=DEV)
    def batch(B):
        D={k:v.to(DEV,non_blocking=True) for k,v in Q_.get().items()}; i=slice(None); y0=int(rng.integers(0,(S-h)//2+1))*2; x0=int(rng.integers(0,(S-h)//2+1))*2
        y=(D['y'][i,y0:y0+h,x0:x0+h].float()-64)/876; c=(D['c'][i,:,y0//2:(y0+h)//2,x0//2:(x0+h)//2].float()-512)/896; Y=(D['Y'][i,2*y0:2*(y0+h),2*x0:2*(x0+h)].float()/8-64)/876; C=(D['C'][i,:,y0:y0+h,x0:x0+h].float()/8-512)/896; none=D['Y'][i,0,0]<0        # a piece of a film alone: until a larger network says what it should look like, it stands for itself, plainly enlarged
        if none.any(): Y=torch.where(none[:,None,None],F.interpolate(y[:,None],scale_factor=2,mode='bicubic',align_corners=False)[:,0],Y); C=torch.where(none[:,None,None,None],F.interpolate(c,scale_factor=2,mode='bilinear',align_corners=False),C)
        q=[y[:,None],c,Y[:,None],C,D['M'][i,2*y0:2*(y0+h),2*x0:2*(x0+h)].float()[:,None]/255]
        z=(D['z'][i].float()[:,None]-64)/876; u=(D['u'][i].float()-512)/896; by=D['s'][i].long(); twin=(by[:,0]<9)&(h==S)
        if rng.random()<.5:        # colour lies on the left dot of two. Mirrored it lies on the right one, so everything else goes on by one dot of the film, or colour is learned beside its line
            mv=lambda t,k:torch.cat([t[...,k:],t[...,-1:].expand(*t.shape[:-1],k)],-1); q=[t.flip(3) for t in q]; q=[mv(q[0],1),q[1],mv(q[2],2),mv(q[3],1),mv(q[4],2)]; z,u=mv(z.flip(3),1),u.flip(3); by=by*SX
        if rng.random()<.5: q=[t.flip(2) for t in q]; z,u=z.flip(2),u.flip(2); by=by*SY
        if o['fringe'] and rng.random()<.25: on=(rnd(B)<4*o['fringe'])*(q[4].amin((1,2,3))>.99).float(); q[0],q[1]=fringed(q[0],q[1],on,rng); twin=twin&(on<.5)
        if o['aug']:
            on=(rnd(B)<o['aug']).float(); a=(1-on*(1-torch.exp(rnd(B)*math.log(1/.1)-math.log(1/.1))))[:,None,None,None]; mid=q[0].mean((1,2,3),keepdim=True); to=mid+on[:,None,None,None]*(rnd(B,1,1,1)*(1-a)*.9+.02*(1-a)-mid*(1-a)); b_=to-mid*a; sg=torch.where(rnd(B,2)<.3,-1.,1.)[:,:,None,None]; sw=rnd(B)<.3
            q[0]=q[0]*a+b_; q[2]=q[2]*a+b_; z=z*a+b_; u=torch.where(sw[:,None,None,None],u.flip(1),u)*sg*a
            for k in (1,3): t=q[k]; t=torch.where(sw[:,None,None,None],t.flip(1),t)*sg; q[k]=t*a
        return q,(z,u,by,twin)
    t0=time.time(); n=0; n0=0; last=t0; sm=torch.zeros(7,device=DEV); SC=torch.amp.GradScaler('cuda',enabled=DEV=='cuda'); SQ=torch.amp.GradScaler('cuda',enabled=DEV=='cuda',init_scale=2048.); os.makedirs(f"{H_}/{o['out']}",exist_ok=True)
    def save():
        z=dict(zip(NAMES,[e.detach().cpu().clone() for e in E])); f=f"{H_}/{o['out']}/{name}.pt"; torch.save(dict(o=oo,t=o,w=z),f+'.new'); swap(f+'.new',f)
        if o['gan']: torch.save({k:v.cpu() for k,v in Q.state_dict().items()},f+'.critic')
    dx=lambda v:v[...,:,1:]-v[...,:,:-1]; dy=lambda v:v[...,1:,:]-v[...,:-1,:]
    while True:
        n+=1; f=o['begin']+(1-o['begin'])*(time.time()-t0)/60/o['mins']
        if f>=1: break
        fg=(f-o['begin'])/(1-o['begin'])
        lr_=min(1,(f-o['begin'])*30+.02)*(.5+.5*math.cos(math.pi*f))+1e-3
        for g in opt.param_groups: g['lr']=o['lr']*lr_
        if o['opt']=='muon': opt.f=lr_
        (y,c,Y,C,M),(z2,c2,by,twin)=batch(o['b']); drawn=M.amin((1,2,3))>.99        # where M is 0, a real picture says nothing
        if o['crisp'] or o['dark']:
            with torch.no_grad(): Y=torch.where(drawn[:,None,None,None],bolder(Y,o['crisp'],o['dark'],o['faint'],o['paint'],C),Y)
        with torch.autocast(DEV,HALF,enabled=AMX): L,K=m(y,c)
        L,K=L.float(),C if K is None else K.float(); L=toward(L,y,o['step']) if o['step'] else L; Lq,Kq=L,K; L=Y+(L-Y)*M; K=C+(K-C)*F.avg_pool2d(M,2)
        with torch.no_grad(): r=F.avg_pool2d((Y-F.avg_pool2d(Y,9,1,4,count_include_pad=False)).abs(),5,1,2); tw=ends(Y)*(M>.99) if o['tip'] else None; we=1+o['line']*(r/(r+o['faintw'])); we=we if tw is None else we*(1+o['tip']*tw); we=we/we.mean(); wr=torch.where(drawn,1.,o['realw'])[:,None,None,None]; w0,we=we,we*wr          # the answers for real pictures are hardly crisper than the film, so of those only what must not happen is learned: rims, made-up lines, other shades
        d=L-Y; e=2; a1=(ch(d)*we)[...,e:-e,e:-e].mean(); a2=(ch(dx(d))*we[...,1:]).mean()+(ch(dy(d))*we[...,1:,:]).mean(); l=a1+o['grad']*a2+o['low']*(F.avg_pool2d(d,8)**2).mean()
        if o['steep']:        # an edge that is less steep than it should be counts more than one that is too steep
            m_=wr*(torch.ones_like(Y) if tw is None else 1+o['tip']*tw)
            if o['grey']:
                with torch.no_grad(): g_=gauss(Y,2.5); n_=(Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values[:,None,None,None]; gm_=((pool(g_,9)-pool(g_,9,-1)<(10*n_).clamp(max=.05))&(n_>.0006)).float(); m_=m_*(1-gm_)
            def u(a,b): e_=F.relu(b.abs()-a*b.sign()-.004)*(b.abs()>.02); return (e_*m_[...,:e_.shape[2],:e_.shape[3]]).mean()
            l=l+o['steep']*(u(dx(L),dx(Y))+u(dy(L),dy(Y))+.5*u(L[...,2:]-L[...,:-2],Y[...,2:]-Y[...,:-2])+.5*u(L[...,2:,:]-L[...,:-2,:],Y[...,2:,:]-Y[...,:-2,:]))
        if o['thin']:        # each thin line and each narrow gap stands out as much as it should, a faint one counts as much as a strong one
            with torch.no_grad(): hy,wy=hats(Y); lo_=(.02+6*(Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs().flatten(1).median(1).values[:,None,None,None])
            hl,wl=hats(L); l=l+o['thin']*sum((F.relu(p-q-.005)/(p+.06)*(p>lo_)*(M>.99)).mean() for p,q in ((hy,hl),(wy,wl)))
        if o['inv']:        # no line where there is none: in a drawing the answer says so, in a real picture the picture itself
            with torch.no_grad():
                hy2,wy2=[pool(h_,5)*1.1+.006 for h_ in hats(gauss(Y,.7))]; r_=~drawn; tr_=[torch.zeros_like(Y) for _ in range(2)]
                if r_.any():
                    for a_,b_ in zip(tr_,trace(y[r_],o['loose'],.008)): a_[r_]=b_
            real_=r_[:,None,None,None]; most=lambda e_:(e_-.8*F.relu(e_-.15)).mean()        # above .15 a fifth of the push stays
            l=l+o['inv']*sum(most(F.relu(h_-torch.where(real_,b_,a_))) for h_,a_,b_ in zip(hats(gauss(Lq,.7)),(hy2,wy2),tr_))
        if o['mass']:        # Blur keeps the sum of a line's darkness: looked at from far away, a line made crisp is as dark as the blurred one was. So a pale line that got thinner may get darker, but only by that much
            l=l+o['mass']*F.relu((gauss(Lq,4.)-gauss(Y,4.)).abs()-.004).mean()
        if o['rim']:        # nothing goes beyond what lies beside it: no bright rims
            with torch.no_grad(): hi=F.max_pool2d(Y,5,1,2); lo=-F.max_pool2d(-Y,5,1,2)
            l=l+o['rim']*((F.relu(L-hi-.002)+F.relu(lo-L-.002))*w0).mean()
        if o['calm']:        # a flat colour is flat: no trace of the encoder's noise in it
            with torch.no_grad(): q=(F.max_pool2d((Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs(),9,1,4)<.0012).float()*(M>.99)
            l=l+o['calm']*(((dx(L)-dx(Y)).abs()*q[...,1:]).mean()+((dy(L)-dy(Y)).abs()*q[...,1:,:]).mean()+((dx(K)-dx(C)).abs()*F.avg_pool2d(q,2)[...,1:]).mean())
        if o['even']:        # grain is as strong as in the answer, evenly over a wall, a face, a sky: not kept in patches with bare places between them. Dot by dot it can't be known, so its strength is compared, over 24 dots, where nothing else is
            with torch.no_grad(): g_=gauss(Y,2.5); fl_=((pool(g_,9)-pool(g_,9,-1)<.04)&(M>.99)).float(); f4_=F.avg_pool2d(fl_,24,8); vy_=(F.avg_pool2d((Y-gauss(Y,2.))**2*fl_,24,8)/f4_.clamp(min=.2)+2.5e-7).sqrt()
            l=l+o['even']*(((F.avg_pool2d((L-gauss(L,2.))**2*fl_,24,8)/f4_.clamp(min=.2)+2.5e-7).sqrt()-vy_).abs()*(f4_>.5)).mean()
        if o['weak'] and drawn.any(): l=l+o['weak']*faintly(Lq[drawn],Y[drawn])/len(Y)
        if o['back'] and (~drawn).any():        # pictures of films without an answer: the film itself says what is right
            l=l+o['back']*asfilm(Lq[~drawn],y[~drawn]).sum()/(len(y)*(h-12)**2)
        if o['still']:        # The network sees a film folded two by two. The same drawing one dot further has to look the same, or lines shimmer when they move and get steps when they are slanted
            v,u_=((0,1),(1,0),(1,1))[int(rng.integers(0,3))]; j=torch.cat([torch.nonzero(twin)[:,0],torch.nonzero(~twin)[:,0]])[:o['stillb']]; H=h-2; c_=c[j]
            if v: c_=(c_+torch.cat([c_[...,1:,:],c_[...,-1:,:]],2))/2
            if u_: c_=(c_+torch.cat([c_[...,1:],c_[...,-1:]],3))/2
            t=twin[j][:,None,None,None]; to=torch.where(twin[j][:,None],-by[j],torch.tensor([[2*v,2*u_]],device=DEV))        # where a dot of the second picture lies in the first
            with torch.autocast(DEV,HALF,enabled=AMX): L2=m(torch.where(t,z2[j][...,:H,:H],y[j][...,v:v+H,u_:u_+H]),torch.where(t,c2[j][...,:H//2,:H//2],c_[...,:H//2,:H//2]))[0]
            G=2*H-16; at=8+to.expand(len(j),2).long(); ln=torch.arange(G,device=DEV); r1=(at[:,:1]+ln)[:,:,None]; r2=(at[:,1:]+ln)[:,None,:]; cu=lambda t:t[j[:,None,None],0,r1,r2][:,None]; L2=L2.float(); L2=toward(L2,torch.where(t,z2[j][...,:H,:H],y[j][...,v:v+H,u_:u_+H]),o['step']) if o['step'] else L2; p,wj,L2=cu(Lq),cu(w0 if tw is None else w0/(1+o['tip']*tw)),L2[...,8:-8,8:-8]; e_=L2-p
            if o['even'] and o['grey']: wj=wj*(1-cu(gm_)*twin[j][:,None,None,None])        # grain is another one in every picture of a film, so it need not stand still
            a4=(ch(e_)*wj).mean()+.5*((ch(dx(e_))*wj[...,1:]).mean()+(ch(dy(e_))*wj[...,1:,:]).mean()); l=l+o['still']*a4; sm[5]+=(e_.detach().abs()*wj).mean().float()
            if o['two']:        # the second view is also as crisp as the answer, not only like the first one
                Y2,k2,s2=cu(Y),cu(we*M),cu(m_*M); d2=L2-Y2; un=lambda a,b,w:(F.relu(b.abs()-a*b.sign()-.004)*(b.abs()>.02)*w).mean()
                l=l+o['two']*((ch(d2)*k2).mean()+o['grad']*((ch(dx(d2))*k2[...,1:]).mean()+(ch(dy(d2))*k2[...,1:,:]).mean())+.5*o['steep']*(un(dx(L2),dx(Y2),s2[...,1:])+un(dy(L2),dy(Y2),s2[...,1:,:])))
        dk=(K-C)[...,1:-1,1:-1]; a3=(ch(dk)*wr).mean(); l=l+o['col']*(a3+o['lowc']*(F.avg_pool2d(dk,8)**2).mean()+o['l1']*F.avg_pool2d(dk,8).abs().mean())
        if o['colg']:        # edges of colour as steep as those of brightness, or grey and coloured rims stay beside them
            gx_,gy_=(dx(K),dx(C)),(dy(K),dy(C)); l=l+o['colg']*sum((ch(p-q)*wr).mean()+(F.relu(q.abs()-p*q.sign()-.003)*(q.abs()>.015)*wr).mean() for p,q in (gx_,gy_))
        rim=lambda t,k: torch.cat([t[...,:k,:].flatten(),t[...,-k:,:].flatten(),t[...,:k].flatten(),t[...,-k:].flatten()]); l=l+o['edge']*(ch(rim(d,4)).mean()+ch(rim(K-C,2)).mean())
        if o['gan'] and fg>o['ganfrom']*.5:
            U=F.interpolate(y,scale_factor=2,mode='bicubic',align_corners=False)
            y1,x1=int(rng.integers(0,2*h-o['see']+1)),int(rng.integers(0,2*h-o['see']+1));
            if tw is not None and rng.random()<.6:        # more often than not it looks at ends of lines
                v_=F.avg_pool2d(tw.sum(0,keepdim=True),o['see'],8)[0,0]; j_=int(torch.multinomial(v_.flatten()**2+1e-6,1)); y1,x1=8*(j_//v_.shape[1]),8*(j_%v_.shape[1])
            cut=lambda t:t[drawn][...,y1:y1+o['see'],x1:x1+o['see']]; U,YS,LS=cut(U),cut(Y),cut(Lq)
            for p in Q.parameters(): p.requires_grad_(True)
            with torch.autocast(DEV,HALF,enabled=AMX): re,fa=Q(torch.cat([YS,LS.detach()]),torch.cat([U,U])).chunk(2)
            re,fa=re.float(),fa.float(); lq=(F.relu(1-(re-fa.mean())).mean()+F.relu(1+(fa-re.mean())).mean())/2; q_.zero_grad(); SQ.scale(lq).backward(); SQ.step(q_); SQ.update(); sm[3]+=lq.detach()
            if fg>o['ganfrom']:
                for p in Q.parameters(): p.requires_grad_(False)
                with torch.autocast(DEV,HALF,enabled=AMX): fa=Q(LS,U)
                l=l+o['gan']*min(1,(fg-o['ganfrom'])*10)*(F.softplus(-fa.float())).mean()
        if TE:
            with torch.autocast(DEV,HALF,enabled=AMX): TL,TK=told(y,c)
            d_=(Lq-TL)[...,e:-e,e:-e]; w_=w0[...,e:-e,e:-e]; tk=(ch(d_)*w_).mean()+o['grad']*((ch(dx(d_))*w_[...,1:]).mean()+(ch(dy(d_))*w_[...,1:,:]).mean())+o['low']*(F.avg_pool2d(d_,4)**2).mean()+o['col']*ch(Kq-TK)[...,1:-1,1:-1].mean(); l=l+o['teachw']*tk; sm[6]+=tk.detach()
        opt.zero_grad(); SC.scale(l).backward(); SC.unscale_(opt.a if o['opt']=='muon' else opt); norm_=None
        if o['opt']=='muon':        # Muon's own parts aren't known to the scaler: taken back by hand, a step with a number that is none is left out
            s_=SC.get_scale(); ok=True
            for p in opt.p: p.grad.div_(s_)
            ok=bool(torch.isfinite(torch.stack([p.grad.abs().sum() for p in P])).all())
            if ok: torch.nn.utils.clip_grad_norm_(P,1.); opt.step()
            elif DEV=='cuda': SC.update(s_/2)
            if ok and DEV=='cuda' and n%500==0: SC.update(min(s_*2,65536.))
        else: torch.nn.utils.clip_grad_norm_(P,1.); SC.step(opt); SC.update()
        with torch.no_grad(): torch._foreach_lerp_(E,list(plain().values()),1-min(o['ema'],n/(n+10)))
        sm[0]+=a1.detach(); sm[1]+=a2.detach(); sm[2]+=a3.detach(); sm[4]+=1
        if n%20==0 and time.time()-last>o['every']:
            sp=(n-n0)/(time.time()-last); n0=n; sm=sm.cpu().numpy(); print(n,f'{sp:.1f} a second',f'{f:.2f} light {sm[0]/sm[4]*1000:.3f} slope {sm[1]/sm[4]*1000:.3f} colour {sm[2]/sm[4]*1000:.3f} critic {sm[3]/sm[4]:.3f} still {sm[5]/sm[4]*1000:.3f}'+(f' told {sm[6]/sm[4]*1000:.3f}' if TE else ''),flush=True); sm=torch.zeros(7,device=DEV); last=time.time(); save(); tune(o,name)
    save(); print('done',n,flush=True)
if __name__=='__main__': main()
