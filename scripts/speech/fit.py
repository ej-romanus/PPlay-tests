from lab import *
import glob
from numpy.fft import rfft,irfft
RATES=[1,25/23.976,23.976/25,25/24,24/25]; S=90*PACE
def merged(lines,rate):
    n=int(max(b for _,b in lines)*rate*PACE)+2; m=np.zeros(n); 
    for a,b in lines: m[int(round(a*rate*PACE)):int(round(b*rate*PACE))]=1
    return m
def scan(v,lo,hi,m,S=S):
    # correlation of v[lo:hi] with the lines moved by d, for each d in -S..S
    w=v[lo:hi]; n=hi-lo; w0=w-w.mean(); a=lo-S; L=n+2*S
    seg=np.zeros(L); s,e=max(0,a),min(len(m),a+L)
    if e>s: seg[s-a:e-a]=m[s:e]
    N=1
    while N<L+n: N*=2
    c=irfft(rfft(seg,N)*np.conj(rfft(w0,N)),N)[:2*S+1]      # c[k]=sum w0[t]*seg[t+k], k=S-d
    cs=np.concatenate([[0],np.cumsum(seg)]); cov=cs[n:n+2*S+1]-cs[:2*S+1]
    den=np.sqrt(np.maximum(1e-9,(w0**2).sum()*cov*(1-cov/n))); r=np.where((cov>.05*n)&(cov<.95*n),c/den,0)
    return r[::-1]                                         # index d+S
def nlines(lines,rate,d,lo,hi): return sum(1 for a,b in lines if a*rate*PACE+d>=lo and b*rate*PACE+d<=hi)
def signals(sil_,lev):
    r=rhythm(lev); s=at25(sil_); n=min(len(r),len(s)); r,s=r[:n],s[:n]
    lg=np.log(np.clip(s,.003,.997)/(1-np.clip(s,.003,.997)))
    return {'rhythm':r,'sil':s,'logit':lg,'both':(s-s.mean())/s.std()+.5*(r-r.mean())/r.std()}
def load():
    o={}; E,_=films()
    for k,l in E.items():
        q=25/23.976 if k=='meridian' else 1
        o[k]=([(a*q,b*q) for a,b,_ in l],signals(np.load(f'feat/{k}.voice.sil.npy'),levels(sil.wav(F+k+'.voice.wav'))))
    for p in sorted(glob.glob('syn/*.npz')):
        z=np.load(p); o['s'+p[4:-4]]=([tuple(x) for x in z['lines']],signals(z['sil'],z['lev']))
    return o
