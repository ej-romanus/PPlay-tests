# prep.py kind hold out: half of the pieces get other colours before they are stored. pieces of every open scene that isn't from the film held back, as a disc would hold them and as streams of many sizes give them back
import sys,os,subprocess,numpy as np,concurrent.futures as cf
from rz import z
from clips import unpq as nunpq,pq as npq,P3
S={'cosmos':(1,'11589-11752 12025-12075 12149-12330 12916-13078 13446-13649 1573-1749 8686-8826 9561-9789'),'meridian':(2.5,'11872-12263 12264-12745 15932-16309 1782-2163 20988-21412 22412-22738 24058-24550'),
'nocturne':(2.5,'17140-17709 18013-18315 2370-2539 23820-24322 27740-28109 32660-32799 8540-9009 9010-9349'),'sol_levante':(1,'2268-2412 289-453 3282-3874 4123-4545 519-649'),'sparks':(2.5,'11198-11570 2024-2455 30-511 5363-5763 5764-6024 6026-6502 8396-8941 9774-10071')}
W,H,F=1536,1024,13; KEEP=(1,4,7,11); SPOTS=2
def yc_h(v):   # RGB PQ 0..1 [F H W 3] -> planar numbers of ten bits
    kr,kb=.2627,.0593; y=kr*v[...,0]+(1-kr-kb)*v[...,1]+kb*v[...,2]; g=np.array([-1,0,9,16,9,0,-1],np.float32)/32; o=[]
    for c in ((v[...,2]-y)/(2*(1-kb)),(v[...,0]-y)/(2*(1-kr))):
        p=np.pad(c,((0,0),(0,0),(3,3)),mode='edge'); c=sum(g[i]*p[:,:,i:i+W] for i in range(7))[:,:,::2]; p=np.pad(c,((0,0),(3,3),(0,0)),mode='edge'); o.append(sum(g[i]*p[:,i:i+H] for i in range(7))[:,::2])
    return np.concatenate([np.round(y*876+64).reshape(F,-1),*[np.round(c*896+512).reshape(F,-1) for c in o]],1).clip(0,1023).astype('<u2')
M709=np.array([[1.6605,-.5876,-.0728],[-.1246,1.1329,-.0083],[-.0182,-.1006,1.1187]],np.float32)
def sdr(v,fi):   # an ordinary film out of the HDR master, with all its colour (as mk444.py)
    l=nunpq(v)@M709.T; med=float(np.median(l[::4,::8,::8].max(-1))); l=np.maximum(l*((.18 if fi=='sol_levante' else .09)/max(med,1.)),0); m=l.max(-1,keepdims=True); l=l*(np.where(m>.5,.5+.5*(1-np.exp(-(m-.5)/.5)),m)/np.maximum(m,1e-6)); return np.clip(l,0,1).astype(np.float32)**.5
def yc_s(v):   # colour to the left, as ordinary films have it
    kr,kb=.2126,.0722; y=kr*v[...,0]+(1-kr-kb)*v[...,1]+kb*v[...,2]; g=np.array([-1,0,9,16,9,0,-1],np.float32)/32; o=[]
    for c in ((v[...,2]-y)/(2*(1-kb)),(v[...,0]-y)/(2*(1-kr))): p=np.pad(c,((0,0),(0,0),(3,3)),mode='edge'); c=sum(g[i]*p[:,:,i:i+W] for i in range(7))[:,:,::2]; o.append((c[:,::2]+c[:,1::2])/2)
    return np.concatenate([np.round(y*876+64).reshape(F,-1),*[np.round(c*896+512).reshape(F,-1) for c in o]],1).clip(4,1019).astype('<u2')
def one(a):
    k,fi,s,spot,seed=a; rng=np.random.default_rng(seed); st=S[fi][0]; q=z(f'aom_test_materials/{"SDR" if k=="s" else "HDR"}/{fi}/{s}.zip'); fr=sorted(f.filename for f in q.infolist() if f.filename.endswith('.j2k'))
    b=int((.15+.7*(spot+rng.random()*.8)/SPOTS)*max(1,len(fr)-F*st)); x,y=int(rng.integers(0,(3840-W)//2+1))*2,int(rng.integers(0,(2160-H)//2+1))*2; t=f'/tmp/{fi}{s}{spot}{k}'; A=[]
    for i in range(F):
        open(t+'.j2k','wb').write(q.read(fr[min(b+int(round(i*st)),len(fr)-1)])); d=subprocess.run(['ffmpeg','-v','error','-threads','1','-i',t+'.j2k','-vf',f'crop={W}:{H}:{x}:{y}','-pix_fmt','yuv420p10le' if k=='s' else 'rgb48le','-f','rawvideo','-'],capture_output=True).stdout
        if k=='s': A.append(np.frombuffer(d,'<u2'))
        else: v=np.frombuffer(d,'<u2').reshape(H,W,3).astype(np.float32)/65535; A.append(npq(nunpq(v)@P3.T).astype(np.float32))
    os.remove(t+'.j2k'); T=None
    if k=='s':
        m=np.stack(A).astype('<u2')
        if rng.random()<.5:   # other colours: blue and red change places, or turn around
            u,v=m[:,W*H:W*H*5//4].copy(),m[:,W*H*5//4:].copy(); q_=rng.integers(3); u,v=(v,u) if q_<2 else (u,v); u,v=(1024-u if q_!=1 else u),(1024-v if q_!=0 else v); m=np.concatenate([m[:,:W*H],u.clip(4,1019).astype('<u2'),v.clip(4,1019).astype('<u2')],1)
    else:
        v=np.stack(A)
        if k=='x': v=sdr(v,fi)
        if rng.random()<.6: v=v[...,rng.permutation(3)]
        if k=='h' and rng.random()<.4: v=npq(np.minimum(nunpq(v)*2**rng.uniform(-1.2,1),4000)).astype(np.float32)
        m=yc_h(v) if k=='h' else yc_s(v); T=np.round(v[list(KEEP)]*65535).clip(0,65535).astype(np.uint16)
    m.tofile(t+'.yuv'); out=[m[list(KEEP)]]; info=[]
    for i,lo in enumerate((12,16,20,24)):
        c=int(rng.integers(lo,lo+4)); r=rng.random(); hd='' if k!='h' else ':hdr10=1:hdr10-opt=1:colorprim=bt2020:transfer=smpte2084:colormatrix=bt2020nc:chromaloc=2'; pre=str(rng.choice(['medium','medium','slow','fast'])); ex=str(rng.choice(['','',':no-sao=1',':aq-mode=1',':aq-mode=3',':psy-rd=1:psy-rdoq=0',':no-sao=1:deblock=-1,-1']))
        if k=='h' and rng.random()<.3: hd=hd.replace(':hdr10-opt=1','')
        if r<(.12 if k=='h' else .15): E=['-c:v','libsvtav1','-crf',str(int(c*1.35+4)),'-preset','6','-g','48','-svtav1-params','lp=1','-pix_fmt','yuv420p10le']; nm='av1'
        elif k!='h' and r<.45: E=['-c:v','libx264','-crf',str(c),'-preset',pre,'-threads','1','-g','24','-pix_fmt','yuv420p']; nm='x264'
        else: E=['-c:v','libx265','-crf',str(c),'-preset',pre,'-x265-params',f'log-level=none:pools=1:frame-threads=1:keyint=48:min-keyint=1{hd}{ex}','-pix_fmt','yuv420p10le']; nm='x265'
        subprocess.run(['ffmpeg','-v','error','-y','-f','rawvideo','-pix_fmt','yuv420p10le','-s',f'{W}x{H}','-r','24','-i',t+'.yuv',*E,t+'.mkv'],check=True); sz=os.path.getsize(t+'.mkv')*8*24/F/1e6*3840*2160/W/H
        d=subprocess.run(['ffmpeg','-v','error','-threads','1','-i',t+'.mkv','-pix_fmt','yuv420p10le','-f','rawvideo','-'],capture_output=True).stdout; d=np.frombuffer(d,'<u2').reshape(F,-1); out.append(d[list(KEEP)]); info.append((nm,c,round(sz,1),round(float(np.abs(d[:,:W*H].astype(int)-m[:,:W*H]).mean()),2)))
    os.remove(t+'.yuv'); os.remove(t+'.mkv'); return fi,s,spot,np.stack(out),info,T
def main(k,hold,out,n=4,only=0):
    J=[(k,fi,s,p,hash((fi,s,p,k))%2**31 if 0 else int.from_bytes(f'{fi}{s}{p}{k}'.encode()[-7:],'little')%2**31) for fi in S if fi!=hold for s in S[fi][1].split() for p in range(SPOTS)]
    if only: J=J[::max(1,len(J)//only)][:only]
    A=np.lib.format.open_memmap(out,'w+',np.uint16,(len(J),5,len(KEEP),W*H*3//2)); fl=[]; rates=[]; TT=np.lib.format.open_memmap(out[:-4]+'_t.npy','w+',np.uint16,(len(J),len(KEEP),H,W,3)) if k!='s' else None
    with cf.ProcessPoolExecutor(n) as p:
        for i,(fi,s,spot,a,info,t) in enumerate(p.map(one,J)):
            A[i]=a
            if k!='s': TT[i]=t
            fl.append(list(S).index(fi)); rates.append([2000.]+[x[2] for x in info]); print(i,fi,s,spot,info,flush=True)
    A.flush(); np.save(out[:-4]+'_f.npy',np.array(fl)); np.save(out[:-4]+'_r.npy',np.array(rates))
if __name__=='__main__': main(*sys.argv[1:4],n=int(os.environ.get('P','4')),only=int(os.environ.get('ONLY','0')))
