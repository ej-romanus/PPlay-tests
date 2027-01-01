# made-up films: people talking in 6 languages over real film music and noises, with lines as translators time them
import sys,glob,os,wave,subprocess
from lab import *
import csv
k=int(sys.argv[1]); R=np.random.default_rng(k); SR=16000
lang=['ja_jp','en_us','ko_kr','fr_fr','es_419','de_de'][k%6]
fs=sorted(glob.glob(f'/tmp/speech-lab/fleurs/{lang}/audio/dev/*.wav'))+sorted(glob.glob(f'/tmp/speech-lab/fleurs/{lang}/audio/test/*.wav'))
R.shuffle(fs)
def phrases(x):
    p=sil.run(x)[0]>.5; o=[];on=None;off=0
    for i,q in enumerate(np.append(p,[False]*12)):
        if q:
            if on is None: on=i
            off=i
        elif on is not None and i-off>=9:
            if (off-on+1)*.032>.3: o.append((max(0,on*512-800),min(len(x),(off+1)*512+800)))
            on=None
    return o
N=18*60*SR; voice=np.zeros(N,np.float32); lines=[]; true=[]; t=R.uniform(5,60)
for f in fs:
    if t>17.7*60: break
    r=subprocess.run(['ffmpeg','-v','error','-i',f,'-ac','1','-ar','16000','-f','s16le','-'],capture_output=True).stdout; x=np.frombuffer(r,np.int16).astype(np.float32)/32768
    x=x/(np.sqrt((x**2).mean())+1e-6)*.05*10**(R.normal(0,4)/20)
    for a,b in phrases(x):
        y=x[a:b]; p=int(t*SR)
        if p+len(y)>=N: break
        voice[p:p+len(y)]+=y; s,e=t+.05,t+len(y)/SR-.05; true.append((s,e)); t+=len(y)/SR+R.choice([R.uniform(.1,.7),R.uniform(.7,3.)],p=[.65,.35])
        u=R.random()
        if u<.06: continue                    # nobody wrote it
        s2=s+R.normal(-.03,.13); e2=max(s2+.9,e+R.uniform(0,.7))
        # long talk is split
        if e2-s2>6: m=(s2+e2)/2+R.normal(0,.4); lines+=[(s2,m-.08,''),(m,e2,'')]
        elif lines and u<.14 and s2-lines[-1][1]<.6 and e2-lines[-1][0]<6: lines[-1]=(lines[-1][0],e2,'')
        else: lines.append((s2,e2,''))
    if R.random()<.18: t+=R.exponential(25)+4
lines.sort(); lines=[(a,min(b,lines[i+1][0]-.04) if i+1<len(lines) else b,'') for i,(a,b,_) in enumerate(lines)]; lines=[l for l in lines if l[1]>l[0]+.2]
# what is under it: film music (parts of Sintel and Tears of Steel without a line near), then noises
bed=np.zeros(N,np.float32); E,_=films(); pool=[]
for n in ('sintel','tos'):
    x=sil.wav(F+n+'.st.wav').mean(1); p=np.load(f'/tmp/speech-lab/feat/{n}.st.sil.npy'); m=mask(E[n],len(x)*25//SR)
    i=0
    while i<len(m)-25*8:
        j=i
        while j<len(m) and not m[max(0,j-12):j+12].any(): j+=1
        if j-i>25*8 and (p[int(i/25/.032):int(j/25/.032)]).mean()<.05: pool.append(x[i*640:j*640])
        i=j+1
i=0
while i<N:
    q=pool[R.integers(len(pool))]; L=min(len(q),N-i,int(R.uniform(8,60)*SR)); s=q[:L].copy(); g=R.choice([0,1],p=[.35,.65])*.05*10**(-R.uniform(-3,20)/20)
    f=min(L//2,SR); s[:f]*=np.linspace(0,1,f); s[-f:]*=np.linspace(1,0,f); bed[i:i+L]+=s/(np.sqrt((s**2).mean())+1e-6)*g; i+=L
ef=sorted(glob.glob('/tmp/esc/audio/*.wav')); skip={'20','22','23','24','26','28'}  # crying baby, clapping, breathing, coughing, laughing, snoring are kept apart
i=0
while i<N:
    i+=int(R.exponential(9)*SR); f=ef[R.integers(len(ef))]
    w=wave.open(f); r=np.frombuffer(w.readframes(w.getnframes()),np.int16).astype(np.float32)/32768
    s=np.interp(np.arange(0,len(r),44100/SR),np.arange(len(r)),r).astype(np.float32); L=min(len(s),N-i)
    if L>0: s=s[:L]; bed[i:i+L]+=s/(np.sqrt((s**2).mean())+1e-3)*.05*10**(-R.uniform(-4,25)/20)
x=voice+bed+R.normal(0,.0007,N).astype(np.float32); x/=max(1,np.abs(x).max()/.95)
np.savez(f'/tmp/speech-lab/syn/{k}.npz',lines=np.array([l[:2] for l in lines]),true=np.array(true),sil=sil.run(x)[0],lev=levels(x).astype(np.float32))
w=wave.open(f'/tmp/speech-lab/syn/{k}.wav','wb'); w.setparams((1,2,SR,0,'NONE','')); w.writeframes((x*32767).astype(np.int16).tobytes()); 
v=at25(sil.run(x)[0]); m=mask(lines,len(v)); r=rhythm(levels(x)); print(k,lang,len(lines),'share',round(m.mean(),2),'auc sil',round(auc(v,m),3),'rhy',round(auc(r[:len(m)],m[:len(r)]),3),flush=True)
