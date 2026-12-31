# tr.py name k=v ... : trains PPlay's network for anime. Starts from the one for films. Data: folders of pieces that make.py wrote, joined by "+" (name:weight)
import sys,os,glob,time,math,numpy as np,torch,torch.nn as nn,torch.nn.functional as F
AMX='amx_bf16' in open('/proc/cpuinfo').read(); H_=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H_); import t2
def load(names,held=0):
    """All pieces lie in one file for each kind, which the system reads as it needs them: they are more than fits into memory."""
    A=[]; W=[]
    for one in names.split('+'):
        n,_,w=one.partition(':'); fs=[f for f in sorted(glob.glob(f'{H_}/{n}/*.npz')) if not f.endswith('.tmp.npz')]; at=f'{H_}/{n}.all'; mark=f'{at}/{len(fs)}'
        if not os.path.exists(mark):
            os.makedirs(at,exist_ok=True); out={k:open(f'{at}/{k}.bin','wb') for k in 'ycYCM'}; c=0
            for f in fs:
                try: z=np.load(f); z={k:z[k] for k in z.files}
                except Exception: continue
                for k in z: out[k].write(z[k].astype(np.uint8 if k=='M' else np.int16).tobytes())
                c+=len(z['y'])
            for q in out.values(): q.close()
            open(mark,'w').write(str(c))
        c=int(open(mark).read()); S={'y':(96,96),'c':(2,48,48),'Y':(192,192),'C':(2,96,96)}
        A.append({k:np.memmap(f'{at}/{k}.bin',np.int16,'r',shape=(c,*S[k])) for k in S}); real=os.path.exists(f'{at}/M.bin') and os.path.getsize(f'{at}/M.bin')>0; A[-1]['M']=np.memmap(f'{at}/M.bin',np.uint8,'r',shape=(c,192,192)) if real else None; W.append(np.full(c,float(w or 1)/max(c,1)))
    s=sum(x.sum() for x in W); at=np.cumsum([0]+[len(x) for x in W])
    class All:
        def __init__(q,k): q.k=k
        def __getitem__(q,i): i=np.asarray(i); r=np.searchsorted(at,i,side='right')-1; return torch.from_numpy(np.stack([np.full((192,192),255,np.uint8) if A[a][q.k] is None else (np.minimum(A[a]['M'][n-at[a]],250) if q.k=='M' else A[a][q.k][n-at[a]]) for a,n in zip(r,i)]))
    return {k:All(k) for k in 'ycYCM'},np.concatenate(W)/s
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
def bolder(Y,crisp,dark):
    """the answer with lines that are crisper and darker than a real drawing has them, for the bold end of the slider. Nothing goes beyond what lies beside it, so no halos; what is soft or faint stays"""
    X=F.pad(Y,(4,)*4,mode='replicate'); hi=F.max_pool2d(X,5,1); lo=-F.max_pool2d(-X,5,1); hi,lo=hi[...,2:-2,2:-2],lo[...,2:-2,2:-2]
    g=torch.exp(-torch.arange(-2.,3.)**2/2/1.1**2); g=g/g.sum(); b=F.conv2d(F.conv2d(X[...,2:-2,2:-2],g[None,None,None]),g[None,None,:,None]); u=((hi-lo-.06)/.1).clamp(0,1)
    u=u*((torch.maximum((X[...,4:-4,5:-3]-X[...,4:-4,3:-5]).abs(),(X[...,5:-3,4:-4]-X[...,3:-5,4:-4]).abs())/(hi-lo+1e-3)-.25)/.25).clamp(0,1)        # steep already: a line, not a shade
    Z=torch.minimum(torch.maximum(Y+crisp*u*(Y-b),lo),hi)
    if dark: X=F.pad(Z,(8,)*4,mode='replicate'); bg=-F.max_pool2d(-F.max_pool2d(X,9,1),9,1); k=bg-Z; Z=torch.where(k>.08,(Z-dark*(k-.08)).clamp(min=0.).minimum(Z),Z)
    return Z
def main():
    name=sys.argv[1]; o=dict(data='d1',mins=20.,b=16,lr=4e-4,start='s2',f=48,l=5,edge=.12,line=3.,grad=.5,low=20.,lowc=60.,col=.4,l1=.6,gan=0.,ganfrom=.3,seed=1,flat=2,aug=.35,crop=96,out='n',ema=.999,scr=0,steep=0.,see=64,crit='',power=1.,every=60.,crisp=0.,dark=0.,calm=0.)
    for a in sys.argv[2:]: k,v=a.split('=',1); o[k]=type(o[k])(v)
    T=int(os.environ.get('T','4')); torch.set_num_threads(T); torch.manual_seed(o['seed']); rng=np.random.default_rng(o['seed']); t2.ZERO=True
    D_,w=load(o['data']); N=len(w); cw=np.cumsum(w); print(name,o,N,'pieces',flush=True)
    if o['start']:
        d=torch.load(f"{H_}/{o['out']}/{o['start']}.pt",map_location='cpu'); m=make(d['o']); m.load_state_dict(d['w']); oo=d['o']
    else: oo=dict(mode='J',f=o['f'],l=o['l'],k=2); m=make(oo)
    m=m.to(memory_format=torch.channels_last); P=list(m.parameters()); opt=torch.optim.Adam(P,o['lr'],betas=(.9,.99)); E=[p.detach().clone() for p in P]
    if o['gan']: Q=Critic(); q_=torch.optim.Adam(Q.parameters(),2e-4,betas=(.5,.99))
    ch=lambda d:torch.sqrt(d*d+1e-6)-1e-3
    S=96; h=o['crop']
    def batch(B):
        i=np.searchsorted(cw,rng.random(B)*cw[-1]).clip(0,N-1); D={k:v[i] for k,v in D_.items()}; i=slice(None); y0=int(rng.integers(0,(S-h)//2+1))*2; x0=int(rng.integers(0,(S-h)//2+1))*2
        y=(D['y'][i,y0:y0+h,x0:x0+h].float()-64)/876; c=(D['c'][i,:,y0//2:(y0+h)//2,x0//2:(x0+h)//2].float()-512)/896; Y=(D['Y'][i,2*y0:2*(y0+h),2*x0:2*(x0+h)].float()/8-64)/876; C=(D['C'][i,:,y0:y0+h,x0:x0+h].float()/8-512)/896; q=[y[:,None],c,Y[:,None],C,D['M'][i,2*y0:2*(y0+h),2*x0:2*(x0+h)].float()[:,None]/255]
        if rng.random()<.5: q=[t.flip(3) for t in q]        # colour lies on the left dot, so mirrored it is off by one: small, and the film network learned with it too
        if rng.random()<.5: q=[t.flip(2) for t in q]
        if o['aug']:
            on=(torch.rand(B)<o['aug']).float(); a=(1-on*(1-torch.exp(torch.rand(B)*math.log(1/.1)-math.log(1/.1))))[:,None,None,None]; mid=q[0].mean((1,2,3),keepdim=True); to=mid+on[:,None,None,None]*(torch.rand(B,1,1,1)*(1-a)*.9+.02*(1-a)-mid*(1-a)); b_=to-mid*a; sg=torch.where(torch.rand(B,2)<.3,-1.,1.)[:,:,None,None]; sw=torch.rand(B)<.3
            q[0]=q[0]*a+b_; q[2]=q[2]*a+b_
            for k in (1,3): t=q[k]; t=torch.where(sw[:,None,None,None],t.flip(1),t)*sg; q[k]=t*a
        return q
    t0=time.time(); n=0; last=t0; sm=np.zeros(5); os.makedirs(f"{H_}/{o['out']}",exist_ok=True)
    def save():
        z=dict(zip([k for k,_ in m.named_parameters()],[e.clone() for e in E])); f=f"{H_}/{o['out']}/{name}.pt"; torch.save(dict(o=oo,t=o,w=z),f+'.new'); os.replace(f+'.new',f)
    dx=lambda v:v[...,:,1:]-v[...,:,:-1]; dy=lambda v:v[...,1:,:]-v[...,:-1,:]
    while True:
        n+=1; f=(time.time()-t0)/60/o['mins']
        if f>=1: break
        for g in opt.param_groups: g['lr']=o['lr']*(min(1,f*30+.02)*(.5+.5*math.cos(math.pi*f))+1e-3)
        y,c,Y,C,M=batch(o['b']); drawn=M.amin((1,2,3))>.99        # where M is 0, a real picture says nothing
        if o['crisp'] or o['dark']:
            with torch.no_grad(): Y=torch.where(drawn[:,None,None,None],bolder(Y,o['crisp'],o['dark']),Y)
        with torch.autocast('cpu',torch.bfloat16,enabled=AMX): L,K=m(y,c)
        L,K=L.float(),C if K is None else K.float(); Lq=L; L=Y+(L-Y)*M; K=C+(K-C)*F.avg_pool2d(M,2)
        with torch.no_grad(): r=F.avg_pool2d((Y-F.avg_pool2d(Y,9,1,4,count_include_pad=False)).abs(),5,1,2); we=1+o['line']*(r/(r+.03)); we=we/we.mean()
        d=L-Y; e=2; a1=(ch(d)*we)[...,e:-e,e:-e].mean(); a2=(ch(dx(d))*we[...,1:]).mean()+(ch(dy(d))*we[...,1:,:]).mean(); l=a1+o['grad']*a2+o['low']*(F.avg_pool2d(d,8)**2).mean()
        if o['steep']:        # an edge that is less steep than it should be counts more than one that is too steep
            u=lambda a,b: (F.relu(b.abs()-a*b.sign()-.004)*(b.abs()>.02)).mean()
            l=l+o['steep']*(u(dx(L),dx(Y))+u(dy(L),dy(Y))+.5*u(L[...,2:]-L[...,:-2],Y[...,2:]-Y[...,:-2])+.5*u(L[...,2:,:]-L[...,:-2,:],Y[...,2:,:]-Y[...,:-2,:]))
        if o['calm']:        # a flat colour is flat: no trace of the encoder's noise in it
            with torch.no_grad(): q=(F.max_pool2d((Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs(),9,1,4)<.0012).float()*(M>.99)
            l=l+o['calm']*((dx(L).abs()*q[...,1:]).mean()+(dy(L).abs()*q[...,1:,:]).mean()+(dx(K).abs()*F.avg_pool2d(q,2)[...,1:]).mean())
        dk=(K-C)[...,1:-1,1:-1]; a3=ch(dk).mean(); l=l+o['col']*(a3+o['lowc']*(F.avg_pool2d(dk,8)**2).mean()+o['l1']*F.avg_pool2d(dk,8).abs().mean())
        rim=lambda t,k: torch.cat([t[...,:k,:].flatten(),t[...,-k:,:].flatten(),t[...,:k].flatten(),t[...,-k:].flatten()]); l=l+o['edge']*(ch(rim(d,4)).mean()+ch(rim(K-C,2)).mean())
        if o['gan'] and f>o['ganfrom']*.5:
            U=F.interpolate(y,scale_factor=2,mode='bicubic',align_corners=False)
            y1,x1=int(rng.integers(0,2*h-o['see']+1)),int(rng.integers(0,2*h-o['see']+1)); cut=lambda t:t[drawn][...,y1:y1+o['see'],x1:x1+o['see']]; U,YS,LS=cut(U),cut(Y),cut(Lq)
            for p in Q.parameters(): p.requires_grad_(True)
            with torch.autocast('cpu',torch.bfloat16,enabled=AMX): re,fa=Q(YS,U),Q(LS.detach(),U)
            re,fa=re.float(),fa.float(); lq=(F.relu(1-(re-fa.mean())).mean()+F.relu(1+(fa-re.mean())).mean())/2; q_.zero_grad(); lq.backward(); q_.step(); sm[3]+=float(lq)
            if f>o['ganfrom']:
                for p in Q.parameters(): p.requires_grad_(False)
                with torch.autocast('cpu',torch.bfloat16,enabled=AMX): fa=Q(LS,U)
                l=l+o['gan']*min(1,(f-o['ganfrom'])*10)*(F.softplus(-fa.float())).mean()
        opt.zero_grad(); l.backward(); torch.nn.utils.clip_grad_norm_(P,1.); opt.step()
        with torch.no_grad(): torch._foreach_lerp_(E,P,1-min(o['ema'],n/(n+10)))
        sm[:3]+=float(a1),float(a2),float(a3); sm[4]+=1
        if time.time()-last>o['every']: print(n,f'{f:.2f} light {sm[0]/sm[4]*1000:.3f} slope {sm[1]/sm[4]*1000:.3f} colour {sm[2]/sm[4]*1000:.3f} critic {sm[3]/sm[4]:.3f}',flush=True); sm[:]=0; last=time.time(); save()
    save(); print('done',n,flush=True)
if __name__=='__main__': main()
