from g1lib import *
P5=[.4436,.1533,-.0426,.0522,-.0141,.0044]   # middle, 1, 2 beside, corner, 2+1, far corner
def lp(L,w=P5):
    a,b,c,d,e,f=w; K=torch.tensor([[f,e,c,e,f],[e,d,b,d,e],[c,b,a,b,c],[e,d,b,d,e],[f,e,c,e,f]]); K[2,2]+=1-K.sum(); return F.conv2d(F.pad(L,(2,)*4,mode='replicate'),K[None,None])
def cells(L,t,win=8,cell=4,ka=1.,kb=1.5,e=5.,e2=1.,w=P5,top=9.,sh0=0.,lam=0.,lamr=0.,q=1.,wide=0):
    m=lambda v:box(v,1); g=lp(L,w); hb=g-m(g); hc=t-m(t); r=(win-cell)//2; H_,W_=L.shape[-2:]; ph,pw=(-H_)%cell,(-W_)%cell; av=lambda v:F.avg_pool2d(F.pad(v,(r,r+pw,r,r+ph),mode='replicate'),win,cell)
    mg,mt=av(g),av(t); var=(av(g*g)-mg*mg).clamp(min=0); cov=av(g*t)-mg*mt; a=(cov/(var+e)).clamp(-top,top); N,D=av(hb*hc),av(hb*hb); soft=1-(a*N/(a*a*D+e2)).clamp(0,1); soft=(soft-sh0).clamp(min=0)/(1-sh0)
    r2=(N*N/((D+.5)*(av(hc*hc)+.5))).clamp(0,1); R2=(cov*cov/((var+e)*((av(t*t)-mt*mt).clamp(min=0)+4))).clamp(0,1)
    up=lambda v:F.interpolate(v,scale_factor=cell,mode='bilinear',align_corners=False)[...,:H_,:W_]
    return t+q*up(a*(1+ka*soft))*(L-g)+up(kb*soft*a)*hb+(up(lam*R2+lamr*r2)*(up(a)*hb-hc) if lam or lamr else 0)
def cells2(L,t,cell=8,ka=1.,kb=1.5,e=5.,e2=1.,lam=.5,w=P5,top=4.,tent=1.,cap=60.,sure=0,s0=0.,r0=0.,zero=0,wide=0,band=1):   # as the shader does it: sums of blocks of 8 x 8, three by three of them together, and in between a straight line
    m=lambda v:box(v,band); g=lp(L,w); hb=g-m(g); hc=t-m(t); H_,W_=L.shape[-2:]; ph,pw=(-H_)%cell,(-W_)%cell; av=lambda v:F.avg_pool2d(F.pad(v,(0,pw,0,ph),mode='replicate'),cell)
    T=torch.tensor([tent/2,1.,tent/2] if not wide else {5:[1.,2,3,2,1],7:[1.,2,3,4,3,2,1],55:[1.,1,1,1,1]}[wide]); T=(T[:,None]*T); T=(T/T.sum())[None,None]; pt=len(T[0,0])//2
    def M(v): v=av(v); b,c,h,w_=v.shape; return F.conv2d(F.pad(v.reshape(b*c,1,h,w_),(pt,)*4,mode='replicate'),T).reshape(b,c,h,w_)
    mg,mt=M(g),M(t); var=(M(g*g)-mg*mg).clamp(min=0); cov=M(g*t)-mg*mt; vt=(M(t*t)-mt*mt).clamp(min=0); a=(cov/(var+e)).clamp(-top,top); N,D=M(hb*hc),M(hb*hb); soft=1-(a*N/(a*a*D+e2)).clamp(0,1) if not zero else ((a*a*D-a*N)/(a*a*D+e2)).clamp(0,1); R2=(cov*cov/((var+e)*(vt+4))).clamp(0,1); ga=lam*R2; soft=soft*(((R2-s0).clamp(min=0)/(1-s0))**sure if sure else 1)*((R2/r0).clamp(0,1) if r0 else 1)
    up=lambda v:F.interpolate(v,scale_factor=cell,mode='bilinear',align_corners=False)[...,:H_,:W_]
    d=up(a*(1+ka*soft))*(L-g)+up((kb*soft+ga)*a)*hb-up(ga)*hc
    return t+(d.clamp(-cap,cap) if cap else d)
