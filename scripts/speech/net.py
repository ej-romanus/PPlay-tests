import jax, jax.numpy as jnp, numpy as np
K=6; S=90*25
def feats(sil,lev,rhy):
    # at 25 a second: how sure the network is of speech, twice, the pace of syllables, how loud
    lg=np.log(np.clip(sil,.003,.997)/(1-np.clip(sil,.003,.997))); l=(lev-np.median(lev))/15
    return np.stack([sil,lg/4,rhy/3,np.clip(l,-3,3)],1).astype(np.float32)
def lines_f(lines,n,off=0.):
    # what the file says of each moment: shown, begins, ends
    m=np.zeros((n,3),np.float32); t=np.arange(-6,7)
    for a,b in lines:
        a=(a+off)*25; b=(b+off)*25
        i,j=int(round(a)),int(round(b))
        if j<=0 or i>=n: continue
        m[max(0,i):max(0,j),0]=1
        for c,k in((a,1),(b,2)):
            q=int(round(c))+t; g=np.exp(-.5*((q-c)/2.)**2); o=(q>=0)&(q<n); m[q[o],k]=np.maximum(m[q[o],k],g[o])
    return m
def init(key):
    k=jax.random.split(key,6); g=lambda k,*s:jax.random.normal(k,s)
    return dict(a=g(k[0],13,4,12)*.08,ab=jnp.zeros(12),b=g(k[1],9,12,K)*.05,bb=jnp.zeros(K),s=g(k[2],25,3,K)*.03,sb=jnp.zeros(K),n=jnp.array([6.,0.]),t=jnp.array(0.))
def conv(x,w): return jax.lax.conv_general_dilated(x,w,(1,),'SAME',dimension_numbers=('NWC','WIO','NWC'))
def fa(p,x): return conv(jnp.tanh(conv(x,p['a'])+p['ab']),p['b'])+p['bb']
def fs(p,m): return conv(m,p['s'])+p['sb']
def corr(f,g):
    # f: B,n,K heard; g: B,n+2S,K with the file from S before; -> B,2S+1 for delays S..-S
    N=16384 if f.shape[1]+g.shape[1]<=16384 else 32768
    c=jnp.fft.irfft((jnp.fft.rfft(g,N,1)*jnp.conj(jnp.fft.rfft(f,N,1))).sum(-1),N,1); return c[:,:2*S+1]
def logits(p,x,h,g):
    # h: which moments were heard
    f=fa(p,x)*h[...,None]; s=corr(f,fs(p,g))*jnp.exp(p['t']); n=h.sum(1)/25
    return jnp.concatenate([s,(p['n'][0]+p['n'][1]*jnp.sqrt(n))[:,None]],1)
