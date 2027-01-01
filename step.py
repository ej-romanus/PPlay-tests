# step.py : one whole step of learning as a fixed row of work for the graphics card. Nothing in it asks the processor, all shapes and places stay the same: so the card can record it once (torch.cuda.graph) and repeat it with a single call.
#   s=Step(o,p.T,p.R,DEV,H_); then for each step p.tick(); s(f)   with f = how much of the time is over, 0..1. s.sums() gives the numbers for the printed line, s.save(name) writes the weights.
#   tr16.py is the program around it. graph=0 runs the very same code call by call. own=1 takes the losses from kernels.py (one kernel instead of hundreds of small ones), own=0 from here.
import os,math,threading,collections,torch,torch.nn as nn,torch.nn.functional as F
import t2,tr15 as V
from tr15 import gauss,pool,hats,asfilm,faintly,toward
ch=lambda d:torch.sqrt(d*d+1e-6)-1e-3
dx=lambda v:v[...,:,1:]-v[...,:,:-1]
dy=lambda v:v[...,1:,:]-v[...,:-1,:]
rim=lambda t,k:torch.cat([t[...,:k,:].flatten(),t[...,-k:,:].flatten(),t[...,:k].flatten(),t[...,-k:].flatten()])
one=lambda t:t[:,None,None,None]
grain=lambda Y:(Y-F.avg_pool2d(Y,3,1,1,count_include_pad=False)).abs()
mid=lambda t:t.flatten(1).median(1).values[:,None,None,None]
def first(on):
    """the places where `on` is true, in order, then the others: sorting without a sort"""
    a=on.long(); n=a.sum(); at=torch.where(on,a.cumsum(0)-1,n+(1-a).cumsum(0)-1); return torch.empty_like(at).scatter_(0,at,torch.arange(len(at),device=at.device)),n
class Flat:
    """All numbers of a network in one long row, the parts are windows into it. So Adam, the clip and the running mean are a few calls and not a few for each layer."""
    def __init__(s,P,dev,betas,clip=0.,scale=65536.):
        s.P=P; n=sum(p.numel() for p in P); s.w=torch.empty(n,device=dev); a=0; s.betas,s.clip=betas,clip
        with torch.no_grad():
            for p in P:        # filters lie as the card reads them: colour (here: the layer's inputs) last
                w=s.w[a:a+p.numel()]; a+=p.numel(); o=p.detach().to(dev); q=w.view(p.shape[0],*p.shape[2:],p.shape[1]).permute(0,3,1,2) if p.ndim==4 else w.view(p.shape); q.copy_(o); p.data=q
        s.m,s.v=torch.zeros_like(s.w),torch.zeros_like(s.w); s.t=torch.zeros((),device=dev); s.scale=torch.tensor(float(scale),device=dev); s.good=torch.zeros((),device=dev); s.lost=torch.zeros((),device=dev)
    @staticmethod
    def row(G): return torch.cat([(g.permute(0,2,3,1) if g.ndim==4 else g).reshape(-1) for g in G])
    @torch.no_grad()
    def step(s,G,lr):
        """G: gradients times s.scale. A step with a number that is none changes nothing, and the scale halves; after 2000 good ones it doubles, as in GradScaler"""
        g=s.row(G)/s.scale; n=(g*g).sum().sqrt(); ok=torch.isfinite(n); on=ok.float(); b1,b2=s.betas
        if s.clip: g=g*(s.clip/(n+1e-6)).clamp(max=1.)
        g=torch.where(ok,g,0.); s.t+=on; s.m.lerp_(g,on*(1-b1)); s.v.mul_(1-on*(1-b2)).add_(g*g*(1-b2))
        t=s.t.clamp(min=1); s.w.sub_(s.m/((s.v/(1-b2**t)).sqrt_()+1e-8)*(lr*on/(1-b1**t)))
        s.good.add_(1).mul_(on); up=(s.good>=2000).float(); s.scale.mul_((1+up)*(.5+.5*on)).clamp_(1,2**24); s.good.mul_(1-up); s.lost+=1-on
class Judge:
    """tr15's Critic with its numbers in one row; the same names in the file"""
    def __init__(s,sd,dev):
        s.K=[f'n.{2*i}' for i in range(6)]; s.st=(1,2,1,2,1,1); s.P=[]
        s.sd=sd; s.u=[sd[k+'.parametrizations.weight.0._u'].to(dev).float().clone() for k in s.K]; s.v=[sd[k+'.parametrizations.weight.0._v'].to(dev).float().clone() for k in s.K]
        for k in s.K: s.P+=[sd[k+'.parametrizations.weight.original'].to(dev).clone(),sd[k+'.bias'].to(dev).clone()]
        s.f=Flat(s.P,dev,(.5,.99),scale=2048.); s.P=[p.requires_grad_(True) for p in s.P]
    def filters(s,grad):
        """each layer's filters divided by how much they can enlarge at most (spectral norm), one turn of the search for it each time"""
        o=[]
        for i in range(6):
            w=s.P[2*i]; w=w if grad else w.detach(); M=w.flatten(1)
            with torch.no_grad(): D=M.detach(); u=F.normalize(torch.mv(D,s.v[i]),dim=0,eps=1e-12); v=F.normalize(torch.mv(D.T,u),dim=0,eps=1e-12); s.u[i].copy_(u); s.v[i].copy_(v)
            b=s.P[2*i+1]; o.append((w/torch.dot(u,torch.mv(M,v)),b if grad else b.detach()))
        return o
    def __call__(s,W,L,up):
        x=torch.cat([L*4-2,(L-up)*8],1)
        for i,(w,b) in enumerate(W):
            x=F.conv2d(x,w,b,s.st[i],1)
            if i<5: x=F.leaky_relu(x,.2)
        return x
    def state(s):
        for i,k in enumerate(s.K):
            for a,t in (('.parametrizations.weight.0._u',s.u[i]),('.parametrizations.weight.0._v',s.v[i]),('.parametrizations.weight.original',s.P[2*i]),('.bias',s.P[2*i+1])): s.sd[k+a]=t.detach().cpu().contiguous().clone()
        return s.sd
def fill(o):
    """tr15's list of options with what a step needs"""
    return dict(dict(data='d1',mins=20.,b=16,lr=4e-4,start='s2',f=48,l=5,edge=.12,line=3.,grad=.5,low=20.,lowc=60.,col=.4,l1=.6,gan=0.,ganfrom=.3,seed=1,flat=2,aug=.35,fringe=0.,crop=96,out='n',ema=.999,scr=0,steep=0.,see=64,crit='',power=1.,every=60.,crisp=0.,dark=0.,calm=0.,rim=0.,faint=0,still=0.,stillb=8,paint=1,tip=0.,thin=0.,faintw=.03,inv=0.,mass=0.,colg=0.,realw=1.,begin=0.,loose=2.2,two=0.,grey=0,even=0.,back=0.,weak=0.,step=0,rsteep=1.,teach='',teachw=1.,opt='adam',rep=0.,mlr=.02,graph=1,own=1,room=0.,use=6.),**o)
class Step:
    def __init__(s,o,T,R,dev,root='.',run=None):
        t2.ZERO=True; V.DEV=dev; s.o=fill(o); s.T,s.R,s.dev,s.root=T,R,dev,root; o=s.o; s.cuda=str(dev).startswith('cuda'); s.b,s.h=o['b'],o['crop']; torch.backends.cudnn.benchmark=True
        s.amp=lambda:torch.autocast('cuda',torch.float16) if s.cuda else torch.autocast('cpu',torch.bfloat16,enabled=V.AMX)
        if o['start']: d=torch.load(f"{root}/{o['out']}/{o['start']}.pt",map_location='cpu'); m=V.make(d['o']); m.load_state_dict(d['w']); s.oo=d['o']
        else: s.oo=dict(mode='J',f=o['f'],l=o['l'],k=2); m=V.make(s.oo)
        if o['rep']:        # each layer's numbers come from two smaller layers one after the other while it learns, and are put together when it is saved
            r=t2.make(dict(s.oo,rep=o['rep'])); own=dict(m.named_parameters())
            with torch.no_grad():
                for k,p in r.named_parameters():
                    if k in own: p.copy_(own[k])
                    elif k.endswith('.v') or k.endswith('.one'): p.zero_()
            m=r
        s.m=m=m.to(dev); s.P=list(m.parameters()); s.f=Flat(s.P,dev,(.9,.99),1.); s.names=list(s.plain()); s.E=s.now().clone()
        s.mu=None
        if o['opt']=='muon': s.mu=t2.Muon(m,o['mlr'],o['lr']); o['graph']=0        # works, but call by call
        s.TE=[]
        for t in filter(None,o['teach'].split('+')): d=torch.load(f"{root}/{o['out']}/{t}.pt",map_location='cpu'); q=V.make(d['o']); q.load_state_dict(d['w']); s.TE.append(q.to(dev).to(memory_format=torch.channels_last).eval().requires_grad_(False))
        s.q=None
        if o['gan']:
            f=f"{root}/{o['out']}/{o['start']}.pt.critic"; s.q=Judge(torch.load(f,map_location='cpu') if os.path.exists(f) else V.Critic().state_dict(),dev)
        s.lr=torch.zeros((),device=dev); s.gw=torch.zeros((),device=dev); s.n=torch.zeros((),device=dev); s.sm=torch.zeros(7,device=dev)        # what changes from step to step lies on the card
        s.shares(); s.g=None; s.mode=None; s.why={}; s.pen=None; s.warm=0; s.k=0; s.wait=collections.deque(); s.queue=torch.cuda.Stream() if s.cuda else None; s.run=run; s.own()
    def plain(s): return {k:(v.weight() if k.endswith('.w') else v.b) for n_,v in s.m.named_modules() if isinstance(v,t2.Conv) for k in (n_+'.w',n_+'.b')}|{k:p for k,p in s.m.named_parameters() if k.startswith('act.')} if s.o['rep'] else dict(s.m.named_parameters())
    @torch.no_grad()
    def now(s): return Flat.row(s.plain().values()) if s.o['rep'] else s.f.w
    def kinds(s): y=s.T['Y'][:,0,0]>=0; d=s.T['M'][:,0,0]>252; return d&y,y        # one dot tells: M is 255 all over a drawn piece, at most 250 in a real picture and 0 in a film; Y is -1 where there is no answer
    def shares(s):
        """how many drawn pieces, real pictures with an answer and films without one are in each step: always the same number, by their share of the pool"""
        d,y=s.kinds(); M=s.T['M']
        for a in range(0,s.R,256): assert bool(((M[a:a+256].amin((1,2))>252)&y[a:a+256]==d[a:a+256]).all()),'a piece whose first dot says it is drawn, and others not'
        q=[int(d.sum()),int((y&~d).sum()),int((~y).sum())]; n=[max(s.b*x/s.R,1. if x else 0.) for x in q]; k=[int(x) for x in n]
        while sum(k)<s.b: i=max(range(3),key=lambda i:n[i]-k[i]); k[i]+=1
        while sum(k)>s.b: i=max(range(3),key=lambda i:k[i]-n[i] if k[i]>1 else -9.); k[i]-=1
        s.nd,s.na,s.nf=k; s.ne=s.nd+s.na
    # ---- which pieces, and how they are changed: each piece in its own way
    @torch.no_grad()
    def draw(s):
        dr,y=s.kinds(); g=torch.where(dr,0,torch.where(y,1,2)); o=[]
        for k,n in enumerate((s.nd,s.na,s.nf)):
            if n: at,c=first(g==k); o.append(at[(torch.rand(n,device=s.dev)*c).long().clamp(max=s.R-1)])
        return torch.cat(o)
    @torch.no_grad()
    def batch(s,plainly=False):
        """plainly: the pieces as they are (to compare)"""
        o,T,dev,b,h=s.o,s.T,s.dev,s.b,s.h; r=lambda *n:torch.rand(*n,device=dev); i=s.draw(); S=96; no=torch.zeros(b,dtype=torch.long,device=dev)
        fx,fy=(no,no) if plainly else ((r(b)<.5).long(),(r(b)<.5).long()); y0,x0=((r(b)*((S-h)//2+1)).long()*2,(r(b)*((S-h)//2+1)).long()*2) if h<S else (no,no); by=T['s'][i].long(); twin=(by[:,0]<9) if h==S else no.bool(); by=by*torch.stack([1-2*fy,1-2*fx],1)
        # Colour lies on the left dot of two. Mirrored it lies on the right one, so everything else goes on by one dot of the film (k), or colour is learned beside its line
        def rows(n,a): u=torch.arange(n,device=dev)[None]; return a[:,None]+torch.where(fy[:,None]>0,n-1-u,u)
        def cols(n,a,k): u=torch.arange(n,device=dev)[None]; return a[:,None]+torch.where(fx[:,None]>0,(n-1-u-k).clamp(min=0),u)
        def get(t,n,a,b_,k,c=None): R_,C_=rows(n,a),cols(n,b_,k); return t[i[:,None,None],R_[:,:,None],C_[:,None,:]][:,None] if c is None else t[one(i),c[:,:,None,None],R_[:,None,:,None],C_[:,None,None,:]]
        on=(r(b)<o['aug']).float(); a=1-on*(1-torch.exp(r(b)*math.log(10)-math.log(10))); sg=torch.where(r(b,2)<.3,-1.,1.); sw=(r(b)<.3).long()
        if not o['aug'] or plainly: on,a,sg,sw=no.float(),no+1.,torch.ones(b,2,device=dev),no
        c01=torch.arange(2,device=dev)[None]; cc=torch.where(sw[:,None]>0,1-c01,c01); sc=(sg*a[:,None])[:,:,None,None]
        y=(get(T['y'],h,y0,x0,1).float()-64)/876; c=(get(T['c'],h//2,y0//2,x0//2,0,c01.expand(b,2)).float()-512)/896
        if o['fringe'] and s.nd and not plainly:        # a tenth of the drawn pieces, as before: twice as many places, each used half the time
            n=min(s.nd,max(1,round(2*o['fringe']*s.nd))); f_=(r(n)<min(1.,o['fringe']*s.nd/n)).float(); y_,c_=V.fringed(y[:n],c[:n],f_,None); y=torch.cat([y_,y[n:]]); c=torch.cat([c_,c[n:]]); twin=torch.cat([twin[:n]&(f_<.5),twin[n:]])
        m=y.mean((1,2,3)); b_=m+on*(r(b)*(1-a)*.9+.02*(1-a)-m*(1-a))-m*a; a,b_=one(a),one(b_); y=y*a+b_; c=c.gather(1,cc[:,:,None,None].expand(-1,-1,h//2,h//2))*sc
        U=F.interpolate(y,scale_factor=2,mode='bicubic',align_corners=False)
        # a piece of a film alone: until a larger network says what it should look like, it stands for itself, plainly enlarged. Its colour counts nowhere (M is 0)
        n=s.ne; j=i[:n]; Y=torch.cat([t for t in ((get(T['Y'],2*h,2*y0,2*x0,2)[:n].float()/8-64)/876*a[:n]+b_[:n],U[n:]) if len(t)]); C=(get(T['C'],h,y0,x0,1,cc).float()/8-512)/896*sc
        M=get(T['M'],2*h,2*y0,2*x0,2)[s.nd:n].float()/255 if s.na else None
        z=u=None
        if o['still']: z=(get(T['z'],S,no,no,1).float()-64)/876*a+b_; u=(get(T['u'],S//2,no,no,0,cc).float()-512)/896*sc
        return dict(y=y,c=c,Y=Y,C=C,M=M,U=U,z=z,u=u,by=by,twin=twin)
    # ---- the losses, as in tr15.py. B: the pieces; gives the value of each term and the gradients for L, K and L2
    def second(s,B,vu=None):
        """The network sees a film folded two by two. The same drawing one dot further has to look the same, or lines shimmer when they move. Here: the second picture, and where it lies in the first.
        Pieces that were drawn twice (twins) come first, but where there are others a quarter of the places is theirs: for a film without an answer this is what teaches it most, and at a large b the twins alone would fill all places. vu: always the same choice, in tr15's order (to compare)"""
        n,h=min(s.o['stillb'],s.b),s.h; H=h-2; dev=s.dev; twin=B['twin']; q=torch.arange(n,device=dev)
        if vu is None: p=torch.rand(s.b,device=dev).argsort(); j,c=first(twin[p]); m=(s.b-c).clamp(max=n//4); j=p[j][q+(q>=n-m)*(c+m-n).clamp(min=0)]        # drawn, real and film pieces lie one after the other in a batch, so they are shuffled first
        else: j=first(twin)[0][:n]
        t=twin[j]; k=(torch.rand(n,device=dev)*3).long() if vu is None else torch.full((n,),vu,device=dev); v,u=(k>0).long(),(k!=1).long(); ln=torch.arange(H,device=dev); t4=one(t); jj=j[:,None,None]
        c=B['c'][j]; c=c+one(v)*(torch.cat([c[...,1:,:],c[...,-1:,:]],2)-c)/2; c=c+one(u)*(torch.cat([c[...,1:],c[...,-1:]],3)-c)/2
        x=torch.where(t4,B['z'][j][...,:H,:H],B['y'][jj,0,(v[:,None]+ln)[:,:,None],(u[:,None]+ln)[:,None,:]][:,None]); c=torch.where(t4,B['u'][j][...,:H//2,:H//2],c[...,:H//2,:H//2])
        return j,8+torch.where(t[:,None],-B['by'][j],2*torch.stack([v,u],1)),x,c
    def pick(s,t,j,at,G): ln=torch.arange(G,device=s.dev); return t[j[:,None,None],0,(at[:,:1]+ln)[:,:,None],(at[:,1:]+ln)[:,None,:]][:,None]
    @torch.no_grad()
    def back(s,t,j,at,g):
        """adds g where pick took it from; no place comes twice, so nothing has to be sorted"""
        G=g.shape[-1]; ln=torch.arange(G,device=s.dev); q=(j[:,None,None],(at[:,:1]+ln)[:,:,None],(at[:,1:]+ln)[:,None,:]); t=t[:,0]; t.index_put_(q,t[q]+g[:,0])
    @torch.no_grad()
    def answers(s,B):
        """everything that is known before the network speaks"""
        o=s.o; nd,ne=s.nd,s.ne; Y,C=B['Y'],B['C']; q=dict()
        if (o['crisp'] or o['dark']) and nd: Y=torch.cat([V.bolder(Y[:nd],o['crisp'],o['dark'],o['faint'],o['paint'],C[:nd]),Y[nd:]])
        gr=grain(Y[:ne]); n=mid(gr) if ne else None; r=F.avg_pool2d((Y-F.avg_pool2d(Y,9,1,4,count_include_pad=False)).abs(),5,1,2); w=1+o['line']*(r/(r+o['faintw'])); tf=None; q.update(Y=Y)
        if o['tip'] and nd: q['tw']=V.ends(Y[:nd]); tf=1+o['tip']*q['tw']; wt=torch.cat([w[:nd]*tf,w[nd:]]); a=wt.mean(); w0=wt/a; wb=w/a
        else: a=w.mean(); w0=wb=w/a
        wr=torch.ones(s.b,1,1,1,device=s.dev); wr[nd:]=o['realw']; q.update(w0=w0,wb=wb,wr=wr,we=(w0*wr)[:ne])        # the answers for real pictures are hardly crisper than the film, so of those only what must not happen is learned: rims, made-up lines, other shades
        if o['steep'] and ne:
            m=wr[:ne].expand(-1,-1,2*s.h,2*s.h) if tf is None else torch.cat([tf,wr[nd:ne].expand(-1,-1,2*s.h,2*s.h)])
            if s.na and o['rsteep']!=1: m=torch.cat([m[:nd],m[nd:]*o['rsteep']])        # the texture of real pictures is as steep as it is: nothing pulls at it
            if o['grey']:
                g=gauss(Y[:ne],2.5); gm=((pool(g,9)-pool(g,9,-1)<(10*n).clamp(max=.05))&(n>.0006)).float(); m=m*(1-gm)
                if o['even']: q['wb']=torch.cat([q['wb'][:ne]*(1-gm*one(B['twin'][:ne])),q['wb'][ne:]])        # grain is another one in every picture of a film, so it need not stand still
            def sgn(b): return b.sign()*(b.abs()>.02)*m[...,:b.shape[2],:b.shape[3]]        # direction and weight of each edge in one map
            e=Y[:ne]; q['S']=[sgn(dx(e)),sgn(dy(e)),sgn(e[...,2:]-e[...,:-2]),sgn(e[...,2:,:]-e[...,:-2,:])]; q['m']=m
        if o['thin'] and nd: lo=.02+6*n[:nd]; q['thin']=[(p,(p>lo)/(p+.06)) for p in hats(Y[:nd])]
        if o['inv']:        # no line where there is none: in a drawing the answer says so, in a real picture the picture itself
            a=[pool(p,5)*1.1+.006 for p in hats(gauss(Y[:nd],.7))] if nd else None; t=V.trace(B['y'][nd:],o['loose'],.008) if nd<s.b else None; q['inv']=a if t is None else t if a is None else [torch.cat(p) for p in zip(a,t)]
        if o['rim'] and ne: q['hi'],q['lo']=pool(Y[:ne],5)+.002,pool(Y[:ne],5,-1)-.002
        if o['calm'] and nd: q['q']=(pool(gr[:nd],9)<.0012).float()
        return q
    def pixels(s,B,A,L,K,L2,j,at):
        """what tr15 adds up in l, but without the critic, term by term. L K L2: leaves"""
        o=s.o; nd,ne,b,h=s.nd,s.ne,s.b,s.h; Y=A['Y']; C=B['C'][:ne]; t={}; W=2*h; N=b*W*W; Nx=b*W*(W-1); f=lambda x,n:x.sum()/n; e=2; k_=o['steep']
        if ne:
            d=L[:ne]-Y[:ne]; k=K[:ne]-C; wr=A['wr'][:ne]; we=A['we']
            if s.na: M=torch.cat([torch.ones(nd,1,W,W,device=s.dev),B['M']]); d=d*M; k=k*F.avg_pool2d(M,2)        # where M is 0, a real picture says nothing
            Dx,Dy=dx(d),dy(d); t['a1']=f((ch(d)*we)[...,e:-e,e:-e],b*(W-2*e)**2); t['a2']=o['grad']*(f(ch(Dx)*we[...,1:],Nx)+f(ch(Dy)*we[...,1:,:],Nx)); t['low']=o['low']*f(F.avg_pool2d(d,8)**2,b*(W//8)**2)
            if k_:        # an edge that is less steep than it should be counts more than one that is too steep
                u=lambda D,S_,n:f(F.relu(-D*S_-.004*S_.abs()),n); S_=A['S']; t['steep']=k_*(u(Dx,S_[0],Nx)+u(Dy,S_[1],Nx)+.5*u(d[...,2:]-d[...,:-2],S_[2],b*W*(W-2))+.5*u(d[...,2:,:]-d[...,:-2,:],S_[3],b*W*(W-2)))
            if o['thin'] and nd:        # each thin line and each narrow gap stands out as much as it should, a faint one counts as much as a strong one
                t['thin']=o['thin']*sum(f(F.relu(p-q-.005)*w,N) for (p,w),q in zip(A['thin'],hats(L[:nd])))
            if o['rim']: l=Y[:ne]+d if s.na else L[:ne]; t['rim']=o['rim']*f((F.relu(l-A['hi'])+F.relu(A['lo']-l))*A['w0'][:ne],N)        # nothing goes beyond what lies beside it: no bright rims
            Kx,Ky=dx(k),dy(k)
            if o['calm'] and nd: q=A['q']; t['calm']=o['calm']*(f(Dx[:nd].abs()*q[...,1:],Nx)+f(Dy[:nd].abs()*q[...,1:,:],Nx)+f(Kx[:nd].abs()*F.avg_pool2d(q,2)[...,1:],2*b*h*(h-1)))        # a flat colour is flat
            dk=k[...,1:-1,1:-1]; v=F.avg_pool2d(dk,8); nv=2*b*v.shape[2]**2; t['a3']=o['col']*f(ch(dk)*wr,2*b*(h-2)**2); t['lowc']=o['col']*(o['lowc']*f(v**2,nv)+o['l1']*f(v.abs(),nv))
            if o['colg']:        # edges of colour as steep as those of brightness, or grey and coloured rims stay beside them
                n=2*b*h*(h-1); t['colg']=o['colg']*sum(f((ch(p)+F.relu(-p*q.sign()-.003)*(q.abs()>.015))*wr,n) for p,q in ((Kx,dx(C)),(Ky,dy(C))))
            t['edge']=o['edge']*(f(ch(rim(d,4)),b*16*W)+f(ch(rim(k,2)),b*16*h))
        if o['inv']: most=lambda x:f(x-.8*F.relu(x-.15),N); t['inv']=o['inv']*sum(most(F.relu(p-q)) for p,q in zip(hats(gauss(L,.7)),A['inv']))        # above .15 a fifth of the push stays
        if o['mass']: t['mass']=o['mass']*f(F.relu(gauss(L-Y,4.).abs()-.004),N)        # Blur keeps the sum of a line's darkness: looked at from far away, a line made crisp is as dark as the blurred one was
        g=None
        if o['still']:
            G=W-20; n=len(j)*G*G; nx=len(j)*G*(G-1); cu=lambda x:s.pick(x,j,at,G); p=cu(L.detach()).requires_grad_(True); wj=cu(A['wb']); q=L2[...,8:-8,8:-8]; d=q-p; t['still']=o['still']*(f(ch(d)*wj,n)+.5*(f(ch(dx(d))*wj[...,1:],nx)+f(ch(dy(d))*wj[...,1:,:],nx))); s.seen=(d.detach().abs()*wj).mean()
            if o['two'] and ne:        # the second view is also as crisp as the answer, not only like the first one
                full=lambda x:torch.cat([x[:nd],x[nd:]*B['M'],x.new_zeros(s.nf,1,W,W)] if s.na else [x,x.new_zeros(s.nf,1,W,W)]); Y2,k2=cu(Y),cu(full(A['we'])); d=q-Y2; x,y=dx(d),dy(d)
                t['two']=o['two']*(f(ch(d)*k2,n)+o['grad']*(f(ch(x)*k2[...,1:],nx)+f(ch(y)*k2[...,1:,:],nx)))
                if k_: s2=cu(full(A['m'])); un=lambda D,E,w:f(F.relu(-D*E.sign()-.004)*(E.abs()>.02)*w,nx); t['two']=t['two']+o['two']*.5*k_*(un(x,dx(Y2),s2[...,1:])+un(y,dy(Y2),s2[...,1:,:]))
            g=p
        X=[x for x in (L,K,L2,g) if x is not None]; G_=dict(zip(map(id,X),torch.autograd.grad(sum(t.values()),X,allow_unused=True))); gL,gK=G_[id(L)],G_[id(K)]
        if g is not None: s.back(gL,j,at,G_[id(g)])
        return {k:v.detach() for k,v in t.items()},gL,torch.zeros_like(K) if gK is None else gK,None if L2 is None else G_[id(L2)]
    def evenly(s,A,L):
        """grain as strong as in the answer, evenly over a wall, a face, a sky: not kept in patches with bare places between them. Dot by dot it can't be known, so its strength is compared, over 24 dots, where nothing else is. Drawn pieces only"""
        Y=A['Y'][:s.nd]
        with torch.no_grad(): g=gauss(Y,2.5); f=(pool(g,9)-pool(g,9,-1)<.04).float(); n=F.avg_pool2d(f,24,8); d=n.clamp(min=.2); v=(F.avg_pool2d((Y-gauss(Y,2.))**2*f,24,8)/d+2.5e-7).sqrt()
        return s.o['even']*(((F.avg_pool2d((L-gauss(L,2.))**2*f,24,8)/d+2.5e-7).sqrt()-v).abs()*(n>.5)).sum()/(s.b*n[0].numel())
    def film(s,B,L):
        """pictures of films without an answer: made small again and as blurred as the film, ours has to be the film"""
        return s.o['back']*asfilm(L,B['y'][s.nd:]).sum()/(s.b*(B['y'].shape[-1]-12)**2)
    def told(s,B,A,L,K):
        """larger networks whose own answer for the same piece counts too"""
        o=s.o; y,c=B['y'],B['c']; e=2; a=b=0
        with torch.no_grad(),s.amp():
            for q in s.TE:
                for v in (0,1): p,k=q(y.flip(2),c.flip(2)) if v else q(y,c); p,k=p.float(),k.float(); a=a+(p.flip(2) if v else p); b=b+(k.flip(2) if v else k)
        n=2*len(s.TE); d=(L-a/n)[...,e:-e,e:-e]; w=A['w0'][...,e:-e,e:-e]; return (ch(d)*w).mean()+o['grad']*((ch(dx(d))*w[...,1:]).mean()+(ch(dy(d))*w[...,1:,:]).mean())+o['low']*(F.avg_pool2d(d,4)**2).mean()+o['col']*ch(K-b/n)[...,1:-1,1:-1].mean()
    def look(s,A):
        """where the critic looks, for each piece by itself: more often than not at ends of lines"""
        n,e,W,dev=s.nd,s.o['see'],2*s.h,s.dev; at=(torch.rand(n,2,device=dev)*(W-e+1)).long()
        if 'tw' in A: k=e//8; v=F.avg_pool2d(F.avg_pool2d(A['tw'],8),k,1)[:,0]; p=(v.flatten(1)**2+1e-6).log()-(-torch.rand(n,v.shape[1]*v.shape[2],device=dev).clamp(1e-7,1-1e-7).log()).log(); x=p.argmax(1); at=torch.where(torch.rand(n,1,device=dev)<.6,8*torch.stack([x//v.shape[2],x%v.shape[2]],1),at)
        return at
    def critic(s,B,A,L,gL,at=None):
        """both learn: the critic to tell, the network to please it. Only drawn pieces"""
        o=s.o; at=s.look(A) if at is None else at; J=torch.arange(s.nd,device=s.dev); e=o['see']; Y,U,X=(s.pick(t,J,at,e) for t in (A['Y'],B['U'],L)); q=s.q; w=q.filters(True)        # in 32 bits
        with s.amp(): re,fa=q(w,torch.cat([Y,X]),torch.cat([U,U])).float().chunk(2)
        l=(F.relu(1-(re-fa.mean())).mean()+F.relu(1+(fa-re.mean())).mean())/2; q.f.step(torch.autograd.grad(l*q.f.scale,q.P),2e-4)
        X=X.detach().requires_grad_(True); w=q.filters(False)
        with s.amp(): fa=q(w,X,U)
        a=F.softplus(-fa.float()).mean(); g,=torch.autograd.grad(a*1024.,X); s.back(gL,J,at,g*(s.gw/1024.)); return l.detach(),a.detach()
    # ---- one step
    def work(s,gan):
        o=s.o; B=s.batch(); K_=s.kern; A=K_.answers(B) if K_ else s.answers(B); j=at=L2=l2=None
        with s.amp():
            L,K=s.m(B['y'],B['c'])
            if o['still']: j,at,x,c=s.second(B); L2=s.m(x,c)[0]
        l=L.detach().float(); k=B['C'].clone() if K is None else K.detach().float()
        if L2 is not None: l2=L2.detach().float()
        if o['step']:        # the step behind the network: all losses see what comes out of it, and their pull goes back through it
            l0=l.requires_grad_(True); l1=toward(l0,B['y'],o['step']); l=l1.detach()
            if l2 is not None: m0=l2.requires_grad_(True); m1=toward(m0,x,o['step']); l2=m1.detach()
        if K_: a1,a2,a3,see,gL,gK,g2=K_.pixels(B,A,l,k,l2,j,at)
        else:
            t,gL,gK,g2=s.pixels(B,A,l.requires_grad_(True),k.requires_grad_(True),None if l2 is None else l2.requires_grad_(True),j,at); z=s.sm.new_zeros(()); a1,a2,a3=t.get('a1',z),t.get('a2',z)/(o['grad'] or 1),t.get('a3',z)/(o['col'] or 1); see=s.seen if o['still'] else z
        l,k=l.detach(),k.detach(); cr=s.sm.new_zeros(()); tk=cr
        if gan and s.nd: cr,_=s.critic(B,A,l,gL)
        if o['even'] and s.nd: x=l[:s.nd].clone().requires_grad_(True); gL[:s.nd]+=torch.autograd.grad(s.evenly(A,x),x)[0]
        if o['weak'] and s.nd: x=l[:s.nd].clone().requires_grad_(True); gL[:s.nd]+=torch.autograd.grad(faintly(x,A['Y'][:s.nd])*(o['weak']/s.b),x)[0]
        if o['back'] and s.b>s.nd: x=l[s.nd:].clone().requires_grad_(True); gL[s.nd:]+=torch.autograd.grad(s.film(B,x),x)[0]
        if s.TE: l.requires_grad_(True); k.requires_grad_(True); tk=s.told(B,A,l,k); a,b=torch.autograd.grad(tk*o['teachw'],(l,k)); gL=gL+a; gK=gK+b; tk=tk.detach()
        if o['step']:
            gL=torch.autograd.grad(l1,l0,gL)[0]
            if l2 is not None: g2=torch.autograd.grad(m1,m0,g2)[0]
        out=[(L,gL)]+([(K,gK)] if K is not None else [])+([(L2,g2)] if L2 is not None else []); G=torch.autograd.grad([a for a,_ in out],s.P,[(g*s.f.scale).to(a.dtype) for a,g in out],allow_unused=True); G=[torch.zeros_like(p) if g is None else g for p,g in zip(s.P,G)]
        with torch.no_grad():
            if s.mu:
                if bool(torch.isfinite(sum(g.abs().sum() for g in G))):
                    for p,g in zip(s.P,G): p.grad=g/s.f.scale
                    torch.nn.utils.clip_grad_norm_(s.P,1.); s.mu.step()
                elif s.cuda: s.f.scale.div_(2)
            else: s.f.step(G,s.lr)
            s.n+=1; s.E.lerp_(s.now(),1-(s.n/(s.n+10)).clamp(max=o['ema'])); s.sm+=torch.stack([a1,a2,a3,cr,torch.ones_like(cr),see,tk])
    def __call__(s,f):
        o=s.o; fg=(f-o['begin'])/(1-o['begin']); gan=bool(o['gan'] and s.q and fg>o['ganfrom']*.5)        # without a critic at the start none can join later
        if s.k%8==0 or not s.k:        # these change slowly: eight steps with the same ones, eight calls fewer
            r=min(1,(f-o['begin'])*30+.02)*(.5+.5*math.cos(math.pi*f))+1e-3; s.lr.fill_(o['lr']*r); s.gw.fill_(o['gan']*min(1,max(0,fg-o['ganfrom'])*10))
            if s.mu:
                s.mu.f=r
                for g in s.mu.a.param_groups: g['lr']=o['lr']*r
        s.k+=1
        if not (s.cuda and o['graph']): s.work(gan)
        else:
            if gan!=s.mode: torch.cuda.synchronize(); s.g=None; s.mode=gan; s.warm=0
            if s.g is None and s.warm<4: s.apart(lambda:s.work(gan)); s.warm+=1        # real steps, call by call: the card picks its ways of folding, and what is made once gets made
            elif s.g is None: s.record(gan)
            else: s.g.replay()
        if s.cuda:        # never more than three steps ahead of the card: else the clock and a changed .set would lie behind by hundreds
            e=torch.cuda.Event(blocking=True); e.record(); s.wait.append(e)
            if len(s.wait)>3: s.wait.popleft().synchronize()
    def apart(s,f):
        """on the queue that is recorded from: some libraries keep memory for each queue, and that must not be asked for while recording"""
        a=torch.cuda.current_stream(); s.queue.wait_stream(a)
        with torch.cuda.stream(s.queue): f()
        a.wait_stream(s.queue)
    def record(s,gan):
        """nothing is learned while it records; the first repeat is the step. If it can't be recorded, everything that was begun is put back, and it goes on call by call"""
        g=torch.cuda.CUDAGraph(); mem=torch.cuda.graph_pool_handle(); q=torch.cuda.current_stream(); bad=''
        try:
            with torch.cuda.graph(g,pool=mem,stream=s.queue,capture_error_mode='thread_local'): s.work(gan)        # thread_local, as torch.compile does it: the threads that read pieces may go on asking whether a copy is done
            g.replay(); s.g=g; print(f'recorded: a step is one call from now on, {torch.cuda.memory_reserved()/1e9:.2f} GB in use',flush=True)
        except Exception as e: s.why['graph']=str(e); bad=repr(e)[:400]
        if not bad: return
        # Only here, where the error is gone: it held everything the broken step had made, and the step below would need its memory a second time
        s.o['graph']=0; s.g=None; print('could not record, so it goes on call by call:',bad,flush=True); torch.cuda.set_stream(q); d=torch.cuda.current_device(); C=torch._C
        def tidy(*F):        # a recording that breaks off leaves the memory and the dice in the state of recording
            for f in F:
                try: f()
                except Exception: pass
        try: g.pool()        # it ended in good order: then it gives its memory back by itself when it goes
        except Exception: s.broken=g; tidy(lambda:C._cuda_endAllocateToPool(d,mem),lambda:C._cuda_releasePool(d,mem))        # it did not: torch still looks at it, so it has to stay, but not its memory
        tidy(lambda:torch.cuda.default_generators[d].graphsafe_set_state(torch.Generator(s.dev).manual_seed(s.k+s.o['seed']).graphsafe_get_state()))
        g=None; torch.cuda.empty_cache(); s.work(gan)
    def compare(s):
        """the kernels against the slow way, on pieces of the pool: how far the gradients for the picture are apart, by their length"""
        B=s.batch(); A=s.kern.answers(B); D=s.answers(B); far=lambda a,b:float((a-b).norm()/b.norm().clamp(min=1e-20))
        with torch.no_grad(),s.amp(): L,K=s.m(B['y'],B['c']); j,at,x,c=s.second(B); L2=s.m(x,c)[0]
        L,K,L2=L.float(),B['C'].clone() if K is None else K.float(),L2.float(); a=s.kern.pixels(B,A,L,K,L2,j,at)[4:]; b=s.pixels(B,D,L.requires_grad_(),K.requires_grad_(),L2.requires_grad_(),j,at)[1:]; return [far(p,q) for p,q in zip(a,b)]+([far(A['w0'],D['w0'])] if s.TE else [])
    def own(s):
        s.kern=None; full=s.b,s.nd,s.na,s.nf,s.ne
        if not s.o['own'] or not (s.cuda or s.run): return
        try:
            import kernels; s.b=min(s.b,32); s.shares()        # The slow way needs about half as much memory again for each piece as a step with the kernels. A few pieces are enough to compare, and then this never decides how large b may be
            s.kern=kernels.Losses(s,s.run); d=sorted((s.compare() for _ in range(3)),key=max)[1]        # where two dots are nearly equally bright, the last digit decides which one is pulled: that alone can make a hundredth in a batch, so the middle of three counts
            if not max(d)<.01: raise ValueError(f'they differ from the slow way by {d}')
            s.b,s.nd,s.na,s.nf,s.ne=full; s.kern.changed()
            print('own kernels: as the slow way, apart by '+' '.join(f'{x:.0e}' for x in d),flush=True)
        except torch.cuda.OutOfMemoryError as e: s.kern=None; s.why['own']='no memory left to check them'; print('own kernels are not used: no memory left to check them (they may well be right)',flush=True)
        except Exception as e: s.kern=None; s.why['own']=str(e); print('own kernels are not used:',repr(e)[:400],flush=True)
        s.b,s.nd,s.na,s.nf,s.ne=full
        if s.cuda: torch.cuda.empty_cache()
    def changed(s,old):
        """after NAME.set: what is recorded knows only the old numbers, but for these few"""
        if all(old[k]==v or k in ('lr','mins','every') or (k=='gan' and v and old[k]) for k,v in s.o.items()): return
        if s.cuda: torch.cuda.synchronize()        # nothing that is still being repeated loses its memory
        s.b,s.h=s.o['b'],s.o['crop']; s.g=None; s.mode=None; s.shares(); s.own()
    def sums(s): z=s.sm.cpu().tolist(); s.sm.zero_(); return z
    def save(s,name,t,wait=False):
        """only the way from the card is waited for. Writing goes on beside the training: a virus scanner may hold a file for seconds"""
        z={}; a=0; E=s.E.cpu()
        for k,p in s.plain().items(): w=E[a:a+p.numel()]; a+=p.numel(); z[k]=(w.view(p.shape[0],*p.shape[2:],p.shape[1]).permute(0,3,1,2) if p.ndim==4 else w.view(p.shape)).contiguous().clone()
        f=f"{s.root}/{s.o['out']}/{name}.pt"; q=dict(s.q.state()) if s.q else None; d=dict(o=s.oo,t=dict(t),w=z)
        def write():
            torch.save(d,f+'.new'); V.swap(f+'.new',f)
            if q: torch.save(q,f+'.critic.new'); V.swap(f+'.critic.new',f+'.critic')
        if s.pen: s.pen.join()
        s.pen=threading.Thread(target=write); s.pen.start()        # not a daemon: the last one is finished before the program ends
        if wait: s.pen.join()
