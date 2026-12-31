import jax, jax.numpy as jnp, numpy as np
from net import feats
S=90*25; H=16
def init(key):
    k=jax.random.split(key,6); g=lambda k,*s:jax.random.normal(k,s)
    return dict(a=g(k[0],13,4,H)*.07,ab=jnp.zeros(H),b=g(k[1],9,H,H)*.07,bb=jnp.zeros(H),c=g(k[2],25,H,3)*.02,cb=jnp.zeros(3),n=jnp.array([6.,0.]))
def conv(x,w): return jax.lax.conv_general_dilated(x,w,(1,),'SAME',dimension_numbers=('NWC','WIO','NWC'))
def value(p,x): # what it is worth to show a line, to begin one and to end one at each moment
    y=jnp.tanh(conv(x,p['a'])+p['ab']); y=jnp.tanh(conv(y,p['b'])+p['bb']); return conv(y,p['c'])+p['cb']
def logits(p,x,h,g):
    f=value(p,x)*h[...,None]; N=16384; n=h.sum(1)/25
    s=jnp.fft.irfft((jnp.fft.rfft(g,N,1)*jnp.conj(jnp.fft.rfft(f,N,1))).sum(-1),N,1)[:,:2*S+1]
    return jnp.concatenate([s,(p['n'][0]+p['n'][1]*jnp.sqrt(n))[:,None]],1)
