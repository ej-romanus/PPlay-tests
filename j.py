# j.py: the judge of round 6. 48 moving pictures, long GOPs, real HDR masters. Pieces of 1920 x 1080 of a 4K film, so Mbit/s count four times.
import os,sys,subprocess,functools,numpy as np,torch,torch.nn.functional as F
os.environ.setdefault('TQDM_DISABLE','1')
import tqdm; tqdm.tqdm.__init__.__defaults__; from functools import partialmethod; tqdm.tqdm.__init__=partialmethod(tqdm.tqdm.__init__,disable=True)
import pycvvdp; from pycvvdp import display_model as D
torch.set_num_threads(int(os.environ.get('T','1'))); torch.set_grad_enabled(False)
R=os.path.dirname(os.path.abspath(__file__))+'/'; W,H,N=1920,1080,48; S=3840/2420; MO=(680,1210)
os.makedirs(R+'enc',exist_ok=True)
# ---- curves, as matrices. hold is PPlay's (half of what goes beyond the nearest four dots is taken back)
def kaiser(x,r,b=4.,c=1.04): x=np.abs(x); return np.where(x<r,np.sinc(c*x)*np.i0(b*np.sqrt(np.maximum(0,1-(x/r)**2))),0)
WC=[.12479903,.25575259,.24089960,.26471258,.12201845,-.01013610,.00499391,-.00188000]
fitc=lambda x:np.where(np.abs(x)<4,sum(a*np.cos(np.pi*k*x/4) for k,a in enumerate(WC)),0)
cat=lambda x:(lambda x:np.where(x<1,(1.5*x-2.5)*x*x+1,np.where(x<2,((-.5*x+2.5)*x-4)*x+2,0)))(np.abs(x))
lin=lambda x:np.maximum(0,1-np.abs(x))
@functools.lru_cache(None)
def mat(name,n,m,step,shift):   # m dots out of n, step dots of the film apart, around the middle; shift: where the film's first dot is beside that of light, in its own dots
    f,r={'k4':(lambda x:kaiser(x,4),4),'k3':(lambda x:kaiser(x,3),3),'k6':(lambda x:kaiser(x,6),6),'c4':(fitc,4),'cat':(cat,2),'lin':(lin,1)}[name]
    w=max(1,step) if name!='lin1' else 1; c=n/2-.5+(np.arange(m)-(m/2-.5))*step-shift; M=np.zeros((m,n)); lo=np.zeros((m,4),int)
    for i in range(m):
        k=np.arange(int(np.ceil(c[i]-r*w)),int(np.floor(c[i]+r*w))+1); g=f((k-c[i])/w); g=g/g.sum(); np.add.at(M[i],np.clip(k,0,n-1),g)
        a,b=int(np.floor(c[i]+1e-4))-1,int(np.ceil(c[i]-1e-4))+1; lo[i]=np.clip([a,min(a+1,b),min(a+2,b),b],0,n-1)
    return torch.tensor(M,dtype=torch.float32),torch.tensor(lo)
def size(x,name,out,step,shift=(0.,0.),hold=.5):  # x: ... H W
    for ax,(m,sh) in ((1,(out[1],shift[1])),(0,(out[0],shift[0]))):
        y=x if ax==0 else x.transpose(-1,-2); M,lo=mat(name,y.shape[-2],m,step,sh); q=M@y
        if hold: v=y[...,lo,:]; q=(1-hold)*q+hold*torch.minimum(torch.maximum(q,v.amin(-2)),v.amax(-2))
        x=q if ax==0 else q.transpose(-1,-2)
    return x
# ---- light
def unpq(v): p=v.clamp(min=0)**(1/78.84375); return ((p-.8359375).clamp(min=0)/(18.8515625-18.6875*p))**(1/.1593017578125)*1e4
def pq(l): p=(l.clamp(min=0)/1e4)**.1593017578125; return ((.8359375+18.8515625*p)/(1+18.6875*p))**78.84375
tolight=lambda y,k:unpq((y-64)/876) if k=='h' else ((y-64)/876).clamp(min=0)**2
fromlight=lambda l,k:pq(l)*876+64 if k=='h' else l.clamp(min=0)**.5*876+64
KR={'s':(.2126,.0722),'h':(.2627,.0593)}
def rgb(y,c,k):  # numbers of ten bits (light's grid) to R'G'B' 0..1, last axis
    kr,kb=KR[k]; y=(y-64)/876; b,r=(c[...,0,:,:]-512)/896,(c[...,1,:,:]-512)/896; R_=y+2*(1-kr)*r; B=y+2*(1-kb)*b; return torch.stack([R_,(y-kr*R_-kb*B)/(1-kr-kb),B],-1).clamp(0,1)
SIT={'s':(0.,.25),'h':(0.,0.)}   # across, down: where colour's first dot is, in dots of colour (left; top left)
def shift(k): return (-0.25+.5*0+(-0.0),0)
# ---- films
def masters(n,k,t):   # y [T H W], c [T 2 H/2 W/2] in numbers of ten bits, as a disc would hold them
    a=np.load(R+f'm/{n}_{k}.npy',mmap_mode='r')
    if k=='s':
        a=torch.from_numpy(a[t].astype(np.float32)); return a[:,:H],a[:,H:].reshape(len(t),2,H//2,W//2)
    v=torch.from_numpy(a[t].astype(np.float32))/65535; kr,kb=KR['h']; y=kr*v[...,0]+(1-kr-kb)*v[...,1]+kb*v[...,2]
    c=torch.stack([(v[...,2]-y)/(2*(1-kb)),(v[...,0]-y)/(2*(1-kr))],1); g=torch.tensor([-1,0,9,16,9,0,-1.])/32; T=c.shape[0]
    c=c.reshape(T*2,1,H,W); c=F.conv2d(F.pad(c,(3,3,0,0),mode='replicate'),g[None,None,None],stride=(1,2)); c=F.conv2d(F.pad(c,(0,0,3,3),mode='replicate'),g[None,None,:,None],stride=(2,1)).reshape(T,2,H//2,W//2)
    return torch.round(y*876+64),torch.round(c*896+512)
def planar(y,c): return np.concatenate([y.numpy().astype('<u2').reshape(len(y),-1),c.numpy().astype('<u2').reshape(len(y),-1)],1).tobytes()
CS={'s':'bt709:trc=bt709:colorspace=bt709','h':'bt2020:trc=smpte2084:colorspace=bt2020nc'}
def raw(n,k,res):  # the master as a file for the encoder
    p=R+f'enc/{n}_{k}_{res}.yuv'
    if not os.path.exists(p):
        with open(p+'~','wb') as f:
            for i in range(0,N,8): y,c=masters(n,k,np.arange(i,i+8)); f.write(planar(y,c))
        if res==1080:
            loc=':'.join(f'{a}_h_chr_pos=0:{a}_v_chr_pos={128 if k=="s" else 0}' for a in ('in','out'))
            subprocess.run(['ffmpeg','-v','error','-y','-f','rawvideo','-pix_fmt','yuv420p10le','-s',f'{W}x{H}','-r','24','-i',p+'~','-vf',f'scale=960:540:flags=lanczos+accurate_rnd:{loc}','-f','rawvideo','-pix_fmt','yuv420p10le',p+'~2'],check=True); os.replace(p+'~2',p); os.remove(p+'~')
        else: os.replace(p+'~',p)
    return p
def enc(n,k,res,codec,q,extra='',threads=2):   # -> file, Mbit/s as for the whole picture
    w,h=(W,H) if res==2160 else (960,540); tag=f'{n}_{k}_{res}_{codec}_{q}'+(('_'+extra.replace('=','').replace(':','_').replace(' ','')) if extra else ''); o=R+f'enc/{tag}.mkv'
    if not os.path.exists(o):
        hd='' if k=='s' else ':hdr10=1:hdr10-opt=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:chromaloc=2'
        E={'x265':['-c:v','libx265','-crf',str(q),'-preset','medium','-x265-params',f'log-level=none:pools={threads}:keyint=48:min-keyint=1{hd}'+(':'+extra if extra else ''),'-pix_fmt','yuv420p10le'],
           'x264':['-c:v','libx264','-crf',str(q),'-preset','slow','-threads',str(threads),'-g','24','-pix_fmt','yuv420p']+(extra.split() if extra else []),
           'av1':['-c:v','libsvtav1','-crf',str(q),'-preset','5','-g','48','-svtav1-params',f'lp={threads}'+(':'+extra if extra else ''),'-pix_fmt','yuv420p10le']}[codec]
        subprocess.run(['ffmpeg','-v','error','-y','-f','rawvideo','-pix_fmt','yuv420p10le','-s',f'{w}x{h}','-r','24','-i',raw(n,k,res),*E,o+'~.mkv'],check=True); os.replace(o+'~.mkv',o)
    s=sum(int(l) for l in subprocess.run(['ffprobe','-v','error','-select_streams','v','-show_entries','packet=size','-of','csv=p=0',o],capture_output=True,text=True).stdout.replace(',','').split())
    return o,s*8*24/N/1e6*4
def dec(o,res,t):
    w,h=(W,H) if res==2160 else (960,540); d=subprocess.run(['ffmpeg','-v','error','-threads','2','-i',o,'-pix_fmt','yuv420p10le','-f','rawvideo','-'],capture_output=True).stdout; a=np.frombuffer(d,'<u2').reshape(-1,h*3//2,w); a=torch.from_numpy(a[t].astype(np.float32)); return a[:,:h],a[:,h:].reshape(len(t),2,h//2,w//2)
# ---- PPlay's ways
def csh(k,by=1): return (0.,-.25) if k=='s' else (-.25,-.25)   # rows, columns: how far colour's dots lie from the middle of theirs, in its own dots (left: across -1/4; top left: both)
def show4(y,c,k,ten=True):   # 4K on the iPad, sized as PPlay does
    l=fromlight(size(tolight(y,k),'k4',MO,S),k); t=size(c,'c4',MO,S/2,csh(k)); 
    if ten: l,t=torch.round(l),torch.round(t)
    return rgb(l,t,k)
def show3(y,c,more,k):   # light mended, and colour with as many dots as light to add to the film's own
    l=fromlight(size(tolight(y,k),'k4',MO,S),k); t=size(c,'c4',MO,S/2,csh(k))+size(more,'k4',MO,S,(0.,0.),0); return rgb(torch.round(l),torch.round(t),k)
def truth(n,k,t):   # the best that these dots can show: of an HDR master all its colour, sized as light
    if k=='s': return show4(*masters(n,k,t),k,ten=False)
    v=torch.from_numpy(np.load(R+f'm/{n}_h.npy',mmap_mode='r')[t].astype(np.float32))/65535; return pq(size(unpq(v).permute(0,3,1,2),'k4',MO,S)).permute(0,2,3,1).clamp(0,1)
def show2(net,y,c,k):   # 1080p through a network that doubles light and colour (colour comes out as large as the film)
    L,K=[],[]
    for i in range(len(y)): a,b=net((y[i:i+1,None]-64)/876,(c[i:i+1]-512)/896); L.append(a[:,0]); K.append(b)
    L=torch.cat(L)*876+64; K=torch.cat(K)*896+512; return rgb(torch.round(size(L,'k3',MO,S)),torch.round(size(K,'cat',MO,S/2,csh(k))),k)
def meter(k,cm=30,nits=None,geo=(2420,1668),inch=11.1): return pycvvdp.cvvdp(display_name=None,display_photometry=D.vvdp_display_photo_eotf(nits or {'s':500,'h':1600}[k],contrast=1000000,source_colorspace={'s':'sRGB','h':'BT.2020-PQ'}[k],E_ambient=10),display_geometry=D.vvdp_display_geometry(geo,distance_m=cm/100,diagonal_size_inches=inch),device=torch.device('cpu'))
@functools.lru_cache(None)
def met(k,cm=30): return meter(k,cm)
CUT=(slice(60,620),slice(105,1105))
def film(a,b,k,cm=30,cut=CUT): a,b=(x[(slice(None),)+cut].contiguous() for x in (a,b)); return float(met(k,cm).predict(a,b,dim_order='FHWC',frames_per_second=24)[0])
def still(a,b,k,cm=30,cut=CUT): return float(np.mean([float(met(k,cm).predict(x[cut].contiguous(),y[cut].contiguous(),dim_order='HWC')[0]) for x,y in zip(a,b)]))
