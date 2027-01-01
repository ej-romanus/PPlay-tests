import sys
from data import *; import net2; import jax,jax.numpy as jnp,optax,time,pickle
T=syns(lambda k:k>=100); A,W=others(); print(len(T),len(A),len(W),flush=True); ks=list(T); R=np.random.default_rng(1); tr=A[::2]; import os
p=net2.init(jax.random.PRNGKey(0)); steps=int(sys.argv[1]); opt=optax.adam(optax.cosine_decay_schedule(4e-3,steps)); st=opt.init(p); WN=180*25; B=12
def batch():
    X=np.zeros((B,WN,4),np.float32);H=np.zeros((B,WN),np.float32);G=np.zeros((B,WN+2*S,3),np.float32);Y=np.zeros((B,2*S+2),np.float32)
    for i in range(B):
        x,true,_=T[ks[R.integers(len(ks))]]; L=int(np.exp(R.uniform(np.log(15),np.log(180)))*25); t=R.integers(0,len(x)-L); X[i,:L]=x[t:t+L]; X[i,:L,3]+=R.normal(0,.25); H[i,:L]=1
        if R.random()<.3:
            if R.random()<.5: l=tr[R.integers(len(tr))]; o=-R.uniform(0,max(1,l[-1][0]-60))
            else: l=style(T[ks[R.integers(len(ks))]][1],R); o=-R.uniform(0,900)
            G[i]=net.lines_f(l,WN+2*S,o); Y[i,-1]=1
        else:
            d=R.uniform(-85,85); G[i]=net.lines_f(style(true,R),WN+2*S,S/25-t/25-d)   # shown at place s in the file, spoken at s+d... c[k]=sum f[t] g[t+k]
            k=S-d*25; q=np.arange(2*S+1); y=np.exp(-.5*((q-k)/2.5)**2); Y[i,:-1]=y/y.sum()
    return X,H,G,Y
def loss(p,X,H,G,Y): return -(Y*jax.nn.log_softmax(net2.logits(p,X,H,G))).sum(1).mean()
@jax.jit
def step(p,st,*b):
    l,g=jax.value_and_grad(loss)(p,*b); u,st=opt.update(g,st); return optax.apply_updates(p,u),st,l
t=time.time(); a=[]
for i in range(steps):
    p,st,l=step(p,st,*batch()); a.append(float(l))
    if i%100==99: print(i+1,round(np.mean(a[-100:]),3),round(time.time()-t),flush=True); pickle.dump(jax.tree.map(np.array,p),open('/tmp/speech-lab/net2.pkl','wb'))
