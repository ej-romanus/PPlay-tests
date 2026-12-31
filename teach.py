# teach.py FOLDER LIGHT COLOUR [b] : what the large networks n/LIGHT.pt and n/COLOUR.pt make of every piece, for kl= and kt= in film.py
import sys,os,time,numpy as np,torch
from film import H_,DEV,HALF,SHAPE,t2
D,l,c=sys.argv[1:4]; b=int(sys.argv[4]) if len(sys.argv)>4 else 32; N=[]
for p in (l,c): d=torch.load(f'{H_}/n/{p}.pt',map_location='cpu'); m=t2.make(d['o']); m.load_state_dict(d['w']); N.append(m.to(DEV).to(memory_format=torch.channels_last))
A=f'{H_}/{D}.all'; n=len(np.load(A+'/f.npy')); y,k=[np.memmap(f'{A}/{t2.kept(q)}',np.int16,'r',shape=(n,*SHAPE[q])) for q in 'yc']; W=[open(f'{A}/{t2.kept(q)}.new','wb') for q in 'UT']; t0=time.time()
for a in range(0,n,b):
    Y=(torch.from_numpy(y[a:a+b].astype(np.float32)).to(DEV)[:,None]-64)/876; C=(torch.from_numpy(k[a:a+b].astype(np.float32)).to(DEV)-512)/896
    with torch.no_grad(),torch.autocast(DEV,HALF,enabled=DEV!='mps'): P=N[0](Y,C)[0]; Q=N[1](Y,C)[1]
    W[0].write(((P.float()[:,0]*876+64)*16).clamp(0,32767).round().short().cpu().numpy().tobytes()); W[1].write(((Q.float()*896+512)*16).clamp(0,32767).round().short().cpu().numpy().tobytes())
    if a//b%200==0: print(a,'of',n,f'{time.time()-t0:.0f}s',flush=True)
for q,w in zip('UT',W): w.close(); os.replace(f'{A}/{t2.kept(q)}.new',f'{A}/{t2.kept(q)}')
print('ready')
