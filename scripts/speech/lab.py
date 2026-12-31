import numpy as np, sys

import subs, sil
from scipy.signal import lfilter
F='/tmp/speech-lab/films/'; PACE=25
def biq(kind,f,r=16000):
    w=2*np.pi*f/r; a=np.sin(w)/np.sqrt(2); c=np.cos(w)
    b=[(1-c)/2,1-c,(1-c)/2] if kind=='l' else [(1+c)/2,-(1+c),(1+c)/2]
    A=[1+a,-2*c,1-a]; return np.array(b)/A[0],np.array(A)/A[0]
def levels(x):
    y=lfilter(*biq('l',2500),lfilter(*biq('h',500),x)); n=len(y)//320
    return 10*np.log10((y[:n*320].reshape(n,320)**2).mean(1)+1e-8)
def box(x,w):
    c=np.concatenate([[0],np.cumsum(x)]); i=np.arange(len(x)); a=np.maximum(0,i-w//2); b=np.minimum(len(x),i+w//2+1); return (c[b]-c[a])/(b-a)
def rhythm(lv):
    ch=box((box(lv,3)-box(lv,25))**2,51); r=np.minimum(6,np.sqrt(np.maximum(0,ch))); n=len(r)//2; return r[:2*n].reshape(n,2).mean(1)
def at25(p,hop=.032):
    n=int(len(p)*hop*PACE); t=(np.arange(n)+.5)/PACE; return np.interp(t,(np.arange(len(p))+.5)*hop,p)
def mask(lines,n):
    m=np.zeros(n,bool)
    for a,b,*_ in lines: m[int(a*PACE):int(b*PACE)]=1
    return m
def auc(v,m):
    from scipy.stats import rankdata
    r=rankdata(v); k=m.sum(); return (r[m].sum()-k*(k+1)/2)/(k*(len(m)-k))
def films():
    s,_,_=subs.stl(F+'meridian.en_CC.stl'); d,_,_=subs.stl(F+'meridian.da_SUBS.stl')
    s=[l for l in s if not(l[2].startswith('[') and l[2].endswith(']'))]
    return {'tos':[l for l in subs.wvtt(F+'tos.t.mp4')],'sintel':subs.vtt(F+'sintel.eng.vtt'),'meridian':s},{'meridian':d}
if __name__=='__main__':
    E,_=films()
    for k,l in E.items():
        x=sil.wav(F+k+'.voice.wav'); xm=sil.wav(F+k+'.st.wav').mean(1)
        sig={'rhythm':rhythm(levels(x)),'rhythm st':rhythm(levels(xm)),'sil':at25(np.load(f'feat/{k}.voice.sil.npy')),'sil st':at25(np.load(f'feat/{k}.st.sil.npy'))}
        for n,v in sig.items():
            m=mask(l,len(v)); a=v-v.mean(); b=m-m.mean(); best=[]
            for d in range(-50,51): best.append(np.corrcoef(v[60:-60],np.roll(m,d)[60:-60])[0,1])
            print(f"{k:9}{n:10} auc {auc(v,m):.3f} corr {best[50]:.3f} peak {max(best):.3f} at {(np.argmax(best)-50)/25:+.2f}s  spoken by lines {m.mean():.2f}, p>.5 {(v>.5).mean():.2f}")
