# redo.py clip,clip q,q [test]: what storing a 1080p film again for Apple's player costs, and with which wishes the video chip loses least. Kind s, 960 x 540 of a 1080p film, so the rates are a quarter.
import sys,time; from base import *
FF=os.environ.get('FF','ffmpeg'); TEST=len(sys.argv)>3; nn=net(); AA=[np.arange(0,12),np.arange(24,36)]; B=[1,6,10]
def redo(src,args,tag):
    o=src[:-4]+f'_{tag}.mkv'; t=time.time()
    r=subprocess.run([FF,'-v','error','-y','-i',src,'-pix_fmt','yuv420p10le' if TEST else 'p010le',*args,'-g','48',o],capture_output=True,text=True)
    if r.returncode or not os.path.exists(o): return None,r.stderr.strip()[-160:]
    s=sum(int(l) for l in subprocess.run(['ffprobe','-v','error','-select_streams','v','-show_entries','packet=size','-of','csv=p=0',o],capture_output=True,text=True).stdout.replace(',','').split()); return o,s*8*24/N/1e6*4
VT=lambda rate,*x:['-c:v','hevc_videotoolbox','-profile:v','main10','-b:v',str(int(rate*1e6/4)),'-allow_sw','1',*x]
WAYS={'today':VT(24.9,'-prio_speed','1','-bf','0'),'slower':VT(24.9,'-prio_speed','0','-bf','0'),'b2':VT(24.9,'-prio_speed','0','-bf','2'),'b2fast':VT(24.9,'-prio_speed','1','-bf','2'),
'r38':VT(38,'-prio_speed','1','-bf','0'),'r38slower':VT(38,'-prio_speed','0','-bf','0'),'r38b2':VT(38,'-prio_speed','0','-bf','2'),'aq':VT(38,'-prio_speed','0','-bf','0','-spatial_aq','1'),
'refs':VT(38,'-prio_speed','0','-bf','0','-max_ref_frames','4'),'r60':VT(60,'-prio_speed','0','-bf','0'),'r100':VT(100,'-prio_speed','0','-bf','0'),
'q65':['-c:v','hevc_videotoolbox','-profile:v','main10','-q:v','65','-allow_sw','1','-prio_speed','0','-bf','0'],'q75':['-c:v','hevc_videotoolbox','-profile:v','main10','-q:v','75','-allow_sw','1','-prio_speed','0','-bf','0']}
if TEST: WAYS={'today':['-c:v','libx265','-preset','ultrafast','-b:v','6200k','-x265-params','log-level=none'],'r38':['-c:v','libx265','-preset','ultrafast','-b:v','9500k','-x265-params','log-level=none']}
for n in sys.argv[1].split(','):
    M=[masters(n,'s',A) for A in AA]; R_=[show4(*m,'s',ten=False) for m in M]
    def score(o): r=[(lambda p:(film(p,x,'s'),still(p[B],x[B],'s')))(show2(nn,*dec(o,1080,A),'s')) for A,x in zip(AA,R_)]; return '\t'.join(f'{a:.3f} {b:.3f}' for a,b in r)
    for q in [int(v) for v in sys.argv[2].split(',')]:
        o=R+f'enc/{n}_hi10_{q}.mkv'
        if not os.path.exists(o): subprocess.run(['ffmpeg','-v','error','-y','-f','rawvideo','-pix_fmt','yuv420p10le','-s','960x540','-r','24','-i',raw(n,'s',1080),'-c:v','libx264','-crf',str(q),'-preset','slow','-threads','4','-g','240','-pix_fmt','yuv420p10le',o],check=True)
        s=os.path.getsize(o)*8*24/N/1e6*4; print(n,q,'the file',f'{s:.1f}',score(o),sep='\t',flush=True)
        for t,w in WAYS.items():
            p,m=redo(o,w,t); print(n,q,t,*((f'{m:.1f}',score(p)) if p else ('-',m)),sep='\t',flush=True)
