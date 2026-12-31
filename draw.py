# Made-up drawn pictures, as in cartoons and titles: flat colours, lines, text, soft shades. Two in a row, 4K, rgb48
import glob,numpy as np
from PIL import Image,ImageDraw,ImageFont,ImageFilter
def _good(f):
    try: ImageFont.truetype(f,40).getbbox('Ag'); return True
    except Exception: return False
F=[f for p in ('C:/Windows/Fonts/*.ttf','C:/Windows/Fonts/*.otf','/usr/share/fonts/**/*.ttf','/usr/share/fonts/**/*.otf','/System/Library/Fonts/**/*.ttf') for f in sorted(glob.glob(p,recursive=True)) if not any(k in f.lower() for k in ('moji','symbol','wingding','webding','mdl2','icons','marlett')) and _good(f)]
def picture(s):
    r=np.random.default_rng(s); W,H=7680,4320; col=lambda:tuple(int(v) for v in (r.integers(0,256,3) if r.random()<.6 else np.full(3,r.integers(0,256))*np.array([1,r.uniform(.6,1),r.uniform(.4,1)])))
    g=np.linspace(0,1,H)[:,None,None]; a=np.array(col()); b=np.array(col()); im=Image.fromarray(np.broadcast_to(a*(1-g)+b*g,(H,W,3)).astype(np.uint8).copy()); d=ImageDraw.Draw(im); ink=col() if r.random()<.3 else (12,10,16)
    def curve(n,cx,cy,R):
        t=np.linspace(0,2*np.pi,180,endpoint=False); q=R*(1+sum(r.normal(0,.35/k)*np.sin(k*t+r.uniform(0,7)) for k in range(1,n))); return np.stack([cx+q*np.cos(t)*r.uniform(.5,1.4),cy+q*np.sin(t)],1)
    for _ in range(int(r.integers(60,130))):
        P=curve(int(r.integers(2,8)),r.uniform(0,W),r.uniform(0,H),np.exp(r.uniform(np.log(60),np.log(1300)))); p=[tuple(v) for v in P]; w=int(np.exp(r.uniform(np.log(3),np.log(26)))); d.polygon(p,fill=col())
        if r.random()<.75: d.line(p+p[:2],fill=ink if r.random()<.8 else col(),width=w,joint='curve')
    for _ in range(int(r.integers(40,110))):
        x,y=r.uniform(0,W),r.uniform(0,H); t=np.linspace(0,1,40)[:,None]; q=[np.array([x,y])+r.normal(0,r.uniform(60,700),2)*k for k in range(4)]; P=(1-t)**3*q[0]+3*(1-t)**2*t*q[1]+3*(1-t)*t*t*q[2]+t**3*q[3]; d.line([tuple(v) for v in P],fill=ink if r.random()<.6 else col(),width=int(r.integers(2,20)),joint='curve')
    A='abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789 .,!?'
    for _ in range(int(r.integers(10,30))):
        f=ImageFont.truetype(F[int(r.integers(len(F)))],int(np.exp(r.uniform(np.log(40),np.log(420))))); d.text((r.uniform(-200,W*.9),r.uniform(0,H)),''.join(A[i] for i in r.integers(0,len(A),int(r.integers(4,28)))),font=f,fill=col(),stroke_width=int(r.integers(0,9)) if r.random()<.5 else 0,stroke_fill=ink)
    im=im.resize((3840,2160),Image.LANCZOS if r.random()<.5 else Image.BOX)
    if r.random()<.5: im=im.filter(ImageFilter.GaussianBlur(float(r.uniform(.3,.9))))
    x=np.asarray(im).astype(np.float32); 
    if r.random()<.4: x=x+r.normal(0,r.uniform(.5,3),x.shape[:2])[...,None]
    x=(np.clip(x,0,255)*257).astype(np.uint16); y=np.roll(x,int(r.integers(0,9)),1); return x.tobytes()+y.tobytes()
