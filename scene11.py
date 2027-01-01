# scene.py: made-up anime stills, drawn from curves. The same seed gives the same drawing twice: as it should look (answer) and as it was made (question, before it is made smaller).
# answer=True: lines may be bolder (pop) and slight blur is gone. Blur on purpose, glow, paint and texture are the same in both.
import skia,numpy as np,glob,math,colorsys,os
H_=os.path.dirname(os.path.abspath(__file__))
AV=sorted(glob.glob(H_+'/svg/av/*.svg')); IC=sorted(glob.glob(H_+'/svg/ic/*.svg')); _D={}
def dom(f):
    if f not in _D:
        if len(_D)>300: _D.clear()
        _D[f]=skia.SVGDOM.MakeFromStream(skia.MemoryStream(open(f,'rb').read(),True))
    return _D[f]
FONTS=[f for f in glob.glob('/usr/share/fonts/**/*.[to]tf',recursive=True) if 'moji' not in f and 'ymbol' not in f] or [f for k in ('arial','verdana','tahoma','times','georgia','comic','impact','trebuc','cour','calibri','cambria','candara') for f in sorted(glob.glob(os.path.join(os.environ.get('WINDIR','C:/Windows'),'Fonts',k+'*.ttf')))]
KANA=[f for f in sorted(glob.glob('/usr/share/fonts/**/*.[to]t[fc]',recursive=True)) if any(k in f.lower() for k in ('ipa','vlgothic','vl-gothic','vl-pgothic','cjk','wqy','takao','mplus'))]        # letters of Japan
def C(rgb,a=1.): return skia.Color4f(*[float(min(1,max(0,v))) for v in rgb],float(a))
def hsv(h,s,v): return np.array(colorsys.hsv_to_rgb(h%1,min(1,max(0,s)),min(1,max(0,v))))
class Pal:
    def __init__(s,r,retro):
        s.r=r; s.h=r.random(); s.retro=retro; s.sat=r.uniform(.25,.9)*(.75 if retro else 1); s.val=r.uniform(.35,1)
    def fill(s):
        r=s.r; k=r.random()
        if k<.25: c=hsv(.03+r.normal(0,.02)+.02,r.uniform(.1,.45),r.uniform(.7,1))                       # skin
        elif k<.6: c=hsv(s.h+r.normal(0,.08),s.sat*r.uniform(.4,1.2),s.val*r.uniform(.4,1.1))
        elif k<.8: c=np.full(3,r.uniform(.02,1))*hsv(r.random(),r.uniform(0,.12),1)
        else: c=hsv(r.random(),r.uniform(.2,1),r.uniform(.2,1))
        return np.clip(c,.0,1)
def smooth(P,closed=False,t=.5):
    """a soft curve through points (Catmull-Rom as beziers)"""
    P=np.asarray(P,float); n=len(P); p=skia.Path(); p.moveTo(*map(float,P[0])); g=(lambda i:P[i%n]) if closed else (lambda i:P[min(n-1,max(0,i))])
    for i in range(n if closed else n-1):
        a,b,c,d=g(i-1),g(i),g(i+1),g(i+2); q=b+(c-a)*t/3; w=c-(d-b)*t/3; p.cubicTo(*map(float,q),*map(float,w),*map(float,c))
    if closed: p.close()
    return p
def bez(q,n=48):
    t=np.linspace(0,1,n)[:,None]; return (1-t)**3*q[0]+3*(1-t)**2*t*q[1]+3*(1-t)*t*t*q[2]+t**3*q[3]
def taper(P,w,a=.0,b=.0,peak=.4,wob=None):
    """a stroke as an outline: width goes from a*w over w to b*w along the line"""
    P=np.asarray(P,float); d=np.gradient(P,axis=0); d/=np.linalg.norm(d,axis=1,keepdims=True)+1e-6; n=np.stack([-d[:,1],d[:,0]],1); t=np.linspace(0,1,len(P))
    f=np.where(t<peak,a+(1-a)*np.sin(np.pi/2*t/max(peak,1e-3)),b+(1-b)*np.cos(np.pi/2*(t-peak)/max(1-peak,1e-3))); 
    if wob is not None: f=f*wob
    h=(w/2*f)[:,None]; p=skia.Path(); Q=np.concatenate([P+n*h,(P-n*h)[::-1]]); p.addPoly([skia.Point(*map(float,q)) for q in Q],True); return p
class Scene:
    def __init__(s,seed,W=3840,H=2160,retro=None):
        s.seed,s.W,s.H=seed,W,H; r=np.random.default_rng(seed); s.retro=(r.random()<float(os.environ.get('RETRO','.42'))) if retro is None else retro
        s.lw=float(np.exp(r.normal(math.log(4.3),.4)))       # usual width of a line, in dots of the answer (twice the film's)
        s.ink=r.random(); s.fade=r.uniform(0,.12) if not s.retro else r.uniform(.02,.2)
    def draw(s,answer=True,pop=0.):
        r=np.random.default_rng([s.seed,1]); s.r=r; s.answer,s.pop=answer,pop; s.pal=Pal(r,s.retro); W,H=s.W,s.H
        q=np.random.default_rng([s.seed,7]); s.tint=hsv(q.choice([.97,.99,.02,.6,.75,.08,q.random()]),q.uniform(.6,.98),q.uniform(.3,.85)) if q.random()<float(os.environ.get('TINT','.2')) else None       # some shows draw all lines in one strong colour
        S=skia.Surface(np.zeros((H,W,4),np.uint8)) if False else skia.Surface.MakeRaster(skia.ImageInfo.Make(W,H,skia.kRGBA_F16_ColorType,skia.kPremul_AlphaType,None)); s.S=S; c=S.getCanvas(); s.c=c
        s.background()
        for _ in range(int(r.integers(3,8))):
            k=r.random()
            if k<.46: s.face()
            elif k<.60: s.vector(AV)
            elif k<.67: s.vector(IC)
            elif k<.78: s.shapes()
            elif k<.85: s.building()
            else: s.cloth()
        if r.random()<.35: s.hatch()
        for _ in range(int(r.choice([0,1,2,4],p=[.35,.3,.2,.15]))+int(os.environ.get('SPIKES','0'))): s.spikes()
        if r.random()<.3: s.dots()
        few=int(os.environ.get('DOTS','0'))
        for _ in range(int(r.choice([0,1,2],p=[.55,.3,.15]))+few): s.windows()
        for _ in range(int(r.choice([0,1,2,3],p=[.35,.35,.2,.1]))+few): s.moles()
        q=np.random.default_rng([s.seed,19]); more=int(os.environ.get('SOFT','0'))        # a source of its own, so that all else in the drawing stays as it was
        for _ in range(int(q.choice([0,1,2],p=[.4,.4,.2]))+more): s.trims(q)
        for _ in range(int(q.choice([0,1,2,3],p=[.3,.35,.25,.1]))+more): s.unsharp(q)
        for _ in range(int(q.choice([0,1,2,3],p=[.25,.35,.25,.15]))+more): s.stains(q)
        for _ in range(int(q.choice([0,1,2],p=[.5,.35,.15]))+more): s.nets(q)
        for _ in range(int(q.choice([0,1,2],p=[.45,.35,.2]))+more): s.dabs(q)
        for _ in range(int(q.choice([0,1,2],p=[.5,.35,.15]))+more): s.signs(q)
        few=int(os.environ.get('UNDER','0'))
        for _ in range(int(q.choice([0,1,2,3],p=[.3,.35,.2,.15]))+few): s.under(q)
        for _ in range(int(q.choice([0,1,2],p=[.45,.35,.2]))+few): s.lids(q)
        few=int(os.environ.get('BANDS','0'))
        for _ in range(4*few): s.bands(q)
        for _ in range(3*few): s.rimmed(q)
        few=int(os.environ.get('MEETS','0')); q5=np.random.default_rng([s.seed,23])
        for _ in range(12*few): s.meets(q5)
        for _ in range(3*few): s.eased(q5)
        if r.random()<.3:        # people far away: eyes and mouth are a few dots
            for _ in range(int(r.integers(1,6))): s.face(True)
        if r.random()<.3: s.words()
        if r.random()<.3: s.strays()
        if r.random()<.3: s.front()
        if r.random()<.35: s.light()
        if r.random()<.55: s.haze()
        a=np.asarray(S.makeImageSnapshot().toarray(colorType=skia.kRGBA_F16_ColorType)) if False else s.read()
        a=s.defocus(a)
        return np.clip(a*(1-s.fade)+s.fade*(.35 if s.retro else .0),0,1)
    def defocus(s,a):
        """a part of the picture, lines and all, out of focus: that is meant, and stays as soft as it is"""
        import cv2
        q=np.random.default_rng([s.seed,11])
        if q.random()>float(os.environ.get('OOF','0')): return a
        H,W=s.H,s.W; h,w=H//16,W//16; yy,xx=np.mgrid[0:h,0:w].astype(np.float32); k=q.random(); soft=float(np.exp(q.uniform(math.log(.5),math.log(12))))
        if k<.45: t=q.uniform(0,6.283); d=(xx-w*q.uniform(.25,.75))*math.cos(t)+(yy-h*q.uniform(.25,.75))*math.sin(t)          # one side
        elif k<.8: d=(1-np.hypot((xx-w*q.uniform(.2,.8))/(w*q.uniform(.12,.35)),(yy-h*q.uniform(.2,.8))/(h*q.uniform(.2,.5))))*30*(1 if q.random()<.5 else -1)          # something near, or all around it
        else: d=np.full((h,w),99.,np.float32)
        m=cv2.resize((1/(1+np.exp(-np.clip(d/soft,-30,30)))).astype(np.float32),(W,H),interpolation=cv2.INTER_LINEAR)[...,None]; b=cv2.GaussianBlur(np.ascontiguousarray(a),(0,0),float(np.exp(q.uniform(math.log(float(os.environ.get('OOFMIN','2.8'))),math.log(16)))))
        return a*(1-m)+b*m
    def read(s):
        i=skia.ImageInfo.Make(s.W,s.H,skia.kRGBA_F32_ColorType,skia.kPremul_AlphaType,None); b=np.zeros((s.H,s.W,4),np.float32); assert s.S.readPixels(i,b,s.W*16,0,0); return b[...,:3]
    # paints
    def P(s,rgb,a=1.,blur=0.,mode=None,shader=None):
        p=skia.Paint(AntiAlias=True); p.setColor4f(C(rgb,a),None)
        if shader is not None: p.setShader(shader)
        if blur>0: p.setMaskFilter(skia.MaskFilter.MakeBlur(skia.kNormal_BlurStyle,float(blur)))
        if mode is not None: p.setBlendMode(mode)
        return p
    def inkof(s,fill):
        r=s.r; k=r.random()
        if s.tint is not None and k<.9: return np.clip(s.tint*r.uniform(.85,1.1),0,1)
        f=np.asarray(fill)
        if k<.5: c=np.array([.05,.04,.06])+r.uniform(0,.08)
        elif k<.75: c=f*r.uniform(.2,.6)
        elif k<.87: c=f*r.uniform(.6,.85)
        else: c=hsv(r.random(),r.uniform(.2,.65),r.uniform(.4,.75)); c=c*min(1,.75*f.mean()/c.mean())       # a line in a colour of its own: tan on white, slate on skin
        return c
    def bold(s,ink):
        return np.asarray(ink)*(1-s.pop) if s.answer else np.asarray(ink)
    def width(s,f=1.):
        return float(np.clip(s.lw*f*np.exp(s.r.normal(0,.3)),1.1,16))
    def wobble(s,n):
        r=s.r
        if not s.retro: return None if r.random()<.6 else 1+.12*np.interp(np.arange(n),np.linspace(0,n,6),r.normal(0,1,6))
        return np.clip(1+.3*np.interp(np.arange(n),np.linspace(0,n,max(4,n//5)),r.normal(0,1,max(4,n//5))),.35,1.8)
    def stroke(s,P,ink,w,a=None,b=None,alpha=1.):
        r=s.r; a=r.choice([0,.3,.8,1]) if a is None else a; b=r.choice([0,0,.3,1]) if b is None else b; P=np.asarray(P,float); n=len(P); wob=s.wobble(n); s.c.drawPath(taper(P,w,a,b,float(r.uniform(.2,.7)),wob),s.P(s.bold(ink),alpha))
    def shaded(s,path,fill,box,ink=None,w=None,soft=False):
        """flat colour, one or two hard shadows, sometimes a soft slope, then the line around it"""
        r,c=s.r,s.c; x0,y0,x1,y1=box; fill=np.asarray(fill)
        sh=None
        if r.random()<.35:
            e=np.clip(fill*r.uniform(.55,1.25,3)*r.uniform(.8,1.1),0,1); a=r.uniform(0,6.28); mx,my,R=(x0+x1)/2,(y0+y1)/2,max(x1-x0,y1-y0)/2; sh=skia.GradientShader.MakeLinear([skia.Point(float(mx-R*math.cos(a)),float(my-R*math.sin(a))),skia.Point(float(mx+R*math.cos(a)),float(my+R*math.sin(a)))],[C(fill).toColor(),C(e).toColor()])
        c.drawPath(path,s.P(fill,shader=sh)); c.save(); c.clipPath(path,skia.ClipOp.kIntersect,True); D=max(x1-x0,y1-y0)
        for _ in range(int(r.integers(0,3))):                       # shadows of the cel
            n=int(r.integers(4,9)); t=np.linspace(0,6.28,n,endpoint=False); q=np.stack([r.uniform(x0,x1)+D*r.uniform(.2,.6)*np.cos(t)*(1+r.normal(0,.3,n)),r.uniform(y0,y1)+D*r.uniform(.2,.6)*np.sin(t)*(1+r.normal(0,.3,n))],1)
            k=fill*np.array([.72,.68,.8])*r.uniform(.75,1.15) if r.random()<.7 else fill*.6+.4; c.drawPath(smooth(q,True,1 if r.random()<.6 else .2),s.P(np.clip(k,0,1),blur=0 if r.random()<.8 else D*r.uniform(.02,.12)))
        if soft: s.hairlines(box,fill)
        c.restore()
        if ink is not None:
            p=skia.Paint(AntiAlias=True,Style=skia.Paint.kStroke_Style,StrokeWidth=float(w),StrokeJoin=skia.Paint.kRound_Join,StrokeCap=skia.Paint.kRound_Cap); p.setColor4f(C(s.bold(ink)),None); c.drawPath(path,p)
    def folds(s,path,fill,box):
        """soft pale strokes on skin and cloth, airbrushed: folds, wrinkles, shadows of twigs. No lines: as soft and as pale in the answer"""
        q=np.random.default_rng([s.seed,17,int(abs(box[0])*3+fill[0]*999)]); x0,y0,x1,y1=box
        if q.random()>.35: return
        s.c.save(); s.c.clipPath(path,skia.ClipOp.kIntersect,True); col=np.asarray(fill)*q.uniform(.6,.92)*np.array([1,.93,.95]); z=float(q.uniform(2.4,3.6)); D=max(x1-x0,y1-y0)
        for _ in range(int(q.integers(2,8))):
            a=np.array([q.uniform(x0,x1),q.uniform(y0,y1)]); L=D*q.uniform(.08,.4); an=q.uniform(0,6.28); d=np.array([math.cos(an),math.sin(an)])*L; b=[a,a+d*.33+q.normal(0,L*.12,2),a+d*.66+q.normal(0,L*.12,2),a+d]; s.c.drawPath(taper(bez(b),float(q.uniform(4,10)),q.uniform(0,1),q.uniform(0,1),.5),s.P(np.clip(col,0,1),blur=z))
        s.c.restore()
    def hairlines(s,box,fill):
        r=s.r; x0,y0,x1,y1=box; ink=np.asarray(fill)*r.uniform(.3,.8)
        for _ in range(int(r.integers(2,9))):
            a=np.array([r.uniform(x0,x1),r.uniform(y0,y1)]); q=[a+r.normal(0,(x1-x0)*.18,2)*k for k in range(4)]; s.stroke(bez(q),ink,s.width(r.uniform(.3,.9)),0 if r.random()<.6 else None,0)
    # backgrounds
    def background(s):
        r,c,W,H=s.r,s.c,s.W,s.H; a,b=s.pal.fill(),s.pal.fill(); k=r.random()
        sh=skia.GradientShader.MakeLinear([skia.Point(float(r.uniform(0,W)),0),skia.Point(float(r.uniform(0,W)),H)],[C(a).toColor(),C(a*.6+b*.4).toColor()]); 
        p0,p1=(.06,.15) if s.retro else (.13,.3)
        if k<p0: c.drawPaint(s.P(a)); 
        elif k<p1: c.drawPaint(s.P(a,shader=sh)); s.shapes(few=True)
        else:
            B=float(r.choice([0,0,0,3,5,8,14,25])); f=None; painted=r.random()<(.85 if s.retro else .65); wet=r.uniform(.8,1.9) if s.retro else r.uniform(0,1.1)
            if painted: B=max(B,wet)*(1 if not s.answer or B>=5 else .8)       # paint keeps its own softness: only lines are meant to be crisp
            if B>.3: f=skia.Paint(); f.setImageFilter(skia.ImageFilters.Blur(B,B,skia.TileMode.kClamp))
            c.saveLayer(None,f); c.drawPaint(s.P(a,shader=sh)); 
            if painted: s.paint(a,b)
            if painted and r.random()<.75: s.paper()
            for _ in range(int(r.integers(0,4))):
                (s.building if r.random()<.6 else s.shapes)()
            if r.random()<.3: s.leaves(a,b)
            c.restore()
    def paper(s):
        """grain of paper, dry brush and clouds of pigment, the same in question and answer"""
        import cv2
        r,W,H=s.r,s.W,s.H; q=np.random.default_rng(int(r.integers(1<<31))); n=np.zeros((H,W),np.float32); dry=r.random()<.4
        for z in (1.2,2.5,5,11,24,60):
            k=max(1,int(z/2.5)); t=q.standard_normal((H//k+1,W//k+1)).astype(np.float32); t=cv2.GaussianBlur(t,(0,0),*((z/k*3.5,z/k*.7) if dry else (z/k,z/k))); n+=cv2.resize(t/t.std(),(W,H),interpolation=cv2.INTER_LINEAR)*float(r.uniform(0,1))
        n/=n.std(); a=float(np.exp(r.uniform(math.log(.05),math.log(.32)))); g=np.clip(128+n*52,0,255).astype(np.uint8); i=skia.Image.fromarray(np.dstack([g,g,g,np.full_like(g,255)]).copy(),colorType=skia.kRGBA_8888_ColorType); p=skia.Paint(); p.setAlphaf(a); p.setBlendMode(skia.BlendMode.kOverlay); s.c.drawImage(i,0,0,skia.SamplingOptions(),p)
    def paint(s,a,b):
        """strokes of a brush, large ones first, their colours going slowly over the picture"""
        r,c,W,H=s.r,s.c,s.W,s.H; gx=[r.random((6,10)) for _ in range(5)]
        def field(k,x,y):
            u,v=min(8.999,x/W*9),min(4.999,y/H*5); i,j=int(v),int(u); f,g=v-i,u-j; q=gx[k]; return (q[i,j]*(1-g)+q[i,j+1]*g)*(1-f)+(q[i+1,j]*(1-g)+q[i+1,j+1]*g)*f
        d=s.pal.fill(); rough=r.uniform(.02,.14); wet=float(r.choice([0,.25,.6,.95])); far=float(np.exp(r.uniform(math.log(.05),math.log(.35)))); base=float(np.exp(r.uniform(math.log(40),math.log(260))))
        for size,n in ((base,int(r.integers(120,300))),(base*.45,int(r.integers(200,700))),(base*.16,int(r.integers(200,1300)))):
            n=int(n*(W*H)/(3840*2160)); X=r.uniform(0,W,n); Y=r.uniform(0,H,n)
            for x,y in zip(X,Y):
                t,u,ang=field(0,x,y),field(1,x,y),field(2,x,y)*6.28+r.normal(0,.35); col=a*(1-t)+b*t; col=col*(1-u*.7)+d*u*.7; col=np.clip(col*(1+r.normal(0,rough*2))+r.normal(0,rough*.35,3),0,1); L=size*r.uniform(1,3.5); v=np.array([math.cos(ang),math.sin(ang)])*L/2; m=np.array([-v[1],v[0]])*r.normal(0,.3); o=np.array([x,y])
                p=skia.Paint(AntiAlias=True,Style=skia.Paint.kStroke_Style,StrokeWidth=float(size*r.uniform(.3,1)),StrokeCap=skia.Paint.kRound_Cap); p.setColor4f(C(col,r.uniform(.25,.9)),None); on,z=r.random()<wet,r.uniform(.3,1.)*far*p.getStrokeWidth()
                if on and z>.6: p.setMaskFilter(skia.MaskFilter.MakeBlur(skia.kNormal_BlurStyle,float(z)))
                q=skia.Path(); q.moveTo(*map(float,o-v)); q.quadTo(*map(float,o+m),*map(float,o+v)); c.drawPath(q,p)
        if r.random()<(.6 if s.retro else .4): s.streaks(a,b)
        for _ in range(int(os.environ.get('STREAKS','0'))): s.streaks(a,b)
    def streaks(s,a,b):
        """thin soft strokes of dark paint: folds of a curtain, bark, boards, cracks, creases in rock. They look like lines but are paint, and stay as soft in the answer as in the question"""
        r,c,W,H=s.r,s.c,s.W,s.H
        for _ in range(int(r.integers(1,5))):
            x,y=r.uniform(0,W),r.uniform(0,H); an=r.choice([math.pi/2,0,r.uniform(0,6.28)])+r.normal(0,.1); d=np.array([math.cos(an),math.sin(an)]); o=np.array([-d[1],d[0]]); gap=float(np.exp(r.uniform(math.log(18),math.log(150)))); Lm=float(np.exp(r.uniform(math.log(60),math.log(1500)))); w0=float(np.exp(r.uniform(math.log(2.5),math.log(15)))); soft=float(np.exp(r.uniform(math.log(.7),math.log(4)))); loose=r.uniform(.01,.12); dark=r.uniform(.3,.85); full=r.uniform(.3,1); col=np.asarray(a if r.random()<.5 else b)
            for i in range(int(r.integers(5,45))):
                L=Lm*r.uniform(.2,1.2); u=np.array([x,y])+o*gap*i*r.uniform(.7,1.3)+d*r.normal(0,Lm*.4); q=bez([u,u+d*L*.33+r.normal(0,L*loose,2),u+d*L*.66+r.normal(0,L*loose,2),u+d*L],40); w=w0*np.exp(r.normal(0,.4)); wob=np.clip(1+.4*np.interp(np.arange(40),np.linspace(0,40,9),r.normal(0,1,9)),.2,2); k=np.clip(col*(dark*r.uniform(.8,1.2) if r.random()<.85 else r.uniform(1.1,1.5)),0,1)
                c.drawPath(taper(q,w,r.uniform(0,.8),r.uniform(0,.8),float(r.uniform(.2,.8)),wob),s.P(k,full*r.uniform(.4,1),blur=soft*r.uniform(.7,1.4)))
    def leaves(s,a,b):
        r,c,W,H=s.r,s.c,s.W,s.H; z=float(np.exp(r.uniform(math.log(8),math.log(45)))); x,y=r.uniform(0,W),r.uniform(0,H); col=hsv(r.uniform(.2,.42),r.uniform(.2,.8),r.uniform(.3,.8)) if r.random()<.7 else s.pal.fill()
        for _ in range(int(r.integers(200,900))):
            o=np.array([x,y])+r.normal(0,1,2)*np.array([W*.13,H*.16]); an=r.uniform(0,6.28); v=np.array([math.cos(an),math.sin(an)])*z*r.uniform(.5,1.6); m=np.array([-v[1],v[0]])*r.uniform(.2,.6); p=skia.Path(); p.moveTo(*map(float,o-v)); p.quadTo(*map(float,o+m),*map(float,o+v)); p.quadTo(*map(float,o-m),*map(float,o-v)); c.drawPath(p,s.P(np.clip(col*r.uniform(.5,1.4),0,1),r.uniform(.6,1)))
    def building(s):
        """straight thin lines at every slant, windows, tiles, boards"""
        r,c,W,H=s.r,s.c,s.W,s.H; w=r.uniform(.12,.6)*W; h=r.uniform(.15,.8)*H; x,y=r.uniform(-.1*W,W),r.uniform(-.1*H,H); c.save(); M=skia.Matrix(); M.setAll(1,float(r.normal(0,.35)),0,float(r.normal(0,.35)),1,0,0,0,1); c.translate(float(x),float(y)); c.concat(M); f=s.pal.fill(); ink=s.inkof(f); lw=s.width(r.choice([.35,.5,.7,1])); box=skia.Rect.MakeWH(float(w),float(h)); c.drawRect(box,s.P(f))
        nx,ny=int(r.integers(1,14)),int(r.integers(1,14)); st=skia.Paint(AntiAlias=True,Style=skia.Paint.kStroke_Style,StrokeWidth=lw); st.setColor4f(C(s.bold(ink)),None); k=r.random()
        if k<.5:
            for i in range(nx):
                for j in range(ny):
                    q=skia.Rect.MakeXYWH(float(w*(i+.15)/nx),float(h*(j+.15)/ny),float(w*.7/nx),float(h*.7/ny)); 
                    if r.random()<.85: c.drawRect(q,s.P(np.clip(f*r.uniform(.4,1.4),0,1)))
                    if r.random()<.8: c.drawRect(q,st)
        else:
            for i in range(nx*2): c.drawLine(float(w*i/nx/2),0,float(w*i/nx/2),float(h),st)
            for j in range(ny if r.random()<.6 else 0): c.drawLine(0,float(h*j/ny),float(w),float(h*j/ny),st)
        if r.random()<.7: c.drawRect(box,st)
        c.restore()
    # figures
    def shapes(s,few=False):
        r,W,H=s.r,s.W,s.H
        for _ in range(int(r.integers(2,5) if few else r.integers(4,16))):
            n=int(r.integers(3,10)); R=float(np.exp(r.uniform(math.log(25),math.log(700)))); x,y=r.uniform(0,W),r.uniform(0,H); t=np.linspace(0,6.283,n,endpoint=False)+r.uniform(0,6); q=np.stack([x+R*np.cos(t)*(1+r.normal(0,.25,n)),y+R*r.uniform(.4,1)*np.sin(t)*(1+r.normal(0,.25,n))],1); f=s.pal.fill(); s.shaded(smooth(q,True,1 if r.random()<.65 else 0),f,(x-R,y-R,x+R,y+R),s.inkof(f) if r.random()<.75 else None,s.width(),r.random()<.3)
    def cloth(s):
        r,W,H=s.r,s.W,s.H; x,y=r.uniform(0,W),r.uniform(0,H); R=r.uniform(.12,.4)*W; q=[(x-R*r.uniform(.3,.6),y-R*.6),(x+R*r.uniform(.2,.6),y-R*.7),(x+R*r.uniform(.5,1),y+R*.2),(x+R*r.uniform(.4,1.1),y+R),(x-R*.2,y+R*1.1),(x-R,y+R*.8)]; f=s.pal.fill(); ink=s.inkof(f); w=s.width(); p=smooth(q,True,.9); s.shaded(p,f,(x-R,y-R,x+R,y+R),ink,w); s.folds(p,f,(x-R,y-R,x+R,y+R)); s.c.save(); s.c.clipPath(p,skia.ClipOp.kIntersect,True)
        for _ in range(int(r.integers(4,18))):
            a=np.array([x+r.uniform(-R,R),y+r.uniform(-R,R)]); L=R*r.uniform(.1,.7); an=r.normal(1.4,.5); d=np.array([math.cos(an),math.sin(an)])*L; b=[a,a+d*.33+r.normal(0,L*.12,2),a+d*.66+r.normal(0,L*.12,2),a+d]
            if r.random()<.5: s.c.drawPath(taper(bez(b),L*r.uniform(.05,.25),0,0,.5),s.P(np.clip(f*r.uniform(.55,.85),0,1)))
            s.stroke(bez(b),ink,s.width(r.uniform(.4,1.1)),0 if r.random()<.5 else None,0)
        s.c.restore()
    def face(s,few=False):
        r,c,W,H=s.r,s.c,s.W,s.H; R=float(np.exp(r.uniform(*((math.log(36),math.log(150)) if few else (math.log(150),math.log(1500)))))); x,y=r.uniform(.05*W,.95*W),r.uniform(.05*H,.95*H); c.save(); c.translate(float(x),float(y)); c.rotate(float(r.normal(0,18))); c.scale(float(r.choice([-1,1])*r.uniform(.8,1.1)),1.)
        z=R/600; W1=lambda f=1.: float(np.clip(s.lw*f*np.exp(r.normal(0,.25))*min(1.5,max(.55,z**.5)),1.,18)); skin=hsv(.05+r.normal(0,.015),r.uniform(.08,.45),r.uniform(.75,1)); hair=s.pal.fill(); ink=s.inkof(skin); hink=s.inkof(hair)
        s.lock(hair,hink,R,W1,back=True)
        j=r.uniform(.65,.9); q=np.array([(-.78,-.5),(-.8,.1),(-.62,.5),(-.18,.93),(.18,.93),(.62,.5),(.8,.1),(.78,-.5),(0,-1)])*R*np.array([j,1]); p=smooth(q,True,.95); face=p; s.shaded(p,skin,(-R*j,-R,R*j,R),ink,W1()); s.folds(p,skin,(-R*j,-R,R*j,R))
        for e in (-1,1): s.eye(e*.4*R*j,.08*R,R*r.uniform(.17,.25),e,ink,W1)
        # nose, mouth, cheeks
        s.stroke(bez([np.array(v)*R for v in ((.02,.32),(.05,.38),(.0,.42),(-.02,.41))]),ink,W1(.6),0,0)
        m=r.uniform(.05,.25); o=r.uniform(0,.14); mp=np.array([(-m,.62),(-m*.4,.62+o*.4),(m*.4,.62+o*.4),(m,.62)])*R
        if r.random()<.45: qq=smooth(np.array([(-m,.6),(0,.59),(m,.6),(m*.6,.62+o),(-m*.6,.62+o)])*R,True,.8); s.shaded(qq,hsv(.99,r.uniform(.4,.8),r.uniform(.3,.7)),(-m*R,.6*R,m*R,.8*R),ink,W1(.7))
        else: s.stroke(bez(mp),ink,W1(.8),0,0)
        if r.random()<.5:
            for e in (-1,1):
                for k in range(int(r.integers(2,5))): a=np.array([e*.45*R+k*.05*R,.36*R]); s.stroke(bez([a,a+[-.01*R,.03*R],a+[-.02*R,.06*R],a+[-.03*R,.09*R]]),hsv(.99,.5,.85),W1(.5),0,0)
        if r.random()<.6:          # hair throws a shadow on the skin: a narrow band or wedge beside its line, without a line of its own
            st=r.bit_generator.state; q=np.random.default_rng([s.seed,13,int(abs(x)*7)]); d=float(np.exp(q.uniform(math.log(7),math.log(34)))); an=q.normal(math.pi/2,.8); sh=np.clip(skin*np.array([.80,.70,.68])*q.uniform(.9,1.12),0,1) if q.random()<.7 else np.clip(skin*np.array([.76,.74,.82]),0,1)
            c.save(); c.clipPath(face,skia.ClipOp.kIntersect,True); s.c=skia.Surface(8,8).getCanvas(); s.lock(hair,hink,R,W1,back=False,cast=(c,sh,d*math.cos(an),d*math.sin(an),0. if q.random()<.6 else float(q.uniform(1,3.5)))); s.c=c; c.restore(); r.bit_generator.state=st
        s.lock(hair,hink,R,W1,back=False)
        for e in (-1,1): a=np.array([e*.4*R*j,-.28*R]); s.stroke(bez([a+[-.17*R,.03*R],a+[-.05*R,-.05*R],a+[.06*R,-.05*R],a+[.18*R,.02*R]]),hink,W1(r.uniform(.8,2.2)),0,0)
        c.restore()
    def lock(s,hair,ink,R,W1,back,cast=None):
        """hair: pointed locks that lie over each other, thin lines inside, a band of light"""
        r,c=s.r,s.c; n=int(r.integers(5,16)); L=r.uniform(.5,1.6) if not back else r.uniform(1.2,3)
        for i in r.permutation(n):
            t=(i+.5)/n*2-1; a=np.array([t*.75*R,-.95*R*math.sqrt(max(0,1-(t*.7)**2))]); an=math.pi/2+t*(-.5 if back else .35)+r.normal(0,.18); ln=R*L*r.uniform(.6,1.1); d=np.array([-math.cos(an),math.sin(an)]); o=np.array([d[1],-d[0]]); w=R*r.uniform(.09,.26)*(2 if back else 1); bend=r.normal(0,.18)*ln
            tip=a+d*ln+o*bend; l=bez([a-o*w,a-o*w+d*ln*.4,tip-d*ln*.35-o*w*.4,tip],40); q=bez([tip,tip-d*ln*.35+o*w*.4,a+o*w+d*ln*.4,a+o*w],40); p=skia.Path(); p.addPoly([skia.Point(*map(float,v)) for v in np.concatenate([l,q])],True)
            if cast: k,col,dx,dy,z=cast; k.save(); k.translate(dx,dy); k.drawPath(p,s.P(col,blur=z)); k.restore()
            f=np.clip(hair*(.72 if back else 1)*r.uniform(.92,1.06),0,1); x0,y0=np.minimum(a,tip)-w; x1,y1=np.maximum(a,tip)+w; c.drawPath(p,s.P(f)); c.save(); c.clipPath(p,skia.ClipOp.kIntersect,True)
            if r.random()<.5: c.drawPath(taper(bez([a+o*w*.4,a+o*w*.5+d*ln*.4,tip-d*ln*.3,tip]),w*.8,.6,0,.3),s.P(np.clip(f*np.array([.7,.66,.78]),0,1)))
            if r.random()<.35: u=a+d*ln*r.uniform(.15,.4); c.drawPath(taper(bez([u-o*w,u-o*w*.3+d*w*.4,u+o*w*.3+d*w*.4,u+o*w]),w*.35,.2,.2,.5),s.P(np.clip(f*.5+.5,0,1)))
            c.restore()
            w0=W1(); s.stroke(l,ink,w0,1,.3); s.stroke(q,ink,w0,.3,1)
            for _ in range(int(r.integers(0,4))): v=r.uniform(-.6,.6); s.stroke(bez([a+o*w*v+d*ln*r.uniform(0,.4),a+o*w*v+d*ln*.5,tip-d*ln*.4+o*w*v*.4,tip-d*ln*r.uniform(.05,.3)]),ink,W1(r.uniform(.25,.7)),0,0)
    def eye(s,x,y,e,side,ink,W1):
        r,c=s.r,s.c; h=e*r.uniform(.8,1.6); col=hsv(r.random(),r.uniform(.3,.95),r.uniform(.4,.95)); u=bez([np.array(v) for v in ((x-e,y+.1*h),(x-e*.6,y-h*.75),(x+e*.5,y-h*.8),(x+e,y-.05*h))]); d=bez([np.array(v) for v in ((x+e,y-.05*h),(x+e*.8,y+h*.6),(x-e*.5,y+h*.75),(x-e,y+.1*h))]); p=skia.Path(); p.addPoly([skia.Point(*map(float,v)) for v in np.concatenate([u,d])],True); c.drawPath(p,s.P([.96,.96,.98])); c.save(); c.clipPath(p,skia.ClipOp.kIntersect,True); ix=x+r.normal(0,.12)*e; iw,ih=e*.62,h*.72
        o=skia.Rect.MakeXYWH(float(ix-iw),float(y-ih),float(2*iw),float(2*ih)); sh=skia.GradientShader.MakeLinear([skia.Point(0,float(y-ih)),skia.Point(0,float(y+ih))],[C(col*.35).toColor(),C(np.clip(col*1.25,0,1)).toColor()]); c.drawOval(o,s.P(col,shader=sh)); c.drawOval(skia.Rect.MakeXYWH(float(ix-iw*.42),float(y-ih*.42),float(iw*.84),float(ih*.84)),s.P(col*.12))
        st=skia.Paint(AntiAlias=True,Style=skia.Paint.kStroke_Style,StrokeWidth=W1(.8)); st.setColor4f(C(s.bold(col*.2)),None); c.drawOval(o,st)
        for _ in range(int(r.integers(0,14))): a=r.uniform(0,6.28); s.stroke(np.array([[ix+iw*.5*math.cos(a),y+ih*.5*math.sin(a)],[ix+iw*.7*math.cos(a),y+ih*.7*math.sin(a)],[ix+iw*.92*math.cos(a),y+ih*.92*math.sin(a)]]),np.clip(col*r.choice([.4,1.6]),0,1),W1(.4),1,0)
        c.drawPath(taper(u+np.array([0,h*.12]),h*.3,.2,.4,.5),s.P([.2,.15,.3],.35)); c.restore()
        for v,k in ((.45,.3),(-.35,.14)): c.drawOval(skia.Rect.MakeXYWH(float(ix-iw*v-iw*k),float(y-ih*v*.9-ih*k),float(iw*2*k),float(ih*2*k)),s.P([1,1,1]))
        s.stroke(u,ink*.7,max(W1(2.2),e*r.uniform(.08,.22)),.4,.8); s.stroke(d[12:40],ink,W1(.7),0,0)
        for k in range(int(r.integers(0,6))): t=u[int(r.integers(4,44))]; v=np.array([(t[0]-x)*r.uniform(.2,.4)+side*e*.1,-h*r.uniform(.1,.3)]); s.stroke(np.array([t,t+v*.5+[0,.02*h],t+v]),ink*.7,W1(1),1,0)
        if r.random()<.7: s.stroke(u[6:42]+np.array([0,-h*.22]),ink,W1(.5),0,0)
        if r.random()<.65:
            w=max(W1(1.6),e*r.uniform(.05,.14)); t=u[-3 if side>0 else 2]; s.fan(t,(0 if side>0 else math.pi)+side*r.normal(-.25,.25),e*r.uniform(.25,.75),w,int(r.integers(1,5)),r.uniform(.08,.35),ink*.7)
            for k in range(int(r.integers(0,5))): t=u[int(r.integers(6,42))]; s.fan(t,-math.pi/2+(t[0]-x)/e*.7+r.normal(0,.15),h*r.uniform(.15,.5),w*r.uniform(.4,.9),int(r.choice([1,1,2])),r.uniform(.1,.4),ink*.7)
    def vector(s,L):
        r,c=s.r,s.c; f=L[int(r.integers(len(L)))]; z=float(np.exp(r.uniform(math.log(150),math.log(1900)))); d=dom(f); w=d.containerSize().width() or 1024; 
        if w<=0: w=1024
        c.save(); c.translate(float(r.uniform(-.2*s.W,.95*s.W)),float(r.uniform(-.3*s.H,.8*s.H))); c.rotate(float(r.normal(0,14))); c.scale(z/w,z/w)
        try: d.render(c)
        finally: c.restore()
    def hatch(s):
        """many lines side by side: speed lines, folds, shadows, rain"""
        r,W,H=s.r,s.W,s.H; x,y=r.uniform(0,W),r.uniform(0,H); an=r.uniform(0,6.28); d=np.array([math.cos(an),math.sin(an)]); o=np.array([-d[1],d[0]]); g=r.uniform(5,40); ink=s.inkof(s.pal.fill()) if r.random()<.7 else np.ones(3)*r.uniform(.7,1); f=r.uniform(.3,1.1); fan=r.normal(0,.01)
        for i in range(int(r.integers(8,60))):
            a=np.array([x,y])+o*i*g*r.uniform(.8,1.2); L=r.uniform(80,900); e=d+o*fan*i; s.stroke(np.array([a+e*L*t for t in np.linspace(0,1,12)]),ink,s.width(f),None,0,r.uniform(.5,1))
    def strays(s):
        r,W,H=s.r,s.W,s.H
        for _ in range(int(r.integers(5,30))):
            a=np.array([r.uniform(0,W),r.uniform(0,H)]); q=[a+r.normal(0,r.uniform(40,500),2)*k for k in range(4)]; s.stroke(bez(q,40),s.inkof(s.pal.fill()) if r.random()<.75 else np.ones(3),s.width(float(np.exp(r.normal(-.35,.5)))),alpha=1 if r.random()<.7 else r.uniform(.3,.9))
    def fan(s,o,an,ln,w,n,spread,ink,both=False):
        """pointed strokes that leave one place side by side: lashes, tips of hair, folds. Where they part there is a narrow gap, and each ends in a point"""
        r=s.r; d0=np.array([math.cos(an),math.sin(an)]); q0=np.array([-d0[1],d0[0]]); step=w*r.uniform(.5,1.25); b0=r.normal(0,.22)
        for i in range(n):
            k=i-(n-1)/2; a=an+k*spread+r.normal(0,spread*.3); d=np.array([math.cos(a),math.sin(a)]); q=np.array([-d[1],d[0]]); L=ln*r.uniform(.45,1.1); u=np.asarray(o)+q0*k*step; c=b0+r.normal(0,.08); P=bez([u-d*L*.08,u+d*L*.3+q*L*c*.4,u+d*L*.65+q*L*c*.8,u+d*L+q*L*c],36); wi=max(1.4,w*r.uniform(.6,1.2)); s.c.drawPath(taper(P,wi,1. if not both else 0.,0.,float(r.uniform(0.02,.35))),s.P(s.bold(ink)))
    def spikes(s):
        r,W,H=s.r,s.W,s.H; ink=s.inkof(s.pal.fill()); x,y=r.uniform(0,W),r.uniform(0,H); w=s.lw*float(np.exp(r.uniform(math.log(.7),math.log(4)))); an=r.uniform(0,6.28); d=np.array([math.cos(an),math.sin(an)]); o=np.array([-d[1],d[0]]); m=int(r.integers(2,14)); gap=w*r.uniform(3,14); bend=r.normal(0,.0012); turn=r.normal(0,.12); lash=r.random()<.6; P=[]
        for i in range(m):
            t=(i-(m-1)/2)*gap; p=np.array([x,y])+o*t+d*bend*t*t; P.append(p); s.fan(p,an+turn*(i-(m-1)/2)+r.normal(0,.08),w*float(np.exp(r.uniform(math.log(4),math.log(16)))),w,int(r.choice([1,2,2,3,4])),r.uniform(.03,.3),ink)
        if lash and m>3: s.stroke(np.array([p-d*w*.4 for p in P]),ink,w*r.uniform(1,2.4),r.choice([0,.5]),0)          # the lid that lashes stand on, itself ending in a point
    def dots(s):
        """rows of dots, short dashes or crosses on a floor or a piece of cloth, seen at a slant: they must stay dots and not run together"""
        r,c,W,H=s.r,s.c,s.W,s.H; g=float(np.exp(r.uniform(math.log(9),math.log(60)))); k=r.random(); z=g*r.uniform(.12,.34); n=int(min(60,r.uniform(300,1500)/g)); a=r.uniform(0,3.14); t=a+r.uniform(.5,2.6); u,v=np.array([math.cos(a),math.sin(a)])*g,np.array([math.cos(t),math.sin(t)])*g*r.uniform(.5,1.3); o=np.array([r.uniform(0,W),r.uniform(0,H)])-(u+v)*n/2; p=s.P(s.inkof(s.pal.fill()) if r.random()<.6 else s.pal.fill()); row=r.random()<.4; e=r.uniform(.5,1)
        if k>.9 and z<7: k=.1        # crosses only where they can be told from dots, or small dots are taken for crosses
        if k>.72: p.setStyle(skia.Paint.kStroke_Style); p.setStrokeWidth(max(1.5,z*.7))
        for i in range(n):
            for j in range(n):
                x,y=map(float,o+u*(i+(.5 if row and j%2 else 0))+v*j)
                if not(-9<x<W+9 and -9<y<H+9): continue
                if k<=.55: c.drawOval(skia.Rect.MakeXYWH(x-z,y-z*e,2*z,2*z*e),p)
                elif k<=.72: c.save(); c.translate(x,y); c.rotate(math.degrees(a)); c.drawRoundRect(skia.Rect.MakeXYWH(-z,-z*e,2*z,2*z*e),z*.2,z*.2,p); c.restore()
                elif k<.9: d=u/g*g*.28; c.drawLine(x-float(d[0]),y-float(d[1]),x+float(d[0]),y+float(d[1]),p)
                else: c.drawLine(x-z,y-z,x+z,y+z,p); c.drawLine(x-z,y+z,x+z,y-z,p)
    def windows(s):
        """a few rows of small windows, rivets, stitches or buttons along a curve, far away: each stays the round or square dot that it is"""
        r,c,W,H=s.r,s.c,s.W,s.H; g=float(np.exp(r.uniform(math.log(8),math.log(44)))); z=g*r.uniform(.2,.38); e=r.uniform(.6,1.5); n=int(r.integers(8,70)); an=r.uniform(-.5,.5)+(math.pi/2 if r.random()<.25 else 0); o=np.array([r.uniform(0,W),r.uniform(0,H)]); bow=r.normal(0,.5)/max(n,1); f=s.pal.fill(); p=s.P(s.inkof(f) if r.random()<.75 else np.clip(np.asarray(f)*.4+.6,0,1)); q=r.uniform(.1,1); up=g*r.uniform(1.,2.6)
        for i in range(n):
            d=np.array([math.cos(an),math.sin(an)]); o=o+d*g; an+=bow
            for k in range(1+int(abs(bow*n)*7)%4):
                x,y=map(float,o+np.array([-d[1],d[0]])*up*k)
                if -40<x<W+40 and -40<y<H+40: c.save(); c.translate(x,y); c.rotate(math.degrees(an)); c.drawRoundRect(skia.Rect.MakeXYWH(-z,-z*e,2*z,2*z*e),z*q,min(z,z*e)*q,p); c.restore()
    def moles(s):
        """single small dots: moles, freckles, stars, sparks, buttons, full stops. Round ones stay round however small they are"""
        r,c,W,H=s.r,s.c,s.W,s.H; near=r.random()<.4; n=int(np.exp(r.uniform(math.log(6),math.log(140)))); o=np.array([r.uniform(0,W),r.uniform(0,H)]); R=r.uniform(60,700); one=s.inkof(s.pal.fill()); m=r.uniform(.6,2.1); light=r.random()<.3
        for _ in range(n):
            z=float(np.clip(np.exp(r.normal(m,.35)),1.2,11)); x,y=map(float,o+r.normal(0,R,2)) if near else (float(r.uniform(0,W)),float(r.uniform(0,H))); e=float(r.uniform(.7,1)); k=r.random(); col=one if k<.6 else s.inkof(s.pal.fill()); col=np.clip(np.asarray(col)*.2+.8,0,1) if light else col
            c.save(); c.translate(x,y); c.rotate(float(r.uniform(0,180))); c.drawOval(skia.Rect.MakeXYWH(-z,-z*e,2*z,2*z*e),s.P(col)); c.restore()
    def unsharp(s,q):
        """single things out of focus among crisp ones, without a line: posts and bars before a bright window, corners of furniture, flakes, patches of light, letters that glow. Each keeps its own blur, also where it is soft on one side only"""
        c,W,H=s.c,s.W,s.H; x,y=float(q.uniform(0,W)),float(q.uniform(0,H)); k=q.random(); z=float(np.exp(q.uniform(math.log(3.6),math.log(11)))); any_=lambda lo,hi,sat=.6: hsv(q.random(),q.uniform(0,sat),q.uniform(lo,hi)); hard=q.random()<.3; c.save(); c.translate(x,y); c.rotate(float(q.normal(0,14)))
        if k<.35:                  # bars before something bright (or lights before something dark): the slope of each side has a width of its own
            h=float(q.uniform(200,1100)); g=float(np.exp(q.uniform(math.log(36),math.log(170)))); n=int(q.integers(2,12)); back,bar=any_(.85,1,.15),any_(.3,.85,.35)
            if q.random()<.25: back,bar=bar*.4,back
            c.drawRect(skia.Rect.MakeXYWH(-g,0,g*(n+1),h),s.P(back,blur=z))
            for i in range(n):
                w=g*float(q.uniform(.15,.5)); l,m=(float(np.exp(q.uniform(math.log(6),math.log(26)))) for _ in range(2)); m=l if q.random()<.6 else m; b=w+l+m; t=np.linspace(0,1,7); f=t*t*(3-2*t); at=np.concatenate([t*l,l+w+t*m])/b; sh=skia.GradientShader.MakeLinear([skia.Point(g*i,0),skia.Point(g*i+b,0)],[C(bar,float(v)).toColor() for v in np.concatenate([f,1-f])],[float(v) for v in at]); c.drawRect(skia.Rect.MakeXYWH(g*i,0,b,h),s.P(bar,shader=sh))
        elif k<.62:                # a corner, a board, a cushion, with a band of light on it
            w,h=float(q.uniform(80,900)),float(q.uniform(80,600)); f=any_(.25,1); p=skia.Path(); p.addRoundRect(skia.Rect.MakeWH(w,h),float(q.uniform(0,min(w,h)*.45)),float(q.uniform(0,min(w,h)*.45))); c.drawPath(p,s.P(f,blur=z)); c.save(); c.clipPath(p,skia.ClipOp.kIntersect,True); u=float(q.uniform(0,h)); c.rotate(float(q.normal(0,20))); c.drawRect(skia.Rect.MakeXYWH(-w,u,3*w,float(q.uniform(.1,.4)*h)),s.P(np.clip(f*q.uniform(.6,1.5),0,1),q.uniform(.4,1),blur=z*float(q.uniform(1,1.8)))); c.restore()
        elif k<.85:                # flakes, sparks, patches of light: soft all round, or cut on one side by what lies before them
            f=any_(.75,1,.3) if q.random()<.75 else any_(.1,.9,.9); R=float(q.uniform(100,700))
            for _ in range(int(q.integers(4,26))):
                e=float(np.exp(q.uniform(math.log(5),math.log(48)))); b=min(z*float(q.uniform(.7,1.2)),e*.7); b=max(b,2.6); u,v=map(float,q.normal(0,R,2)); t=np.linspace(0,6.283,6,endpoint=False); p=smooth(np.stack([u+e*np.cos(t)*(1+q.normal(0,.22,6)),v+e*float(q.uniform(.5,1))*np.sin(t)*(1+q.normal(0,.22,6))],1),True); c.save()
                if hard: c.clipRect(skia.Rect.MakeXYWH(u-9*e,v-9*e,18*e,9*e+e*float(q.uniform(0,.5))),skia.ClipOp.kIntersect,True)
                c.drawPath(p,s.P(f,q.uniform(.6,1),blur=b)); c.restore()
        else:                      # lit letters and lamps: the shape is crisp, its coloured glow runs out softly, and nothing dark lies between them
            h_=q.uniform(0,.16) if q.random()<.6 else q.random(); core,glow=hsv(h_,q.uniform(.05,.4),1),hsv(h_-.04,q.uniform(.7,1),q.uniform(.75,1)); e=float(q.uniform(12,60)); ps=[]
            for i in range(int(q.integers(3,12))):
                t=np.linspace(0,6.283,5,endpoint=False)+q.uniform(0,6); ps.append(smooth(np.stack([i*e*1.9+e*np.cos(t)*(1+q.normal(0,.25,5)),e*np.sin(t)*(1+q.normal(0,.25,5))],1),True,float(q.choice([0,.5,1]))))
            for b in (e*.9,e*.35):
                for p in ps: c.drawPath(p,s.P(glow,.8,blur=b))
            for p in ps: c.drawPath(p,s.P(core))
        c.restore()
    def stains(s,q):
        """faint broad streaks, smudges and dips on walls, wood, rock and cloth: a few steps darker or lighter than the ground, wide and soft. No cracks and no pen lines: as faint and as wide in the answer"""
        c,W,H=s.c,s.W,s.H; x,y=q.uniform(0,W),q.uniform(0,H); an=float(q.choice([math.pi/2,0,q.uniform(0,6.28)])+q.normal(0,.12)); d=np.array([math.cos(an),math.sin(an)]); o=np.array([-d[1],d[0]]); L0=float(np.exp(q.uniform(math.log(70),math.log(900)))); gap=float(np.exp(q.uniform(math.log(16),math.log(90)))); w0=float(q.uniform(5,20)); z0=float(q.uniform(2.6,6)); lit=q.random()<.25; dab=q.random()<.3; a0=float(np.exp(q.uniform(math.log(.05),math.log(.26)))); col=hsv(q.random(),q.uniform(0,.5),1 if lit else q.uniform(0,.25))
        for i in range(int(q.integers(5,34))):
            u=np.array([x,y])+(q.normal(0,L0,2) if dab else o*gap*i*q.uniform(.7,1.3)+d*q.normal(0,L0*.4)); L=(w0*q.uniform(.6,2.5) if dab else L0*q.uniform(.2,1.1)); e=q.normal(0,.5) if dab else 0.; v=d*math.cos(e)+o*math.sin(e); P=bez([u,u+v*L*.33+q.normal(0,L*.05,2),u+v*L*.66+q.normal(0,L*.05,2),u+v*L],32); wob=np.clip(1+.35*np.interp(np.arange(32),np.linspace(0,32,8),q.normal(0,1,8)),.3,1.9)
            c.drawPath(taper(P,w0*float(np.exp(q.normal(0,.35))),q.uniform(.2,1),q.uniform(.2,1),float(q.uniform(.2,.8)),wob),s.P(col,a0*q.uniform(.5,1.3),blur=z0*float(q.uniform(.8,1.4))))
    def trims(s,q):
        """thin bands, chains, seams and specks of paint in a middle colour on a ground of another colour, without ink: crisp, but no lighter, no darker and no greyer than they are, and nothing dark beside them"""
        c,W,H=s.c,s.W,s.H; x,y=float(q.uniform(0,W)),float(q.uniform(0,H)); R=float(q.uniform(120,520)); h_=q.random(); pale=q.random()<.4; ground=hsv(h_,q.uniform(0,.2),q.uniform(.75,1)) if pale else hsv(h_,q.uniform(.55,1),q.uniform(.3,1)); hue=lambda: h_+q.uniform(.2,.8); mid=lambda: hsv(hue(),q.uniform(.4,.95),q.uniform(.45,.85)) if pale else hsv(hue(),q.uniform(.08,.6),q.uniform(.5,.9)); t=np.linspace(0,6.283,7,endpoint=False); p=smooth(np.stack([x+R*1.3*np.cos(t)*(1+q.normal(0,.15,7)),y+R*np.sin(t)*(1+q.normal(0,.15,7))],1),True); c.drawPath(p,s.P(ground)); c.save(); c.clipPath(p,skia.ClipOp.kIntersect,True); one=mid()
        for _ in range(int(q.integers(1,6))):
            P=bez(np.array([x,y])+q.uniform(-1.2,1.2,(4,2))*R,90); w=float(q.uniform(4,12)); wob=1+.35*np.sin(np.arange(90)*q.uniform(.4,1.6)) if q.random()<.4 else None; c.drawPath(taper(P,w,1,1,.5,wob),s.P(one if q.random()<.6 else mid()))
        for _ in range(int(q.integers(0,40))):
            e=float(q.uniform(1.6,8)); u,v=q.normal(0,R*.5,2)+np.array([x,y]); t=np.linspace(0,6.283,5,endpoint=False); c.drawPath(smooth(np.stack([u+e*np.cos(t)*(1+q.normal(0,.2,5)),v+e*np.sin(t)*(1+q.normal(0,.2,5))],1),True),s.P(one if q.random()<.6 else mid()))
        c.restore()
    def nets(s,q):
        """wire nets, fences, grids and tiles with many equal holes: every hole and both directions of the wires stay, also where one is fainter, out of focus or in the dark"""
        c,W,H=s.c,s.W,s.H; x,y=float(q.uniform(0,W)),float(q.uniform(0,H)); g=float(np.exp(q.uniform(math.log(11),math.log(64)))); n,m=(int(min(q.integers(8,70),1500/g)) for _ in range(2)); w=float(g*q.uniform(.09,.3)); z=0. if q.random()<.45 else float(q.uniform(.12,.34)*g); z=0. if z<1.5 else z; lit=q.random()<.4; v=q.uniform(.55,1) if lit else q.uniform(0,.45); col=hsv(q.random(),q.uniform(0,.35),v); a=float(np.exp(q.uniform(math.log(.18),math.log(1)))); b=a*float(q.choice([1,q.uniform(.35,1)])); u=float(q.choice([0,45,q.uniform(0,90)])+q.normal(0,4)); e=float(q.choice([90,q.uniform(55,100)])); s_=float(q.choice([1,q.uniform(.7,1.4)]))
        c.save(); c.translate(x,y); c.rotate(u); M=skia.Matrix(); M.setAll(1,float(q.normal(0,.06)),0,float(q.normal(0,.06)),1,0,float(q.normal(0,1e-4)),0,1); c.concat(M)
        if q.random()<.5: c.drawRect(skia.Rect.MakeXYWH(-g*n/2,-g*m*s_/2,g*n,g*m*s_),s.P(hsv(q.random(),q.uniform(0,.5),q.uniform(.03,.3) if lit else q.uniform(.4,1)),q.uniform(.3,1)))
        for k,(N,A,t) in enumerate(((n,a,0.),(m,b,e))):
            c.save(); c.rotate(t); L=1.05*g*(m*s_ if k==0 else n)/2; G=g if k==0 else g*s_; p=skia.Path()
            for i in range(N): o=float((i-N/2)*G); p.moveTo(o if k==0 else o,-L); p.lineTo(o,L)
            f=s.P(col,A,blur=z); f.setStyle(skia.Paint.kStroke_Style); f.setStrokeWidth(w); c.drawPath(p,f); c.restore()
        c.restore()
    def dabs(s,q):
        """leaves, grass, moss and clouds put down with a soft brush, without a line: dabs lie over each other, their rims are of mixed softness, and the gaps between them keep their middle tone"""
        c,W,H=s.c,s.W,s.H; x,y=q.uniform(0,W),q.uniform(0,H); h_=q.random() if q.random()<.4 else q.uniform(.06,.45); S=q.uniform(.1,.8); v0=q.uniform(.25,.8); e=float(np.exp(q.uniform(math.log(8),math.log(46)))); z=float(np.clip(e*q.uniform(.14,.42),2.2,9)); an=q.uniform(0,6.28); same=q.random()<.5; R=np.array([W*.16,H*.16])*q.uniform(.5,1.3); long=float(q.choice([1.3,2.2,4.]))
        if q.random()<.6: c.drawOval(skia.Rect.MakeXYWH(float(x-R[0]*2.2),float(y-R[1]*2.2),float(R[0]*4.4),float(R[1]*4.4)),s.P(hsv(h_,S,v0*.75),.9,blur=float(R[1]*.3)))
        for i in range(int(q.integers(80,420))):
            o=np.array([x,y])+q.normal(0,1,2)*R; t=an+q.normal(0,.35) if same else q.uniform(0,6.28); L=e*long*float(np.exp(q.normal(0,.3))); f=np.array([math.cos(t),math.sin(t)])*L; m_=np.array([-f[1],f[0]])/L*e*float(q.uniform(.5,1.2)); p=smooth(np.stack([o-f,o-f*.3+m_*q.uniform(.6,1.1),o+f*.5+m_*q.uniform(.5,1),o+f,o+f*.4-m_*q.uniform(.5,1),o-f*.4-m_*q.uniform(.6,1.1)]),True)
            c.drawPath(p,s.P(hsv(h_+q.normal(0,.025),S*q.uniform(.7,1.2),v0*float(np.exp(q.normal(0,.22)))),q.uniform(.45,1),blur=z*float(q.uniform(.6,1.5))))
    def words(s):
        r,c=s.r,s.c
        if not FONTS: return
        A='abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789'
        for _ in range(int(r.integers(1,5))):
            f=skia.Font(skia.Typeface.MakeFromFile(FONTS[int(r.integers(len(FONTS)))]),float(np.exp(r.uniform(math.log(26),math.log(240))))); c.save(); c.translate(float(r.uniform(0,s.W*.9)),float(r.uniform(0,s.H))); c.rotate(float(r.normal(0,10))); c.drawString(''.join(A[i] for i in r.integers(0,len(A),int(r.integers(3,18)))),0,0,f,s.P(s.pal.fill())); c.restore()
    def shade_(s,P,side,h,col,a,full=0.):
        """shade that begins at a line with all its strength and runs out softly on one side of it. full: how much of its width stays dark before it runs out"""
        c=s.c; d=np.gradient(P,axis=0); d/=np.linalg.norm(d,axis=1,keepdims=True)+1e-6; n=np.stack([-d[:,1],d[:,0]],1)*side; Q=np.concatenate([P,(P+n*h*1.5)[::-1]]); k=skia.Path(); k.addPoly([skia.Point(*map(float,v)) for v in Q],True); c.save(); c.clipPath(k,skia.ClipOp.kIntersect,True); line=skia.Path(); line.addPoly([skia.Point(*map(float,v)) for v in P],False); m=14; got=0.
        for i in range(m):        # from wide to narrow, each a little darker than all before it
            w=1-i/m; t=min(1.,(1-w)/(1-full)) if full<1 else 1.; want=a*t*t*(3-2*t); al=(want-got)/max(1-got,1e-3); got=want
            if al>.001: f=s.P(col,al,blur=max(.1,h/m*.9)); f.setStyle(skia.Paint.kStroke_Style); f.setStrokeWidth(float(2*h*w)); c.drawPath(line,f)
        c.restore()
    def under(s,q):
        """a line with soft shade close beside it, on one side: under hair, a collar, a chin, a sill. The shade is no part of the line: the line keeps its width and the shade its softness"""
        c,W,H=s.c,s.W,s.H; o=np.array([q.uniform(0,W),q.uniform(0,H)]); an=q.uniform(0,6.28); L=float(np.exp(q.uniform(math.log(90),math.log(1100)))); v=np.array([math.cos(an),math.sin(an)]); m=np.array([-v[1],v[0]]); P=bez([o,o+v*L*.33+m*q.normal(0,L*.12),o+v*L*.66+m*q.normal(0,L*.12),o+v*L],60); h=float(np.exp(q.uniform(math.log(9),math.log(80)))); w=float(np.exp(q.uniform(math.log(2.4),math.log(20)))); ground=hsv(q.random(),q.uniform(0,.4),q.uniform(.55,1)); col=np.clip(ground*q.uniform(.25,.75)*np.array([q.uniform(.8,1.1),1,q.uniform(.85,1.2)]),0,1); ink=hsv(q.random(),q.uniform(0,.8),q.uniform(0,.3))
        if q.random()<.6: R=L*.62; t=np.linspace(0,6.283,8,endpoint=False); u=o+v*L/2; c.drawPath(smooth(np.stack([u[0]+R*np.cos(t)*(1+q.normal(0,.12,8)),u[1]+R*np.sin(t)*(1+q.normal(0,.12,8))],1),True),s.P(ground))
        s.shade_(P,float(q.choice([-1,1])),h,col,float(q.uniform(.3,1)),float(q.choice([0,q.uniform(0,.7)])))
        if q.random()<.9: c.drawPath(taper(P,w,q.uniform(.1,1),q.uniform(.1,1),q.uniform(.2,.8)),s.P(ink,float(q.choice([1,q.uniform(.5,1)]))))
    def lids(s,q):
        """small half closed eyes: heavy upper lid, soft blue or grey shade under it on the white, a crease above, below a thin line that is only brown and stays so"""
        c,W,H=s.c,s.W,s.H; e=float(np.exp(q.uniform(math.log(45),math.log(330)))); an=float(q.normal(0,9)); skin=hsv(q.uniform(.02,.12),q.uniform(.05,.45),q.uniform(.6,1)); ink=hsv(q.choice([.98,.04,.07,.6]),q.uniform(.1,.8),q.uniform(.03,.24)); thin=np.clip(skin*q.uniform(.35,.75)*np.array([1.08,.94,.92]),0,1); flip=float(q.choice([-1,1])); c.save(); c.translate(float(q.uniform(0,W)),float(q.uniform(0,H))); c.rotate(an); c.scale(flip,1); gap=float(q.uniform(.28,.75))*e
        if q.random()<.75: c.drawOval(skia.Rect.MakeXYWH(-1.9*e,-1.5*e,3.8*e,3.2*e),s.P(skin,blur=float(q.choice([0,e*.2]))))
        for x0 in ((0,2.7*e) if q.random()<.5 else (0,)):
            c.save(); c.translate(float(x0),0); up=bez([np.array(p) for p in ((-e,gap*q.uniform(-.1,.2)),(-e*.5,-gap*q.uniform(.3,.6)),(e*.4,-gap*q.uniform(.3,.6)),(e,gap*q.uniform(0,.35)))],60); lo=bez([up[-1],np.array([e*.6,gap*q.uniform(.6,.8)]),np.array([-e*.5,gap*q.uniform(.65,.9)]),up[0]],60); p=skia.Path(); p.addPoly([skia.Point(*map(float,v)) for v in np.concatenate([up,lo])],True); white=np.clip(np.array([.95,.95,.97])*q.uniform(.85,1.04),0,1); c.drawPath(p,s.P(white)); c.save(); c.clipPath(p,skia.ClipOp.kIntersect,True)
            col=hsv(q.random(),q.uniform(.15,.8),q.uniform(.25,.8)); ix,r=e*float(q.normal(0,.2)),gap*float(q.uniform(.6,.85)); iy=gap*.12; sh=skia.GradientShader.MakeLinear([skia.Point(0,iy-r),skia.Point(0,iy+r)],[C(col*.5).toColor(),C(np.clip(col*1.2,0,1)).toColor()]); c.drawOval(skia.Rect.MakeXYWH(ix-r*.9,iy-r,1.8*r,2*r),s.P(col,shader=sh)); k=skia.Paint(AntiAlias=True,Style=skia.Paint.kStroke_Style,StrokeWidth=float(max(2.4,r*q.uniform(.05,.16)))); k.setColor4f(C(ink),None); c.drawOval(skia.Rect.MakeXYWH(ix-r*.9,iy-r,1.8*r,2*r),k); c.drawOval(skia.Rect.MakeXYWH(ix-r*.36,iy-r*.4,.72*r,.8*r),s.P(ink))
            for _ in range(int(q.integers(0,3))): g=r*float(q.uniform(.1,.3)); c.drawOval(skia.Rect.MakeXYWH(ix+r*float(q.uniform(-.8,.5)),iy+r*float(q.uniform(-.3,.4)),2.2*g,1.4*g),s.P(np.clip(white*q.uniform(.75,1.05),0,1)))
            if int(os.environ.get('BANDS','0')) and q.random()<.6:
                h=np.clip(max(3.,gap*float(q.uniform(.12,.5)))*(1+q.normal(0,.15)*np.sin(np.linspace(0,1,60)*q.uniform(2,9))),2.4,None); f=skia.Path(); f.addPoly([skia.Point(*map(float,v)) for v in np.concatenate([up,(up+np.stack([0*h,h+e*.03],1))[::-1]])],True); c.drawPath(f,s.P(np.clip(np.array([q.uniform(.45,.75),q.uniform(.5,.8),q.uniform(.6,.92)]),0,1),float(q.uniform(.6,1)),blur=0 if q.random()<.75 else float(q.uniform(.6,2))))
            else: s.shade_(up,1.,gap*float(q.uniform(.25,.75)),np.clip(white*np.array([q.uniform(.3,.6),q.uniform(.38,.65),q.uniform(.5,.8)]),0,1),float(q.uniform(.45,1)),float(q.choice([0,q.uniform(0,.5)]))); c.restore()
            w=max(3.,e*float(q.uniform(.05,.17))); c.drawPath(taper(up+np.array([0,-w*.35]),w,q.uniform(.3,1),q.uniform(.2,1),.5),s.P(ink)); a,b=sorted(q.integers(4,56,2)); b=max(b,a+12); c.drawPath(taper(lo[a:b],max(2.2,e*float(q.uniform(.012,.045))),.2,.2,.5),s.P(thin if q.random()<.7 else ink))
            if q.random()<.8: c.drawPath(taper(up[4:56]+np.array([0,-gap*float(q.uniform(.25,.5))]),max(2.2,e*float(q.uniform(.012,.04))),.2,.2,.5),s.P(thin if q.random()<.7 else ink))
            if q.random()<.5: f=up[-1]; c.drawPath(taper(bez([f,f+np.array([e*.1,0]),f+np.array([e*.2,gap*.1]),f+np.array([e*.35,gap*.25])]),w*.8,1,0,.05),s.P(ink))
            c.restore()
        c.restore()
    def bands(s,q):
        """flat drawn shadow with an edge of its own right beside a thick dark line: under a lid on the white and the iris, under hair on a forehead, under a hem, a sill, a roof. Line, shadow and ground are three tones, and each keeps its width"""
        c,W,H=s.c,s.W,s.H; o=np.array([q.uniform(0,W),q.uniform(0,H)]); an=q.uniform(0,6.28) if q.random()<.4 else float(q.normal(0,.25)); L=float(np.exp(q.uniform(math.log(60),math.log(700)))); v=np.array([math.cos(an),math.sin(an)]); m=np.array([-v[1],v[0]]); P=bez([o,o+v*L*.33+m*q.normal(0,L*.09),o+v*L*.66+m*q.normal(0,L*.09),o+v*L],60); w=float(np.exp(q.uniform(math.log(3),math.log(16)))); h=float(np.exp(q.uniform(math.log(2.4),math.log(20)))); side=float(q.choice([-1,1]))
        kind=q.random(); ground=np.clip(np.array([.96,.96,.98])*q.uniform(.85,1.03),0,1) if kind<.45 else hsv(q.uniform(.02,.12),q.uniform(.05,.45),q.uniform(.65,1)) if kind<.75 else hsv(q.random(),q.uniform(0,.7),q.uniform(.35,1)); shade=np.clip(ground*q.uniform(.5,.88)*np.array([q.uniform(.85,1.05),q.uniform(.9,1.02),q.uniform(.95,1.15)] if kind<.45 else [q.uniform(.95,1.1),q.uniform(.85,1),q.uniform(.8,1.05)]),0,1); ink=hsv(q.choice([.98,.04,.07,.6,q.random()]),q.uniform(0,.8),q.uniform(.02,.26))
        if q.random()<.85: R=L*.6; t=np.linspace(0,6.283,8,endpoint=False); u=o+v*L/2; c.drawPath(smooth(np.stack([u[0]+R*np.cos(t)*(1+q.normal(0,.12,8)),u[1]+R*np.sin(t)*(1+q.normal(0,.12,8))],1),True),s.P(ground))
        d=np.gradient(P,axis=0); d/=np.linalg.norm(d,axis=1,keepdims=True)+1e-6; n=np.stack([-d[:,1],d[:,0]],1)*side; t=np.linspace(0,1,60); far=(w*.5+h)*(.35+.65*np.sin(np.pi*np.clip(t*q.uniform(.7,1)+q.uniform(0,.15),0,1))**float(q.uniform(.15,.8)))*(1+q.normal(0,.12)*np.sin(t*q.uniform(3,14)+q.uniform(0,6))); k=skia.Path(); k.addPoly([skia.Point(*map(float,z)) for z in np.concatenate([P,(P+n*far[:,None])[::-1]])],True)
        c.drawPath(k,s.P(shade,blur=0 if q.random()<.75 else float(q.uniform(.6,2.2))))
        if q.random()<.3: f2=far*q.uniform(.35,.65); k=skia.Path(); k.addPoly([skia.Point(*map(float,z)) for z in np.concatenate([P,(P+n*f2[:,None])[::-1]])],True); c.drawPath(k,s.P(np.clip(shade*q.uniform(.6,.85),0,1)))        # a second, darker one closer to the line
        if q.random()<.92: c.drawPath(taper(P,w,q.uniform(.2,1),q.uniform(.1,1),q.uniform(.2,.8)),s.P(ink))
    def rimmed(s,q):
        """shapes of a middle tone with a thin outline only a little darker than their fill: brows, light hair, cloth, shadows drawn with a coloured pencil. Outline and fill stay two tones"""
        c,W,H=s.c,s.W,s.H; e=float(np.exp(q.uniform(math.log(24),math.log(170)))); o=np.array([q.uniform(0,W),q.uniform(0,H)]); fill=hsv(q.random(),q.uniform(0,.5),q.uniform(.3,.9)); line=np.clip(fill*q.uniform(.66,.92),0,1); lw=float(np.exp(q.uniform(math.log(1.6),math.log(4.5))))
        if q.random()<.6: g=hsv(q.uniform(.02,.14),q.uniform(.03,.4),q.uniform(.75,1)); t=np.linspace(0,6.283,8,endpoint=False); c.drawPath(smooth(np.stack([o[0]+e*1.7*np.cos(t)*(1+q.normal(0,.1,8)),o[1]+e*1.4*np.sin(t)*(1+q.normal(0,.1,8))],1),True),s.P(g))
        for _ in range(int(q.integers(1,4))):
            u=o+q.normal(0,e*.6,2); an=q.uniform(0,6.28) if q.random()<.5 else float(q.normal(0,.3)); a,b=e*q.uniform(.5,1),e*q.uniform(.08,.6); t=np.linspace(0,6.283,9,endpoint=False); R=np.stack([a*np.cos(t)*(1+q.normal(0,.12,9)),b*np.sin(t)*(1+q.normal(0,.12,9))],1); z=np.array([[math.cos(an),math.sin(an)],[-math.sin(an),math.cos(an)]]); p=smooth(R@z+u,True); c.drawPath(p,s.P(fill)); k=s.P(line); k.setStyle(skia.Paint.kStroke_Style); k.setStrokeWidth(lw); k.setStrokeJoin(skia.Paint.kRound_Join)
            if q.random()<.6: c.drawPath(p,k)
            else: c.save(); half=skia.Path(); half.addRect(skia.Rect.MakeXYWH(float(u[0]-3*e),float(u[1]-3*e),6*e,3*e)); c.clipPath(half,skia.ClipOp.kIntersect,True); c.drawPath(p,k); c.restore()        # only along its upper side
    def meets(s,q):
        """many lines that meet, cross and end close together, as on a small head: pointed locks over a forehead, a brow that runs under the hair, a nose, a collar in layers, folds that end free. Between them the ground stays clean right up to the corner"""
        c,W,H=s.c,s.W,s.H; e=float(np.exp(q.uniform(math.log(50),math.log(280)))); x,y=float(q.uniform(0,W)),float(q.uniform(0,H)); ground=hsv(q.uniform(.02,.13),q.uniform(.04,.5),q.uniform(.75,1)) if q.random()<.6 else hsv(q.random(),q.uniform(0,.8),q.uniform(.4,1)); ink=np.clip(ground*q.uniform(.05,.3)*np.array([1.1,1,q.uniform(.8,1.2)]),0,1) if q.random()<.8 else hsv(q.random(),q.uniform(0,.8),q.uniform(.05,.4)); w=float(np.exp(q.uniform(math.log(2.6),math.log(9)))); w=min(w,e*.085); wi=lambda f=1.: float(np.clip(w*f*np.exp(q.normal(0,.2)),1.8,14)); hair=hsv(q.choice([.11,.13,.08,q.random()]),q.uniform(.1,.8),q.uniform(.35,1))
        line=lambda P,f=1.,a=1.,b=0.: c.drawPath(taper(np.asarray(P),wi(f),a,b,float(q.uniform(.1,.6)),None if not s.retro else np.clip(1+.2*np.interp(np.arange(len(P)),np.linspace(0,len(P),7),q.normal(0,1,7)),.5,1.6)),s.P(ink)); deg=lambda a:np.array([math.cos(a),math.sin(a)])
        c.save(); c.translate(x,y); c.rotate(float(q.normal(0,22))); c.scale(float(q.choice([-1,1])),1.)
        t=np.linspace(0,6.283,8,endpoint=False); jaw=smooth(np.stack([e*1.25*np.cos(t)*(1+q.normal(0,.08,8)),e*1.25*np.sin(t)*(1+q.normal(0,.08,8))],1),True); c.drawPath(jaw,s.P(ground))
        if q.random()<.65: k=skia.Paint(AntiAlias=True,Style=skia.Paint.kStroke_Style,StrokeWidth=wi(1.1)); k.setColor4f(C(ink),None); c.drawPath(jaw,k)
        k=q.random()
        if k<.4:            # pointed locks side by side, filled, each with its outline: narrow wedges of skin between them, and brows that end at them
            n=int(q.integers(3,9)); at=np.linspace(-1,1,n+1)*e; top=-e*q.uniform(.7,1.1); tips=[np.array([(a+b)/2+q.normal(0,.14)*e,e*q.uniform(-.5,.45)]) for a,b in zip(at[:-1],at[1:])]; R=[]
            for a,b,z in zip(at[:-1],at[1:],tips): R+=[bez([np.array([a,top]),np.array([a+q.normal(0,.05)*e,top*.4]),z+np.array([-.10*e*q.uniform(.3,1),-.35*e]),z],24),bez([z,z+np.array([.10*e*q.uniform(.3,1),-.35*e]),np.array([b+q.normal(0,.05)*e,top*.4]),np.array([b,top])],24)]
            for i in range(0,len(R),2): p=skia.Path(); p.addPoly([skia.Point(*map(float,v)) for v in np.concatenate([R[i],R[i+1]])],True); c.drawPath(p,s.P(np.clip(hair*q.uniform(.94,1.05),0,1)))
            for i,P in enumerate(R): line(P,1.,q.uniform(.2,1),1.) if i%2==0 else line(P,1.,1.,q.uniform(.2,1))
            for z in tips:
                if q.random()<.6: a=z+np.array([q.normal(0,.12),q.uniform(.02,.3)])*e; d=deg(q.normal(0,.5))*e*q.uniform(.12,.45); line(bez([a-d,a-d*.3+[0,-.06*e],a+d*.4+[0,-.05*e],a+d]),q.uniform(.6,2.2),q.uniform(0,1),0.)
        elif k<.65:         # lines that start or end at another line, or a little before it
            a=q.uniform(0,6.28); d=deg(a); o=np.array([-d[1],d[0]]); P=bez([-d*e,-d*e*.3+o*q.normal(0,.3)*e,d*e*.3+o*q.normal(0,.3)*e,d*e],60); line(P,q.uniform(.9,1.8),q.uniform(.3,1),q.uniform(.3,1))
            for _ in range(int(q.integers(3,12))):
                u=P[int(q.integers(4,56))]; b=a+q.choice([-1,1])*q.uniform(.15,1.57); v=deg(b); m=np.array([-v[1],v[0]]); u=u+v*(0. if q.random()<.6 else q.uniform(1.,4.)*w); L=e*q.uniform(.12,.8); line(bez([u,u+v*L*.35+m*q.normal(0,.12)*L,u+v*L*.7+m*q.normal(0,.2)*L,u+v*L]),q.uniform(.6,1.1),q.uniform(.3,1),0. if q.random()<.7 else 1.)
        elif k<.85:         # layers with corners: collars, cuffs, steps, boards
            n=int(q.integers(2,6)); z=np.stack([np.linspace(-1,1,5),q.uniform(-.5,.5,5)],1)*e; gap=w*q.uniform(1.6,6)
            for i in range(n):
                P=z+np.array([0,(i-(n-1)/2)*gap])+q.normal(0,.01*e,z.shape); P=np.concatenate([np.linspace(P[j],P[j+1],14) for j in range(4)]); line(P,1.,1.,1.)
                if q.random()<.35: p=skia.Path(); p.addPoly([skia.Point(*map(float,v)) for v in np.concatenate([P,P[::-1]+np.array([0,gap*.8])])],True); c.drawPath(p,s.P(np.clip(hair*q.uniform(.5,1.1),0,1),.9)); line(P,1.,1.,1.)
        else:               # small pale marks on skin: freckles, a nostril, a crease, just a few shades darker than what they lie on
            soft=np.clip(ground*q.uniform(.6,.92)*np.array([1.03,.95,.92]),0,1)
            for _ in range(int(q.integers(4,26))): z=float(np.clip(np.exp(q.normal(1.1,.4)),1.6,8)); u=q.normal(0,.4*e,2); c.drawOval(skia.Rect.MakeXYWH(float(u[0])-z,float(u[1])-z,2*z,2*z*float(q.uniform(.7,1))),s.P(soft))
            for _ in range(int(q.integers(1,6))): u=q.normal(0,.5*e,2); v=deg(q.uniform(0,6.28))*e*q.uniform(.08,.5); m=np.array([-v[1],v[0]])*q.normal(0,.3); c.drawPath(taper(bez([u,u+v*.3+m,u+v*.7+m,u+v]),wi(.8),q.uniform(0,1),0.,.4),s.P(soft if q.random()<.6 else ink))
        c.restore()
    def eased(s,q):
        """two flat tones that run into each other softly, no line between them: shadows on cheeks, walls, clouds, the light at the end of a corridor. Crisp lines lie beside and across. The soft edge stays soft and gets no line"""
        c,W,H=s.c,s.W,s.H; e=float(np.exp(q.uniform(math.log(80),math.log(800)))); u=np.array([q.uniform(0,W),q.uniform(0,H)]); ground=hsv(q.random() if q.random()<.6 else q.uniform(.02,.12),q.uniform(0,.5),q.uniform(.45,1)); col=np.clip(ground*q.uniform(.45,.9)*np.array([q.uniform(.85,1.08),1,q.uniform(.9,1.15)]),0,1) if q.random()<.75 else np.clip(ground*.6+.4,0,1); z=float(np.exp(q.uniform(math.log(5),math.log(20)))); t=np.linspace(0,6.283,9,endpoint=False); blob=lambda R,f,n:smooth(np.stack([u[0]+R*np.cos(t)*(1+q.normal(0,n,9)),u[1]+R*f*np.sin(t)*(1+q.normal(0,n,9))],1),True)
        p=blob(e,q.uniform(.5,1),.1); c.save(); c.drawPath(p,s.P(ground)); c.clipPath(p,skia.ClipOp.kIntersect,True); u=u+q.normal(0,.5*e,2)
        for _ in range(int(q.integers(1,4))): c.drawPath(blob(e*q.uniform(.25,.8),q.uniform(.3,1),.22),s.P(np.clip(col*q.uniform(.95,1.05),0,1),float(q.uniform(.6,1)),blur=min(z*float(q.uniform(.7,1.4)),e*.2))); u=u+q.normal(0,.4*e,2)
        ink=np.clip(ground*q.uniform(.05,.4),0,1); w=float(np.exp(q.uniform(math.log(2.4),math.log(9))))
        for _ in range(int(q.integers(0,5))): a=u+q.normal(0,.6*e,2); an=q.uniform(0,6.28); v=np.array([math.cos(an),math.sin(an)])*e*q.uniform(.2,1); m=np.array([-v[1],v[0]])*q.normal(0,.2); c.drawPath(taper(bez([a,a+v*.3+m,a+v*.7+m,a+v]),w,q.uniform(0,1),0.,.4),s.P(ink))
        c.restore()
    def signs(s,q):
        """small signs, labels and notes with Japanese letters: many strokes close together, all of one darkness"""
        if not KANA: return
        c,W,H=s.c,s.W,s.H; z=float(np.exp(q.uniform(math.log(20),math.log(110)))); f=skia.Font(skia.Typeface.MakeFromFile(KANA[int(q.integers(len(KANA)))]),z); lit=q.random()<.4; back=hsv(q.random(),q.uniform(0,.7),q.uniform(.03,.4) if lit else q.uniform(.7,1)); col=hsv(q.random(),q.uniform(0,.6),q.uniform(.75,1) if lit else q.uniform(.03,.5)); n,m=int(q.integers(2,11)),int(min(q.integers(1,7),500/z)); tall=q.random()<.35; m=max(m,1)
        if q.random()<.3: f.setEmbolden(True)
        A=[chr(i) for i in range(0x3042,0x3094)]*2+[chr(i) for i in range(0x30a2,0x30f4)]*2+list('日本人大小中山川田東西南北駅前口出入店屋食堂酒茶水火木金土月年時分今新古高安学校病院道路電車町村市区番号注意禁止開閉押引上下左右男女子供花見春夏秋冬空海風雨雪魚肉米薬局銀行郵便館会社事務所室階段非常')
        c.save(); c.translate(float(q.uniform(0,W*.95)),float(q.uniform(0,H*.95))); c.rotate(float(q.normal(0,7))); M=skia.Matrix(); M.setAll(float(q.uniform(.7,1.1)),float(q.normal(0,.12)),0,float(q.normal(0,.06)),1,0,0,0,1); c.concat(M)
        if q.random()<.75: c.drawRect(skia.Rect.MakeXYWH(-z*.5,-z*1.2,z*1.03*(m*1.3 if tall else n)+z,z*(n*1.03 if tall else m*1.3)+z*.8),s.P(back))
        b=0. if q.random()<.75 else float(q.uniform(.03,.07)*z)
        for j in range(m):
            for i in range(n if j<m-1 else int(q.integers(1,n+1))): u,v=(j*1.3,i*1.03) if tall else (i*1.03,j*1.3); c.drawString(A[int(q.integers(len(A)))],float(u*z),float(v*z),f,s.P(col,blur=b if b>1.2 else 0))
        c.restore()
    def front(s):
        """something out of focus near the camera, or blurred by its movement"""
        r,c=s.r,s.c; f=skia.Paint()
        if r.random()<.6: b=float(r.uniform(9,45)); f.setImageFilter(skia.ImageFilters.Blur(b,b))
        else: b=float(r.uniform(12,70)); f.setImageFilter(skia.ImageFilters.Blur(*((b,.01) if r.random()<.5 else (.01,b))))
        c.saveLayer(None,f); (s.shapes if r.random()<.5 else s.cloth)(); c.restore()
    def haze(s):
        """what was sprayed and is soft on purpose: steam, tears, red cheeks, gleams, beams of the sun, motes. As soft in the answer as in the question"""
        r,c,W,H=s.r,s.c,s.W,s.H; col=np.clip(hsv(r.random(),r.uniform(0,.35),r.uniform(.75,1)),0,1) if r.random()<.75 else s.pal.fill(); lo,hi=(2.2,9) if r.random()<.6 else (5,30)
        for _ in range(int(r.integers(4,26))):
            z=float(np.exp(r.uniform(math.log(lo),math.log(hi)))); x,y=r.uniform(0,W),r.uniform(0,H); R=z*float(np.exp(r.uniform(math.log(1.3),math.log(14)))); a=float(r.uniform(.25,1)); k=r.random(); p=s.P(col if r.random()<.8 else s.pal.fill(),a,blur=z,mode=skia.BlendMode.kScreen if r.random()<.25 else None)
            if k<.55:                  # a puff of a few round pieces
                q=skia.Path()
                for _ in range(int(r.integers(1,6))): u,v=x+r.normal(0,R*.8),y+r.normal(0,R*.6); m=R*r.uniform(.4,1); q.addOval(skia.Rect.MakeXYWH(float(u-m),float(v-m*.8),float(2*m),float(1.6*m)))
                c.drawPath(q,p)
            elif k<.8:                 # a stroke
                an=r.uniform(0,6.28); L=R*r.uniform(3,12); d=np.array([math.cos(an),math.sin(an)]); o=np.array([x,y]); c.drawPath(taper(bez([o,o+d*L*.3+r.normal(0,L*.08,2),o+d*L*.7+r.normal(0,L*.08,2),o+d*L]),max(3.,R*.7),r.uniform(0,1),r.uniform(0,1),.5),p)
            else:                      # a beam
                w=float(R*r.uniform(1,5)); an=r.normal(.9,.4); d=np.array([math.cos(an),math.sin(an)])*W; o=np.array([x,y]); n=np.array([-d[1],d[0]])/W*w; q=skia.Path(); q.addPoly([skia.Point(*map(float,v)) for v in (o-d-n,o+d-n*r.uniform(1,2),o+d+n*r.uniform(1,2),o-d+n)],True); p.setAlphaf(a*.5); c.drawPath(q,p)
    def light(s):
        r,c,W,H=s.r,s.c,s.W,s.H; k=r.random(); x,y=float(r.uniform(0,W)),float(r.uniform(0,H)); col=np.clip(hsv(r.random(),r.uniform(0,.4),1),0,1); R=float(r.uniform(.1,.7)*W); a=r.uniform(.1,.6)
        sh=skia.GradientShader.MakeRadial(skia.Point(x,y),R,[C(col,a).toColor(),C(col,0).toColor()]) 
        if k<.6: c.drawPaint(s.P(col,a,mode=skia.BlendMode.kScreen,shader=sh))
        elif k<.8:
            for _ in range(int(r.integers(5,60))): z=float(np.exp(r.uniform(math.log(3),math.log(60)))); c.drawCircle(float(r.uniform(0,W)),float(r.uniform(0,H)),z,s.P(col,r.uniform(.2,.9),blur=z*r.uniform(0,.6)))
        else: c.drawPaint(s.P(hsv(r.random(),.5,.5),r.uniform(.1,.35),mode=skia.BlendMode.kMultiply))
if __name__=='__main__':
    import sys,time,cv2
    for k in map(int,sys.argv[1:]):
        t=time.time(); z=Scene(k); a=z.draw(True); u=time.time()-t; cv2.imwrite(f'/tmp/w/a/s{k}.png',(a[...,::-1]*255+.5).astype(np.uint8)); print(k,z.retro,round(z.lw,1),f'{u:.1f}s')
