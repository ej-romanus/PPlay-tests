from j import *
def box(x,r): return F.avg_pool2d(F.pad(x,(r,)*4,mode='replicate'),2*r+1,1)
KG=torch.tensor([-1,0,9,16,9,0,-1.])/32
def half(c,k):   # light on colour's dots, the way the disc's colour was made
    c=F.conv2d(F.pad(c,(3,3,0,0),mode='replicate'),KG[None,None,None],stride=(1,2))
    return F.conv2d(F.pad(c,(0,0,3,3),mode='replicate'),KG[None,None,:,None],stride=(2,1)) if k=='h' else (c[:,:,::2]+c[:,:,1::2])/2
def rng3(c): p=F.pad(c,(1,)*4,mode='replicate'); return -F.max_pool2d(-p,3,1),F.max_pool2d(p,3,1)
def score(y,c,o,k,ref):
    l=fromlight(size(tolight(y,k),'k4',MO,S),k); t=size(c,'c4',MO,S/2,csh(k))
    if o:
        r,e,q,sm,scr,cap=o.get('r',1),o.get('e',30),o.get('q',1.),o.get('sm',1),o.get('scr',0),o.get('cap',0); g=half(y[:,None],k); m=lambda v:box(v,r); mg=m(g); a=(m(g*c)-mg*m(c))/(m(g*g)-mg*mg+e); a=m(a) if sm else a
        if scr:
            gs=size(g,'c4',MO,S/2,csh(k)) if scr==1 else fromlight(size(tolight(g,k),'c4',MO,S/2,csh(k)),k); K=q*size(a,'lin',MO,S/2,csh(k),0)*(l[:,None]-gs)
        else: d=y[:,None]-size(g,'cat',(H,W),.5,csh(k)); K=size(q*size(a,'lin',(H,W),.5,csh(k),0)*d,'k4',MO,S,(0.,0.),0)
        if cap: lo,hi=rng3(c); lo,hi=(size(x,'lin',MO,S/2,csh(k),0) for x in (lo,hi)); K=torch.minimum(torch.maximum(t+K,torch.minimum(lo,t)),torch.maximum(hi,t))-t
        t=t+K
    return still(rgb(torch.round(l),torch.round(t),k),ref,k)
def colourstep(l,y,c,name,k,ka=1.,kb=1.5,e=5.,sh_=None):   # l: light on the screen's dots, y: light of the film, c: colour with half as many
    m=box; hp=lambda v:v-m(v,1); sh=csh(k); up=lambda v:size(v,name,MO,S/2,sh); b=half(y[:,None],k); mg,mc=m(b,1),m(c,1); cov,var=m(m(b*c,1)-mg*mc,1),m(m(b*b,1)-mg*mg,1); a=cov/(var+e); hb=hp(b); soft=1-(m(m(a*hb*hp(c),1),1)/(m(m((a*hb)**2,1),1)+1)).clamp(0,1)
    return up(c+kb*soft*a*hb)+size(a*(1+ka*soft),'lin',MO,S/2,sh,0)*(l[:,None]-up(b))
