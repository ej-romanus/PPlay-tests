# get.py SET FOLDER [JOBS] : fetches single pictures of Netflix's open films, stores them small as a stream would, and keeps pieces beside the 4K they came from.
# Only the pictures needed are read from the internet, two in a row for each place. Nothing of them may be passed on: see README.
import sys,os,io,random,subprocess,threading,time,urllib.request,zipfile,numpy as np,concurrent.futures as cf
B='https://s3.amazonaws.com/download.opencontent.netflix.com/'; FILMS=['cosmos','nocturne','chimera','elfuente','sol','sparks','meridian','draw']
def ff():
    try: import imageio_ffmpeg; return imageio_ffmpeg.get_ffmpeg_exe()
    except Exception: return 'ffmpeg'
FF=ff(); QUIET=dict(creationflags=0x08000000) if os.name=='nt' else {}
def run(cmd,data=None,t=600):
    r=subprocess.run([FF,'-hide_banner','-v','error','-nostdin']+cmd if data is None else [FF,'-hide_banner','-v','error']+cmd,input=data,capture_output=True,timeout=t,**QUIET)
    if r.returncode: raise RuntimeError(r.stderr[-300:].decode('utf8','replace'))
    return r.stdout
def web(k,a=None,n=None,head=False):
    for i in range(6):
        try:
            q=urllib.request.Request(B+k,method='HEAD' if head else 'GET',headers={} if a is None else {'Range':f'bytes={a}-{a+n-1}'}); r=urllib.request.urlopen(q,timeout=120); return int(r.headers['Content-Length']) if head else r.read()
        except Exception:
            if i==5: raise
            time.sleep(2**i+random.random())
class Far(io.RawIOBase):
    def __init__(s,k): s.k,s.p,s.n=k,0,web(k,head=True)
    def seekable(s): return True
    def readable(s): return True
    def tell(s): return s.p
    def seek(s,o,w=0): s.p=o if w==0 else s.p+o if w==1 else s.n+o; return s.p
    def readinto(s,b):
        n=min(len(b),s.n-s.p)
        if n<=0: return 0
        r=web(s.k,s.p,n); s.p+=len(r); b[:len(r)]=r; return len(r)
OUT='-pix_fmt yuv420p10le -f rawvideo -'.split(); SIZE=3840*2160*3
C420='crop=3840:2160,scale=in_h_chr_pos=0:out_h_chr_pos=0:out_v_chr_pos=128:flags=lanczos+accurate_rnd+full_chroma_inp:in_color_matrix=bt709:out_color_matrix=bt709:in_range=tv:out_range=tv'
def mov(k,t): return run(['-threads','2','-ss',f'{t:.3f}','-i',B+k,'-frames:v','2','-an','-sn','-dn','-vf',C420]+OUT)
def y4m(k,part):
    size=web(k,head=True); h=web(k,0,200); head=h[:h.index(b'\n')+1]; w,t=(int(x[1:]) for x in head.decode().split()[1:3]); f422='422' in k; one=w*t*(4 if f422 else 3)+6; n=(size-len(head))//one; b=min(int(part*n),n-2)
    d=web(k,len(head)+b*one,2*one); d=d[6:one]+d[one+6:]; return run(['-f','rawvideo','-pix_fmt','yuv422p10le' if f422 else 'yuv420p10le','-s',f'{w}x{t}','-i','-','-vf',C420 if f422 else 'crop=3840:2160']+OUT,d)
Z={}; ZL=threading.Lock()
def j2k(k,part):
    with ZL:
        if k not in Z: q=zipfile.ZipFile(io.BufferedReader(Far(k),1<<22)); Z[k]=(sorted((x for x in q.infolist() if x.filename.endswith('.j2k')),key=lambda x:x.filename))
    L=Z[k]; b=min(int(part*len(L)),len(L)-2); d=b''
    for i in (b,b+1):
        x=L[i]; h=web(k,x.header_offset,30); at=x.header_offset+30+int.from_bytes(h[26:28],'little')+int.from_bytes(h[28:30],'little'); r=web(k,at,x.compress_size)
        if x.compress_type: import zlib; r=zlib.decompress(r,-15)
        d+=run(['-f','j2k_pipe','-i','-','-frames:v','1','-vf','crop=3840:2160,scale=out_h_chr_pos=0:out_v_chr_pos=128:flags=lanczos+accurate_rnd+full_chroma_inp:in_color_matrix=bt709:in_range=tv:out_color_matrix=bt709:out_range=tv']+OUT,r)
    return d
_t={}
def chim(k,n):
    # HDR (PQ, P3) made ordinary (BT.709)
    if not _t:
        v=np.arange(65536)/65535; m1,m2,c1,c2,c3=2610/16384,2523/4096*128,3424/4096,2413/4096*32,2392/4096*32; p=v**(1/m2); _t['lin']=(10000*(np.maximum(p-c1,0)/(c2-c3*p))**(1/m1)).astype(np.float32); _t['m']=np.array([[1.2249,-.2247,0],[-.0420,1.0419,0],[-.0197,-.0786,1.0979]],np.float32).T
    d=b''; w=0
    for i in range(2):
        a=_t['lin'][np.frombuffer(tif(web(f"{k}{n+i:0{5 if '2398' in k else 6}d}.tif")),np.uint16)].reshape(-1,3)@_t['m']; w=w or min(1000.,max(80.,float(np.quantile(a[::331].max(1),.97))*1.15)); a=np.maximum(a,0)/w; a=np.where(a<.7,a,.7+.3*(1-np.exp(-(np.maximum(a,.7)-.7)/.3))); d+=(a**(1/2.4)*65535).astype(np.uint16).tobytes()
    return rgb(d)
def tif(b):
    import tempfile
    with tempfile.TemporaryDirectory() as t:
        f=os.path.join(t,'a.tif'); open(f,'wb').write(b); return run(['-i',f,'-vf','crop=3840:2160','-pix_fmt','rgb48le','-f','rawvideo','-'])
def rgb(d): return run(['-f','rawvideo','-pix_fmt','rgb48le','-s','3840x2160','-i','-','-vf','scale=out_color_matrix=bt709:out_range=tv:flags=lanczos+accurate_rnd+full_chroma_inp:out_h_chr_pos=0:out_v_chr_pos=128']+OUT,d,900)
def drawn(s): import draw; return rgb(draw.picture(s))
def planes(d,w,h):
    a=np.frombuffer(d,np.uint16).reshape(-1,w*h*3//2); return a[:,:w*h].reshape(-1,h,w),a[:,w*h:].reshape(-1,2,h//2,w//2)
S=88; H=S//2; x_=np.arange(-3,5)-.25; K_=np.sinc(x_)*np.sinc(x_/4)*(np.abs(x_)<4); K_/=K_.sum()
def shift(C):        # the 4K film's colour lies a quarter of a dot to the left: put on the dots of the film's brightness
    p=np.pad(C.astype(np.float32),((0,0),(0,0),(3,4)),mode='edge'); return np.clip(np.round(sum(K_[i]*p[...,i:i+C.shape[-1]] for i in range(8))*16),0,32767).astype(np.int16)
def small(d,h,mid,r):
    crf=r.choice([16,18,20,22,24,27]) if h else r.choice([14,17,19,21,23,26]); flt=r.choice(['lanczos','lanczos','bicubic','spline','area'])
    enc=['-c:v','libx265','-crf',str(crf),'-preset','fast','-x265-params','log-level=none:pools=1','-pix_fmt','yuv420p10le'] if h else ['-c:v','libx264','-crf',str(crf),'-preset','medium','-threads','1','-pix_fmt','yuv420p']
    run(['-y','-f','rawvideo','-pix_fmt','yuv420p10le','-s','3840x2160','-r','24','-i','-','-vf',f'scale=1920:1080:flags={flt}+accurate_rnd:in_h_chr_pos=0:in_v_chr_pos=128:out_h_chr_pos=0:out_v_chr_pos=128']+enc+[mid],d); y=planes(run(['-i',mid]+OUT),1920,1080); os.remove(mid); return y
def pieces(o,film,get):
    if os.path.exists(o): return 'there'
    d=get(); assert len(d)==2*SIZE,f'{len(d)} bytes'; Y2,C2=planes(d,3840,2160)
    if Y2[1][::9,::9].std()<14: open(o+'.flat','w').close(); return 'flat'
    n=os.path.basename(o); R=np.random.default_rng(sum(map(ord,n))); out={k:[] for k in 'ycYC'}
    for h in (0,1):
        y,c=small(d,h,f'{o}.{h}.mkv',random.Random(n+str(h))); q=[]
        for _ in range(90):
            v,u=int(R.integers(0,540-H)),int(R.integers(0,960-H)); p=y[1,2*v:2*v+S,2*u:2*u+S].astype(np.float32); k=C2[1,:,2*v:2*v+S,2*u:2*u+S].astype(np.float32); q.append((np.abs(np.diff(p,axis=0)).mean()+np.abs(np.diff(p,axis=1)).mean()+np.abs(np.diff(k,axis=2)).mean(),v,u))
        q.sort(reverse=True)
        for _,v,u in q[:14]+q[16:82:13]: out['y'].append(y[1,2*v:2*v+S,2*u:2*u+S]); out['c'].append(c[1,:,v:v+H,u:u+H]); out['Y'].append(Y2[1,4*v:4*v+2*S,4*u:4*u+2*S]); out['C'].append(shift(C2[1,:,2*v:2*v+S,2*u:2*u+S]))
    np.savez(o+'.tmp.npz',f=FILMS.index(film),**{k:np.array(v,np.int16) for k,v in out.items()}); os.replace(o+'.tmp.npz',o); return 'ok'
def jobs(which):
    J=[]; add=lambda film,name,f,*a:J.append((film,f'{film}_{name}',lambda:f(*a)))
    if 'nocturne' in which: [add('nocturne',f'{t:06.1f}',mov,'Nocturne/nocturne_filmgrain/nocturne_60fps_uhd_filmgrain_sdr.mov',t) for t in np.arange(2.3,655,1.)]
    if 'sol' in which: [add('sol',f'{t:06.1f}',mov,'SolLevante/sdr/SolLevante_SDR_UHD_24fps.mov',t) for t in np.arange(2.3,250,1.5)]
    if 'sparks' in which: [add('sparks',f'{t:06.1f}',mov,'sparks/sdr/Sparks_SDR_UHD_4096x2160_5994fps.mov',t) for t in np.arange(2.3,225,1.5)]
    if 'clips' in which:
        A='aom_test_materials/'
        for e,n in (('01',4),('02',14),('08',14),('11',14),('12',12),('16',3)): [add('chimera',f'ep{e}_{i:02d}',y4m,f'{A}Chimera/Chimera-ep{e}_3840x2160_2997fps_10bit_422.y4m',(i+.5)/n) for i in range(n)]
        for e in ('BoxingPractice','FoodMarket2','Narrator','RitualDanceShot','Tango','Boat','FoodMarket'): [add('elfuente',f'{e}_{i}',y4m,f"{'ElFuente/' if e in ('Boat','FoodMarket') else A+'ElFuente/'}Netflix_{e}_4096x2160_60fps_10bit_420.y4m",(i+.5)/4) for i in range(4)]
        for film,L in (('cosmos','11589-11752 12025-12075 12149-12330 12916-13078 13446-13649 1573-1749 8686-8826 9561-9789'),('meridian','11872-12263 12264-12745 15932-16309 1782-2163 20988-21412 22412-22738 24058-24550'),('nocturne','17140-17709 18013-18315 2370-2539 23820-24322 27740-28109 32660-32799 8540-9009 9010-9349')):
            for k in L.split(): [add(film,f'{k}_{i}',j2k,f'{A}SDR/{film}/{k}.zip',(i+.5)/4) for i in range(4)]
    if 'chimera' in which:
        for d,a,b,s in (('2398',290,8900,310),('5994',700,110900,800)): [add('chimera',f'{d}_{n:06d}',chim,f'Chimera/tif_DCI4k{d}p/Chimera_DCI4k{d}p_HDR_P3PQ_',n) for n in range(a,b,s)]
    if 'draw' in which: [add('draw',f'{s:04d}',drawn,s) for s in range(200)]
    random.Random(3).shuffle(J); late=lambda j:0 if '.' not in j[1] else int(float(j[1].split('_')[1]))%2 if j[0]=='nocturne' else 2*(round(float(j[1].split('_')[1])/1.5)%5>0); J.sort(key=late); return J      # first what the first trainings learn from: of Sol Levante and Sparks, which they don't, only a fifth
if __name__=='__main__':
    which,D=sys.argv[1].split('+'),sys.argv[2]; n=int(sys.argv[3]) if len(sys.argv)>3 else 4; os.makedirs(D,exist_ok=True); import glob; had={l.strip() for f in glob.glob('*.all/names.txt') for l in open(f)}; J=[j for j in jobs(which) if j[1] not in had]; few=int(os.environ.get('FEW','0')); J=J[:few] if few else J; t0=time.time(); done=[0,0]; print(len(J),'places',flush=True)
    def go(j):
        film,name,f=j
        for i in range(3):
            try: r=pieces(f'{D}/{name}.npz',film,f); break
            except Exception as e: r=repr(e)[:200]
        done[0]+=1; done[1]+=r in('ok','there')
        if r not in ('ok','there') or done[0]%20==0: print(f'{done[0]} of {len(J)}, {done[1]} good, {time.time()-t0:.0f} s, {name} {r}',flush=True)
    with cf.ThreadPoolExecutor(n) as p: list(p.map(go,J))
    print('ready',done,f'{time.time()-t0:.0f} s')
