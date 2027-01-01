# make.py from to [out]: scenes -> pieces to learn from. question: as a stream of anime comes out of the decoder (1080p, ten bits, colour at half size). answer: twice as large, perfect lines.
import sys,os,tempfile,subprocess,numpy as np,cv2,math,concurrent.futures as cf
from scene11 import Scene
S=96
def ff():
    if os.environ.get('FFMPEG'): return os.environ['FFMPEG']
    try: import imageio_ffmpeg; return imageio_ffmpeg.get_ffmpeg_exe()
    except ImportError: return 'ffmpeg'
NW=dict(creationflags=subprocess.CREATE_NO_WINDOW) if os.name=='nt' else {}        # Windows: no console window for each ffmpeg
FF=ff(); TMP='/dev/shm' if os.path.isdir('/dev/shm') else tempfile.gettempdir()
def kern(name):
    if name=='area': return None
    if name=='bilinear': return 1,lambda x:np.maximum(0,1-x)
    if name=='lanczos': return 3,lambda x:np.where(x<3,np.sinc(x)*np.sinc(x/3),0)
    if name=='lanczos4': return 4,lambda x:np.where(x<4,np.sinc(x)*np.sinc(x/4),0)
    b,c={'mitchell':(1/3,1/3),'catmull':(0,.5),'bspline':(1,0),'cubic75':(0,.75)}[name]
    return 2,lambda x:np.where(x<1,((12-9*b-6*c)*x**3+(-18+12*b+6*c)*x**2+(6-2*b))/6,np.where(x<2,((-b-6*c)*x**3+(6*b+30*c)*x**2+(-12*b-48*c)*x+(8*b+24*c))/6,0))
_M={}
def mat(n,m,name,off=0.):
    k=(n,m,name,off)
    if k not in _M:
        by=n/m; W=np.zeros((m,n),np.float32)
        if name=='area':
            for i in range(m):
                a,b=i*by,(i+1)*by
                for j in range(int(a),min(n,int(np.ceil(b)))): W[i,j]=max(0,min(b,j+1)-max(a,j))
        else:
            R,f=kern(name); w=max(1,by)
            for i in range(m):
                at=(i+.5+off)*by-.5; j=np.arange(int(np.floor(at-R*w)),int(np.ceil(at+R*w))+1); np.add.at(W[i],np.clip(j,0,n-1),f(np.abs(j-at)/w))
        W/=W.sum(1,keepdims=True); import scipy.sparse as sp; _M[k]=(sp.csr_matrix(W),sp.csr_matrix(W))
    return _M[k]
def size(a,h,w,name,offx=0.,offy=0.):
    H,W=a.shape[:2]; sh=a.shape[2:]; A=mat(H,h,name,offy)[0]; B=mat(W,w,name,offx)[0]
    x=A@a.reshape(H,-1); x=x.reshape(h,W,-1).transpose(1,0,2).reshape(W,-1); x=B@x; return x.reshape(w,h,-1).transpose(1,0,2).reshape(h,w,*sh).astype(np.float32)
def blur(a,s): return cv2.GaussianBlur(a,(0,0),s,borderType=cv2.BORDER_REPLICATE) if s>.05 else a
Kr,Kb=.2126,.0722
def yuv(a):
    y=a@np.array([Kr,1-Kr-Kb,Kb],np.float32); return y,np.stack([(a[...,2]-y)/(2*(1-Kb)),(a[...,0]-y)/(2*(1-Kr))],-1)
def store(frames,r,retro,log,like=None,kind=False):
    """compress as releases and streams are, give back the picture in the middle"""
    H,W=frames[0][0].shape; ten=r.random()<.55; k=r.random(); p='yuv420p10le' if ten else 'yuv420p'; b=1023 if ten else 255; q=4 if ten else 1; raw=b''
    for y,c in frames:
        Y=np.clip(np.round((y*219+16)*q+(r.random(y.shape)-.5)*(not ten)*.6),0,b); C=np.clip(np.round((c*224+128)*q),0,b); t=np.uint16 if ten else np.uint8; raw+=Y.astype(t).tobytes()+C[...,0].astype(t).tobytes()+C[...,1].astype(t).tobytes()
    crf=float(np.clip(r.normal(18.5,3.2),12,28)) if r.random()<.88 else float(r.uniform(24,33));      # the last ones are poor streams
    if kind: crf=float(np.clip(r.normal(13,2.5),7,18))       # a good disc or release of a grainy film: its grain gets through. Stronger, x264 wipes weak grain away and the network learns that weak grain is to be wiped
    crf=like['crf']+float(r.normal(0,.7)) if like else crf; pre=str(r.choice(['veryfast','fast','medium'])); f=os.path.join(TMP,f'm{os.getpid()}.mkv')
    v=['-c:v','libx264','-preset',pre,'-crf',f'{crf:.1f}']+(['-tune','grain'] if kind else ['-tune','animation'] if r.random()<.4 else [])+['-x264-params','keyint=48:aq-mode=%d:threads=1'%r.integers(1,4)] if k<.65 else ['-c:v','libx265','-preset',str(r.choice(['superfast','veryfast','fast'])),'-crf',f'{crf+2:.1f}',*(['-tune','grain'] if kind else []),'-x265-params','log-level=none:pools=1:frame-threads=1']
    if r.random()<.05: v=['-c:v','ffv1']
    subprocess.run([FF,'-v','error','-y','-f','rawvideo','-pix_fmt',p,'-s',f'{W}x{H}','-r','24000/1001','-i','-',*v,f],input=raw,check=True,**NW)
    o=np.frombuffer(subprocess.run([FF,'-v','error','-i',f,'-f','rawvideo','-pix_fmt',p,'-'],capture_output=True,check=True,**NW).stdout,np.uint16 if ten else np.uint8); os.remove(f)
    n=W*H*3//2; i=int(r.integers(0,len(o)//n)) if r.random()<.7 else 0; o=o[i*n:(i+1)*n].astype(np.uint16)*(1 if ten else 4); log.update(crf=crf,ten=ten,x265=k>=.65,i=i); return o[:W*H].reshape(H,W),o[W*H:].reshape(2,H//2,W//2)
def through(z,d,w=22.):
    """how much of the grain z is still in the film, 0..1, around each dot. The answer gets just as much: where it is seen it stays, evenly, and where the encoder took it the answer has none either"""
    k=lambda t:cv2.resize(blur(cv2.resize(t,None,fx=.25,fy=.25,interpolation=cv2.INTER_AREA),w/4),(t.shape[1],t.shape[0]),interpolation=cv2.INTER_LINEAR); h=lambda t:t-blur(t,2.); z,d=h(z),np.clip(h(d),-.08,.08); return np.clip(k(z*d)/(k(z*z)+1e-9),0,1)
def pair(seed,retro=None,pop=0.,W=1920,H=1080,force={},full=False,twin=False):
    s=Scene(seed,2*W,2*H,retro); r=np.random.default_rng([seed,2]); Q=s.draw(False); T=s.draw(True,pop); retro=s.retro; log=dict(seed=seed,retro=retro,lw=s.lw)
    # as it was made: at a size of its own, a little soft, and brought to 1080
    # The same drawing once more, moved by one to three dots of the answer: what the network makes of both has to be the same, or lines shimmer when they move
    by=np.random.default_rng([seed,9]); by=(int(by.integers(-3,4)),int(by.integers(-3,4))) or 0; by=(1,3) if by==(0,0) else by; first=r.bit_generator.state
    def made(Q,r,log,by=(0,0)):
        nh=int(r.choice([1080,900,873,810,720,576],p=[.35,.15,.05,.17,.23,.05])); nw=nh*16//9//2*2; a=size(Q,nh,nw,str(r.choice(['area','mitchell','lanczos','bilinear']))); so=(r.uniform(.25,1.05) if r.random()<.5 else r.uniform(.8,1.5)) if retro else (r.uniform(0,.75) if r.random()<.55 else r.uniform(.6,1.35)); so=min(so,1.6*nh/1080); so=force.get('soft',so); a=blur(a,so)        # never softer than 3.2 dots of the answer: what is softer than that was meant to be soft
        v=np.random.default_rng([seed,21]); very=force.get('very',float(os.environ.get('VERY','0')) if retro else 0.)        # old films aren't equally soft all over: a head can lie a little out of focus while the rest doesn't
        if v.random()<very:
            to=float(v.uniform(1.15,1.85))*nh/1080 if 'to' not in force else force['to']*nh/1080; more=blur(a,math.sqrt(max(0.,to*to-so*so))) if to>so else a
            if v.random()<.3: a=more; so=max(so,to)
            else:
                f=blur(v.standard_normal((34,60)).astype(np.float32),float(v.uniform(1.5,5))); f=cv2.resize(f,(nw,nh),interpolation=cv2.INTER_CUBIC); f=np.clip((f-float(np.median(f)))/(f.std()*.5)+.5,0,1); f=f if by==(0,0) else cv2.warpAffine(f,np.float32([[1,0,by[1]/2*nh/H],[0,1,by[0]/2*nh/H]]),(nw,nh),borderMode=cv2.BORDER_REPLICATE); a=a+(more-a)*f[...,None]
            log.update(very=to*1080/nh)
        if nh!=H: a=size(a,H,W,str(r.choice(['bilinear','mitchell','catmull','lanczos','lanczos4','bspline','cubic75'],p=[.15,.2,.2,.2,.1,.1,.05])))
        if r.random()<.22: a=a+(a-blur(a,r.uniform(.7,1.6)))*r.uniform(.15,.8)
        # lines that were copied onto cels, scanned or compressed more than once are a little rough. What they are meant to be is smooth
        ro=float(np.exp(r.uniform(math.log(.08),math.log(.4)))) if r.random()<(.7 if retro else .45) else 0.; ro=force.get('rough',ro); log.update(rough=ro)
        if ro:
            rs=r.uniform(1.,3.2); d=blur(r.standard_normal((H,W,2)).astype(np.float32),rs); d*=ro/d.std(); d=d if by==(0,0) else cv2.warpAffine(d,np.float32([[1,0,by[1]/2],[0,1,by[0]/2]]),(W,H),borderMode=cv2.BORDER_WRAP); gx,gy=np.meshgrid(np.arange(W,dtype=np.float32),np.arange(H,dtype=np.float32)); a=cv2.remap(a,gx+d[...,0],gy+d[...,1],cv2.INTER_CUBIC,borderMode=cv2.BORDER_REPLICATE)
        a=np.clip(a,0,1); log.update(nh=nh,soft=so)
        return a
    a=made(Q,r,log)
    # grain of film stays, faint noise of the encoder and of eight bits goes
    g=float(np.exp(r.uniform(math.log(.008),math.log(.05)))) if retro and r.random()<.9 else (float(np.exp(r.uniform(math.log(.001),math.log(.02)))) if r.random()<.4 else 0.); g=force.get('grain',g); gs=r.uniform(.35,1.) ; log.update(grain=g)
    y,c=yuv(a); n=int(r.choice([1,3,4],p=[.25,.45,.3])); keep=np.clip((g-.0025)/.0035,0,1);      # one rule for old and new: the network cannot see how old a film is. With two rules it kept grain in some places and wiped it beside them
    keep=keep*keep*(3-2*keep); fr=[]; G=[]
    if g: gain=(.35+.65*np.sin(np.pi*np.clip(blur(y,2),0,1)**.8))[...,None]
    mv=(int(r.integers(-3,4)),int(r.integers(-6,7))) if r.random()<.25 else (0,0)
    co=str(r.choice(['catmull','bilinear','lanczos','mitchell'])); oy=0
    for i in range(n):
        Y,C=y,c
        if g:
            z=blur(r.standard_normal((H,W,3)).astype(np.float32),gs); z/=z.std(); z=z*gain*g*np.array([1,.35,.35],np.float32); Y=y+z[...,0]; C=c+z[...,1:]; G.append(z)
        if mv!=(0,0): Y=np.roll(Y,(mv[0]*i,mv[1]*i),(0,1)); C=np.roll(C,(mv[0]*i,mv[1]*i),(0,1))
        fr.append((Y,size(C,H//2,W//2,co,offx=-.25)))
    oy_,oc=store(fr,r,retro,log,kind=bool(keep>0 and np.random.default_rng([seed,15]).random()<.75)); i=log['i']
    log['twin']=None
    if keep==0 and twin:
        r2=np.random.default_rng(1); r2.bit_generator.state=first; to=(by[0]+2*mv[0]*i,by[1]+2*mv[1]*i); a=made(np.roll(Q,to,(0,1)),r2,{},to); y,c=yuv(a); fr=[]; r2=np.random.default_rng([seed,10])
        for _ in range(n):
            Y,C=y,c
            if g: z=blur(r2.standard_normal((H,W,3)).astype(np.float32),gs); z/=z.std(); z=z*gain*g*np.array([1,.35,.35],np.float32); Y=y+z[...,0]; C=c+z[...,1:]
            fr.append((Y,size(C,H//2,W//2,co,offx=-.25)))
        log['twin']=(*store(fr,r2,retro,{},log),by)
    if retro: T=blur(T,.55)
    T,Cq=yuv(T); C1=size(Cq,H,W,'area'); 
    if g and keep>0:
        b_=lambda t,k=1:np.roll(t,(-mv[0]*i//k,-mv[1]*i//k),(0,1)); z=G[i].copy(); z[...,0]*=through(z[...,0],b_((oy_.astype(np.float32)-64)/876)-y); log['left']=float(z[...,0].std()/G[i][...,0].std())
        if mv==(0,0) or i==0: zc,c0=(size(t,H//2,W//2,co,offx=-.25) for t in (z[...,1:],c)); z[...,1:]*=np.stack([cv2.resize(through(zc[...,j],(oc[j].astype(np.float32)-512)/896-c0[...,j],11.),(W,H)) for j in (0,1)],-1)
        else: z[...,1:]*=log['left']
        z*=keep; T=T+size(z[...,0],2*H,2*W,'catmull'); C1=C1+z[...,1:]
    if mv!=(0,0): T=np.roll(T,(2*mv[0]*i,2*mv[1]*i),(0,1)); C1=np.roll(C1,(mv[0]*i,mv[1]*i),(0,1))
    T=np.clip(T*876+64,0,1023); C1=np.clip(C1*896+512,0,1023).transpose(2,0,1)
    return oy_,oc,T,C1,log
def pieces(q,seed,n=100):
    y,c,T,C,log=q; r=np.random.default_rng([seed,3]); H,W=y.shape; f=T.astype(np.float32); e=cv2.resize(np.abs(f-blur(f,3)),(W//2,H//2),interpolation=cv2.INTER_AREA); e=cv2.boxFilter(np.minimum(e,60),-1,(40,40),borderType=cv2.BORDER_CONSTANT)[20:20+(H-S)//2+1,20:20+(W-S)//2+1]; w=(e**.55+.6).ravel(); w/=w.sum(); at=r.choice(len(w),n,p=w); ys,xs=at//e.shape[1]*2,at%e.shape[1]*2
    if log.get('twin'): y2,c2,by=log['twin']; more=dict(z=np.stack([y2[a:a+S,b:b+S] for a,b in zip(ys,xs)]).astype(np.uint16),u=np.stack([c2[:,a//2:(a+S)//2,b//2:(b+S)//2] for a,b in zip(ys,xs)]).astype(np.uint16),s=np.tile(np.int16(by),(n,1)))
    else: more=dict(z=np.zeros((n,S,S),np.uint16),u=np.zeros((n,2,S//2,S//2),np.uint16),s=np.full((n,2),99,np.int16))
    return dict(**more,y=np.stack([y[a:a+S,b:b+S] for a,b in zip(ys,xs)]).astype(np.uint16),c=np.stack([c[:,a//2:(a+S)//2,b//2:(b+S)//2] for a,b in zip(ys,xs)]).astype(np.uint16),Y=np.stack([np.round(T[2*a:2*(a+S),2*b:2*(b+S)]*8) for a,b in zip(ys,xs)]).astype(np.uint16),C=np.stack([np.round(C[:,a:a+S,b:b+S]*8) for a,b in zip(ys,xs)]).astype(np.uint16),k=np.full(n,int(log['retro'])),g=np.full(n,log['grain'],np.float32))
def go(a):
    cv2.setNumThreads(1); seed,out,pop=a; f=f'{out}/{seed:06d}.npz'
    if os.path.exists(f): return
    try: q=pair(seed,pop=pop,twin=True); np.savez(f+'.tmp.npz',**pieces(q,seed)); os.replace(f+'.tmp.npz',f)
    except Exception as e: print(seed,repr(e)[:200],flush=True)
if __name__=='__main__':
    cv2.setNumThreads(1); a,b=int(sys.argv[1]),int(sys.argv[2]); out=sys.argv[3]; pop=float(sys.argv[4]) if len(sys.argv)>4 else 0; os.makedirs(out,exist_ok=True)
    import multiprocessing as mp        # not ProcessPoolExecutor: with max_tasks_per_child it stops for good once all workers have had their 20 (seen on Windows, Python 3.12)
    with mp.Pool(int(os.environ.get('J','4')),maxtasksperchild=20) as p:
        for _ in p.imap_unordered(go,[(i,out,pop) for i in range(a,b) if not os.path.exists(f'{out}/{i:06d}.npz')]): pass
    print('made',len(os.listdir(out)))
