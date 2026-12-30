from fit import *; import net
import re
def style(true,R):
    # how a file for this film could look
    sg=R.choice([.05,.1,.16,.3]); lead=R.normal(0,.1); miss=R.choice([0,.05,.12,.25]); tail=R.uniform(.1,1.2); mind=R.uniform(.5,1.3); mrg=R.choice([0,.1,.3]); stray=R.choice([0,.02,.1]); o=[]
    for a,b in true:
        if R.random()<miss: continue
        s=a+lead+R.normal(0,sg); e=max(s+mind,b+R.uniform(-.1,tail))
        if e-s>6 and R.random()<.8: m=(s+e)/2+R.normal(0,.5); o+=[(s,m),(m+.05,e)]
        elif o and R.random()<mrg and s-o[-1][1]<.7 and e-o[-1][0]<6.5: o[-1]=(o[-1][0],e)
        else: o.append((s,e))
        if R.random()<stray: u=e+R.uniform(.5,8); o.append((u,u+R.uniform(1,3.5)))   # a sign, or a sound in words
    o.sort(); return [(a,min(b,o[i+1][0]-.04) if i+1<len(o) else b) for i,(a,b) in enumerate(o) if (i+1==len(o) or o[i+1][0]-.04>a+.15)]
def syns(pred):
    o={}
    for p in sorted(glob.glob('/tmp/speech-lab/syn/*.npz')):
        k=int(p.split('/')[-1][:-4])
        if not pred(k): continue
        try: z=np.load(p); s=at25(z['sil']); r=rhythm(z['lev']); n=min(len(s),len(r)); l=z['lev'][:2*n].reshape(n,2).mean(1); o[k]=(net.feats(s[:n],l,r[:n]),z['true'],[tuple(x) for x in z['lines']])
        except Exception as e: print(p,e)
    return o
def reals():
    o={}; E,D=films()
    for k,l,n in [('tos',E['tos'],'tos'),('sintel',E['sintel'],'sintel'),('meridian',E['meridian'],'meridian'),('meridian-da',D['meridian'],'meridian')]:
        q=25/23.976 if n=='meridian' else 1; lv=levels(sil.wav('/tmp/speech-lab/films/'+n+'.voice.wav')); s=at25(np.load(f'/tmp/speech-lab/feat/{n}.voice.sil.npy')); r=rhythm(lv); m=min(len(s),len(r))
        o[k]=(net.feats(s[:m],lv[:2*m].reshape(m,2).mean(1),r[:m]),[(a*q,b*q) for a,b,_ in l])
    return o
def srt_ass(p):
    b=open(p,'rb').read(); t=b.decode('utf-16' if b[:2] in(b'\xff\xfe',b'\xfe\xff') else 'latin1'); o=[]
    c=r'(?:(\d+):)?(\d{1,2}):(\d{1,2})[.,:](\d{1,3})'; f=lambda g:int(g[0] or 0)*3600+int(g[1])*60+int(g[2])+float('0.'+g[3])
    for pat in (c+r'[ \t]*-->[ \t]*'+c,r'(?m)^Dialogue:[^,]*,[ \t]*'+c+r'[ \t]*,[ \t]*'+c):
        o=[(f(m.groups()[:4]),f(m.groups()[4:])) for m in re.finditer(pat,t)]
        if o: break
    return sorted((a,b) for a,b in o if b>a)
def others():
    import subprocess
    a=[srt_ass(p) for p in sorted(glob.glob('/tmp/r_czech-anime-subtitles/**/*.*',recursive=True)) if p[-3:].lower() in('srt','ass')]; w=[srt_ass(p) for p in sorted(glob.glob('/tmp/wwdc/**/*.srt',recursive=True))]
    return [x for x in a if len(x)>60],[x for x in w if len(x)>60]
