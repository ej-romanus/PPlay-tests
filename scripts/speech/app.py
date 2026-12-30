import sys
from data import *; import pickle
from numpy.lib.stride_tricks import sliding_window_view as sw
def loadp(p): 
    P=pickle.load(open(p,'rb')); return P
def conv(x,w):
    k=len(w); q=np.pad(x,((k//2,k//2),(0,0))); v=sw(q,k,0); return v.reshape(len(x),-1)@w.transpose(1,0,2).reshape(-1,w.shape[2])
def worth(P,x): return conv(np.tanh(conv(np.tanh(conv(x,P['a'])+P['ab']),P['b'])+P['bb']),P['c'])+P['cb']
BUMP=np.exp(-.5*(np.arange(-6,7)/2.)**2)
def tracks(P,x,PAD):
    u=worth(P,x); z=np.zeros(PAD); c=np.concatenate([z,u[:,0],z]); b=np.concatenate([z,np.convolve(u[:,1],BUMP,'same'),z]); e=np.concatenate([z,np.convolve(u[:,2],BUMP,'same'),z])
    return np.concatenate([[0],np.cumsum(c)]),b,e
def places(lines,r):
    a=np.round(np.array([l[0] for l in lines])*r*25).astype(int); b=np.round(np.array([l[1] for l in lines])*r*25).astype(int); k=b>a; a,b=a[k],b[k]
    o=[]
    for s,t in sorted(zip(a,b)):
        if o and s<=o[-1][1]: o[-1][1]=max(o[-1][1],t)
        else: o.append([s,t])
    return np.array(o),np.unique(a),np.unique(b)
PRI=np.log(np.array([.9,.03,.03,.02,.02])/(2*S+1))
def look(P,tr,n,pl,t0):
    # tr: tracks of n heard moments from film place t0, padded by PAD; answer: how likely, which rate, delay
    C,B,E=tr; PAD=(len(B)-n)//2; D=np.arange(-S,S+1); al=[]
    for (sh,be,en) in pl:
        s=np.zeros(2*S+1); f=lambda q:q[(q>-S-6+0)&(q<n+S+6)]
        m=sh-t0; m=m[(m[:,1]>-S)&(m[:,0]<n+S)]
        clip=lambda q:np.clip(q+PAD,0,len(B)); 
        for a,b in m: s+=C[clip(b+D)]-C[clip(a+D)]
        for q in f(be-t0): s+=B[np.clip(q+D+PAD,0,len(B)-1)]
        for q in f(en-t0): s+=E[np.clip(q+D+PAD,0,len(B)-1)]
        al.append(s)
    a=np.array(al)+PRI[:len(al),None]; null=P['n'][0]+P['n'][1]*np.sqrt(n/25)-np.log(2*S+1)+np.log(.3); m=max(a.max(),null); z=np.log(np.exp(a-m).sum()+np.exp(null-m))+m
    q,k=np.unravel_index(a.argmax(),a.shape); return np.exp(a[q,max(0,k-10):k+11]-z).sum(),q,(k-S)/25
