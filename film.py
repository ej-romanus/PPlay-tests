# film.py NAME k=v ... : trains PPlay's network that enlarges films and gives them a colour for each dot. teach.py lets large ones answer first (kt, kl)
import sys,os,time,math,threading,queue,numpy as np,torch,torch.nn.functional as F
from concurrent.futures import ThreadPoolExecutor
H_=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H_); import t2; t2.ZERO=True
DEV=os.environ.get('DEV') or ('cuda' if torch.cuda.is_available() else 'mps' if torch.backends.mps.is_available() else 'cpu'); HALF=torch.float16 if DEV=='cuda' else torch.bfloat16
FILMS=['cosmos','nocturne','chimera','elfuente','sol','sparks','meridian','draw']; SHAPE={'y':(88,88),'c':(2,44,44),'Y':(176,176),'C':(2,88,88),'T':(2,88,88),'U':(176,176)}
class Small(torch.nn.Module):
    """ArtCNN C4F16's shape, light only: what the graphics chip draws where no neural engine is free"""
    def __init__(s,f=16):
        super().__init__(); s.c=torch.nn.ModuleList([torch.nn.Conv2d(1,f,3)]+[torch.nn.Conv2d(f,f,3) for _ in range(5)]+[torch.nn.Conv2d(f,4,3)])
    def forward(s,x,c=None):
        p=lambda x:F.pad(x,(1,1,1,1),mode='replicate'); a=x=s.c[0](p(x))
        for i in range(1,6):
            x=s.c[i](p(x))
            if i<5: x=F.relu(x)
        return F.pixel_shuffle(s.c[6](p(x+a)),2),None
def make(o): return Small(o['f']) if o['mode']=='A' else t2.make(o)
class Data:
    """folders of pieces joined by +, read as they are needed"""
    def __init__(s,names,kinds,hold,few=1.):
        s.p=[]; f=[]
        for n in names.split('+'):
            a=f'{H_}/{n}.all'; q=np.load(a+'/f.npy'); bad=[k for k in kinds if os.path.getsize(f'{a}/{t2.kept(k)}')!=len(q)*2*int(np.prod(SHAPE[k]))]; assert not bad,f'{a}: {bad} have the wrong size, pack again'; s.p.append({k:np.memmap(f'{a}/{t2.kept(k)}',np.int16,'r',shape=(len(q),*SHAPE[k])) for k in kinds}); f.append(q)
        s.at=np.cumsum([0]+[len(q) for q in f]); s.f=np.concatenate(f); s.kinds=kinds; h=[FILMS.index(x) for x in hold.split(',') if x]; no=np.isin(s.f,h); n=np.bincount(s.f,minlength=8).astype(float)
        w=np.maximum(n,1)**-.4; w[7]*=few; w=w[s.f]*~no; s.w=np.cumsum(w/w.sum()); s.held=np.flatnonzero(no)
    def get(s,i):
        i=np.asarray(i); o={}; b=np.searchsorted(s.at,i,side='right')-1
        for k in s.kinds: o[k]=torch.from_numpy(np.stack([s.p[q][k][j-s.at[q]] for q,j in zip(b,i)]))
        return o
_S={}
def tight(n,m,first):      # as PPlay does it: the network's picture with Kaiser's window of three dots, the original with a fitted curve of six
    if (n,m,first) not in _S:
        by=n/m; w=max(1,by); R=3 if first else 6; W=np.zeros((m,n),np.float32); a=np.load(H_+'/light6_4.npy')
        for i in range(m):
            at=(i+.5)*by-.5; k=np.arange(int(np.ceil(at-R*w)),int(np.floor(at+R*w))+1); x=np.abs(k-at)/w
            v=np.where(x<3,np.sinc(1.04*x)*np.i0(4*np.sqrt(np.maximum(0,1-(x/3)**2))),0) if first else sum(a[j]*np.cos(np.pi*j*x/6) for j in range(8)); np.add.at(W[i],np.clip(k,0,n-1),v/v.sum())
        _S[n,m,first]=torch.tensor(W,device=DEV)
    return _S[n,m,first]
def sized(x,n,first): W=tight(x.shape[-1],n,first); return W@x@W.T
def main():
    name=sys.argv[1]; o=dict(data='d1',start='',new='',hold='sol,sparks,meridian',mins=20.,b=64,crop=86,lr=2.5e-4,big=.1,small=1.,low=20.,any=1,col=.4,lowc=60.,l1=.6,aug=.35,flat=2,edge=.12,kt=0.,kl=0.,seed=1,clip=1.,ema=.999,every=60.,draw=.7,warm=.03,T=6,comp=0)
    for a in sys.argv[2:]: k,v=a.split('=',1); o[k]=type(o[k])(v)
    torch.manual_seed(o['seed']); rng=np.random.default_rng(o['seed']); torch.backends.cudnn.benchmark=True
    if DEV=='cpu': torch.set_num_threads(int(os.environ.get('T','4')))
    if o['start']: d=torch.load(f"{H_}/n/{o['start']}.pt",map_location='cpu'); oo=d['o']; m=make(oo); m.load_state_dict(d['w'])
    else: oo=dict(mode='J',k=2,**{k:int(v) for k,v in (x.split(':') for x in o['new'].split(','))}); m=t2.make(oo)      # new=f:192,l:16,skip:2
    m=m.to(DEV).to(memory_format=torch.channels_last); P=list(m.parameters()); E=[p.detach().clone() for p in P]; opt=torch.optim.Adam(P,o['lr'],betas=(.9,.99),**(dict(fused=True) if DEV=='cuda' else {})); SC=torch.amp.GradScaler('cuda',enabled=DEV=='cuda')
    kinds='ycYC'+('T' if o['kt'] else '')+('U' if o['kl'] else ''); D=Data(o['data'],kinds,o['hold'],o['draw']); print(name,o,oo,f"{sum(p.numel() for p in P)/getattr(m,'k',1)**2/1000:.0f} thousand sums a dot, {len(D.f)} pieces, {len(D.held)} held, {DEV}",flush=True)
    Q=queue.Queue(12); R=np.random.default_rng(o['seed']+77)
    def ahead():
        with ThreadPoolExecutor(o['T']) as p:
            js=[]
            while True:
                while len(js)<o['T']: i=np.sort(np.searchsorted(D.w,R.random(o['b'])).clip(0,len(D.f)-1)); js.append(p.submit(lambda i=i:{k:(v.pin_memory() if DEV=='cuda' else v) for k,v in D.get(i).items()}))
                Q.put(js.pop(0).result())
    threading.Thread(target=ahead,daemon=True).start()
    def real(d,y0,s,h):
        g=lambda t,sc,of:(t.float()-of)/sc; q={'y':g(d['y'][:,y0:y0+h,s:s+h],876,64)[:,None],'c':g(d['c'][:,:,y0//2:(y0+h)//2,s:s+h//2],896,512),'Y':g(d['Y'][:,2*y0:2*(y0+h),2*s:2*(s+h)],876,64)[:,None],'C':g(d['C'][:,:,y0:y0+h,s:s+h],896*16,512*16)}
        if 'T' in d: q['T']=g(d['T'][:,:,y0:y0+h,s:s+h],896*16,512*16)
        if 'U' in d: q['U']=g(d['U'][:,2*y0:2*(y0+h),2*s:2*(s+h)],876*16,64*16)[:,None]
        return q
    def batch():
        d={k:v.to(DEV,non_blocking=True) for k,v in Q.get().items()}; h=o['crop']; B=o['b']; fl=int(rng.integers(2)); up=int(rng.integers(2)); y0=int(rng.integers(0,(88-h)//2+1))*2
        # Colour lies on the left dot of two. A mirrored piece is cut one dot later, so that it does there as well: with h even, dot s+h-1-2k of light and colour s+h/2-1-k are the same place for s=1
        q=real(d,y0,fl,h) if fl==0 or h<88 else None; q={k:v.flip(3) for k,v in q.items()} if fl else q; q={k:v.flip(2) for k,v in q.items()} if up else q; r=lambda *k:torch.rand(*k,device=DEV)
        if o['aug']:      # fainter and elsewhere between dark and bright, and other colours
            on=(r(B)<o['aug']).float(); a=1-on*(1-torch.exp(r(B)*math.log(1/.04)-math.log(1/.04))); mid=q['y'].mean((1,2,3)); b_=(mid+on*(r(B)*(1-a)*.9+.02*(1-a)-mid*(1-a))-mid*a)[:,None,None,None]; a=a[:,None,None,None]; sw=(r(B)<.3)[:,None,None,None]; sg=torch.where(r(B,2)<.3,-1.,1.)[:,:,None,None]
            for k in q: q[k]=torch.where(sw,q[k].flip(1),q[k])*sg*a if k in 'cCT' else q[k]*a+b_
        if o['flat']:      # calm places, whose right answer is known: nearly one colour, or a slope as in a sky
            n=o['flat']*max(1,B//16); base=torch.cat([r(n,1)**1.5,(r(n,2)-.5)*.5*(r(n,1)<.4)+torch.randn(n,2,device=DEV)*.006],1); k_=(r(n,3,2)-.5)*torch.tensor([.3,.06,.06],device=DEV)[None,:,None]*(r(n,1,1)<.6); wv=torch.randn(n,3,device=DEV)*torch.tensor([.02,.006,.006],device=DEV); ph=r(n,3)*6
            def mk(N,step,x0,y1,parts):
                yy=(torch.arange(N,device=DEV)*step+y1)[:,None]/h; xx=(torch.arange(N,device=DEV)*step+x0)[None]/h; return torch.stack([base[:,c,None,None]+k_[:,c,0,None,None]*yy+k_[:,c,1,None,None]*xx+wv[:,c,None,None]*torch.sin(3*(xx+yy)+ph[:,c,None,None]) for c in parts],1)
            q['y'][:n]=torch.round(mk(h,1,0,0,[0])*219)/219; q['c'][:n]=torch.round(mk(h//2,2,0,.5,[1,2])*224)/224; Y=mk(2*h,.5,-.25,-.25,[0]); C=mk(h,1,0,0,[1,2])
            for k in q:
                if k in 'YU': q[k][:n]=Y
                if k in 'CT': q[k][:n]=C
        return q
    ch=lambda d:(torch.sqrt(d*d+1e-6)-1e-3).mean(); amp=lambda:torch.autocast(DEV,HALF,enabled=DEV!='mps'); t0=time.time()
    fast=torch.compile(m) if o['comp'] else m
    def save():
        w=dict(zip([k for k,_ in m.named_parameters()],[e.detach().cpu().clone() for e in E])); f=f'{H_}/n/{name}.pt'; torch.save(dict(o=oo,w=w,t=o),f+'.new'); os.replace(f+'.new',f)
    hs=np.random.default_rng(5).choice(D.held,min(384,len(D.held)),replace=False) if len(D.held) else []
    def check():      # how close to the films it never sees: light and colour in dB, each piece for itself
        if not len(hs): return ''
        keep=[p.detach().clone() for p in P]; a=[[],[]]
        with torch.no_grad():
            [p.copy_(e) for p,e in zip(P,E)]
            for i in range(0,len(hs),32):
                q=real({k:v.to(DEV) for k,v in D.get(np.sort(hs[i:i+32])).items()},0,0,86)
                with amp(): L,K=m(q['y'],q['c'])
                for j,(p,t) in enumerate(((None if L is None else sized(L.float(),108,True),sized(q['Y'],108,False)),(K,q['C']))):
                    if p is not None: a[j]+=(-10*torch.log10(((p.float()-t)[...,8:-8,8:-8]**2).mean((1,2,3)).clamp(min=1e-7))).tolist()
            [p.copy_(e) for p,e in zip(P,keep)]
        return ' | unseen films: '+' '.join(f'{w} {np.mean(v):.3f} dB' for w,v in zip(('light','colour'),a) if v)
    print('before'+check(),flush=True); t0=last=time.time(); n=n0=0; sm=torch.zeros(2,device=DEV)
    while True:
        f=(time.time()-t0)/60/o['mins']
        if f>=1: break
        n+=1
        for g in opt.param_groups: g['lr']=o['lr']*(min(1,f/o['warm']+.02)*(.5+.5*math.cos(math.pi*f))+1e-3)
        q=batch(); h=o['crop']; y,c,Y,C=(q[k] for k in 'ycYC')
        with amp(): L,K=fast(y,c)
        l=0
        if L is not None:
            L=L.float(); r=[1.26,1.575,1.9][int(rng.choice(3,p=[.6,.25,.15]))] if o['any'] else 1.26; N=int(h*r); p,s=sized(L,N,True),sized(Y,N,False); d=(p-s)[...,10:-10,10:-10]; g=(L-Y)[...,2:-2,2:-2]; a1=o['big']*ch(g)+o['small']*ch(d); l=l+a1+o['low']*(F.avg_pool2d(g,8)**2).mean(); sm[0]+=a1.detach()
            if o['kl']: V=q['U']; l=(1-o['kl'])*l+o['kl']*(o['big']*ch((L-V)[...,2:-2,2:-2])+o['small']*ch((p-sized(V,N,False))[...,10:-10,10:-10]))
        if K is not None:
            K=K.float(); d=(K-C)[...,1:-1,1:-1]; a2=ch(d); l=l+o['col']*(a2+o['lowc']*(F.avg_pool2d(d,8)**2).mean())*(1-o['kt']); sm[1]+=a2.detach(); T=C*(1-o['kt'])+q['T']*o['kt'] if o['kt'] else C
            if o['kt']: l=l+o['col']*o['kt']*ch((K-q['T'])[...,1:-1,1:-1])
            if o['l1']: l=l+o['l1']*F.avg_pool2d(K-T,8).abs().mean()
        if o['edge']:      # the outermost dots, where zeros lie beside the picture
            rim=lambda t,n:torch.cat([t[...,:n,:].flatten(),t[...,-n:,:].flatten(),t[...,:n].flatten(),t[...,-n:].flatten()]); l=l+o['edge']*((ch(rim(L-Y,4)) if L is not None else 0)+(ch(rim(K-C,2)) if K is not None else 0))
        opt.zero_grad(set_to_none=True); SC.scale(l).backward(); SC.unscale_(opt); torch.nn.utils.clip_grad_norm_(P,o['clip']); SC.step(opt); SC.update()
        with torch.no_grad(): torch._foreach_lerp_(E,P,1-min(o['ema'],n/(n+10)))
        if time.time()-last>o['every']:
            k=n-n0; v=(sm/k*1000).tolist(); dt=time.time()-last; save(); print(f"{time.strftime('%H:%M')} {f:.2f} step {n}, {k*o['b']/dt:.0f} pieces/s, waiting {Q.qsize()} | light {v[0]:.3f} colour {v[1]:.3f}"+check()+(f" | {torch.cuda.max_memory_allocated()/1e9:.1f} GB" if DEV=='cuda' else ''),flush=True); sm.zero_(); n0=n; last=time.time()
            if not math.isfinite(v[0]+v[1]): print('broken: take a smaller lr'); break
    save(); print('done',n,f'{time.time()-t0:.0f}s'+check(),flush=True)
if __name__=='__main__': main()
