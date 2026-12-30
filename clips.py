# clips.py: 48 pictures at 24 a second of a 1920 x 1080 piece of open 4K films. m/<name>_s.npy: ordinary, 10 bits, 4:2:0 (y,u,v files); m/<name>_h.npy: real HDR master, RGB in PQ, BT.2020, 16 bits
import sys,os,subprocess,numpy as np,concurrent.futures as c
sys.path.insert(0,'/mnt/project-files/hdr/match'); from rz import z
# name: scene, first picture (share of the scene), step at which pictures are taken, piece x,y
C={'lev1':('sol_levante/3282-3874',.35,1,960,540),'lev2':('sol_levante/4123-4545',.5,1,960,540),'lev3':('sol_levante/289-453',.4,1,900,500),
'cos1':('cosmos/8686-8826',.3,1,1100,500),'cos2':('cosmos/12149-12330',.4,1,1000,540),
'spa1':('sparks/2024-2455',.3,2.5,1100,500),'spa2':('sparks/8396-8941',.4,2.5,1100,540),'spa3':('sparks/6026-6502',.5,2.5,1000,540),
'mer1':('meridian/11872-12263',.4,2.5,960,540),'mer2':('meridian/22412-22738',.3,2.5,960,540),'mer3':('meridian/1782-2163',.4,2.5,960,600),
'noc1':('nocturne/9010-9349',.4,2.5,960,540),'noc2':('nocturne/17140-17709',.5,2.5,960,540),'noc3':('nocturne/23820-24322',.4,2.5,960,540)}
N=48; W,H=1920,1080
def pq(l): l=np.maximum(l,0)/1e4; p=l**.1593017578125; return ((.8359375+18.8515625*p)/(1+18.6875*p))**78.84375
def unpq(v): p=np.maximum(v,0)**(1/78.84375); return (np.maximum(p-.8359375,0)/(18.8515625-18.6875*p))**(1/.1593017578125)*1e4
P3=np.array([[.753833,.198597,.047570],[.045744,.941777,.012479],[-.001210,.017602,.983609]],np.float32)
def go(a):
    n,r=a; k,at,st,x,y=C[n]; o=f'm/{n}_{r[0].lower()}'
    if os.path.exists(o+'.npy'): return n,r,'there'
    q=z(f'aom_test_materials/{r}/{k}.zip'); fr=sorted(f.filename for f in q.infolist() if f.filename.endswith('.j2k')); b=min(int(at*len(fr)),len(fr)-int(N*st)-1); b=max(b,0)
    A=np.zeros((N,H*3//2,W) if r=='SDR' else (N,H,W,3),np.uint16)
    for i in range(N):
        f=f'/tmp/{n}{r}.j2k'; open(f,'wb').write(q.read(fr[min(b+int(round(i*st)),len(fr)-1)]))
        if r=='SDR':
            d=subprocess.run(['ffmpeg','-v','error','-threads','1','-i',f,'-vf',f'crop={W}:{H}:{x//2*2}:{y//2*2}','-pix_fmt','yuv420p10le','-f','rawvideo','-'],capture_output=True).stdout; A[i]=np.frombuffer(d,np.uint16).reshape(H*3//2,W)
        else:
            d=subprocess.run(['ffmpeg','-v','error','-threads','1','-i',f,'-vf',f'crop={W}:{H}:{x//2*2}:{y//2*2}','-pix_fmt','rgb48le','-f','rawvideo','-'],capture_output=True).stdout; v=np.frombuffer(d,np.uint16).reshape(H,W,3)
            l=unpq(v.astype(np.float32)/65535)@P3.T; A[i]=np.round(pq(l)*65535).clip(0,65535).astype(np.uint16)
        os.remove(f)
    np.save(o+'.npy',A); return n,r,len(fr),b,int(A.min()),int(A.max())
if __name__=='__main__':
    J=[(n,r) for n in C for r in ('SDR','HDR')]
    if len(sys.argv)>1: J=[j for j in J if j[0] in sys.argv[1].split(',')]
    with c.ProcessPoolExecutor(5) as p:
        for r in p.map(go,J): print(*r,flush=True)
