# fit.py FOLDER... : do pieces and answers belong together, on the disk and on the way to the card? Run it once before any training.
# Good: "light off by" about 0.2 to 6 and "colour off by" about 0.2 to 3 (of 255), nothing broken, and the card gets what lies on the disk.
import sys,os,time,threading,queue,numpy as np,torch
from concurrent.futures import ThreadPoolExecutor
def stem(k): return k if k.islower() or sys.platform not in ('win32','darwin') else k+'_'        # Windows and the Mac take y.bin and Y.bin for one and the same file
S={'y':(96,96),'c':(2,48,48),'Y':(192,192),'C':(2,96,96)}
for n in sys.argv[1:]:
    g=n if n.endswith('.all') else n+'.all'; A={k:np.memmap(f'{g}/{stem(k)}.bin',np.int16,'r') for k in S}
    print(n,'marks',[f for f in os.listdir(g) if f.isdigit()],{f:open(f'{g}/{f}').read() for f in os.listdir(g) if f.isdigit()},'pieces in each file',{k:round(float(len(a)/np.prod(S[k])),3) for k,a in A.items()},{f:os.path.getsize(f'{g}/{f}') for f in os.listdir(g) if f.endswith('.bin')})
    c=min(len(a)//int(np.prod(S[k])) for k,a in A.items()); A={k:a[:c*int(np.prod(S[k]))].reshape(c,*S[k]) for k,a in A.items()}
    i=np.unique(np.linspace(0,c-1,min(c,2000)).astype(int)); m=[]
    for a in np.array_split(i,20):
        y,Y,q,C=(np.asarray(A[k][a],np.float32) for k in 'yYcC')
        d=(Y.reshape(len(a),96,2,96,2).mean((2,4))/8-y)/876*255; e=(C.reshape(len(a),2,48,2,48,2).mean((3,5))/8-q)/896*255
        m+=[np.stack([np.abs(d).mean((1,2)),np.abs(e).mean((1,2,3)),*[(v.reshape(len(a),-1)==0).mean(1) for v in (y,q,Y,C)]],1)]
    m=np.concatenate(m); f=lambda v:' '.join(f'{x:.2f}' for x in np.percentile(v,[5,50,75,95,99])); bad=(m[:,0]>25)|(m[:,1]>15)
    print('  light off by',f(m[:,0]),'\n  colour off by',f(m[:,1])); print('  broken pieces',int(bad.sum()),'of',len(i),'first at',i[bad][:12],'\n  part of zeros in y c Y C',m[:,2:].mean(0).round(4))
    if torch.cuda.is_available():        # the same way as tr13 to tr15: read by many threads, pinned, handed over without waiting, while the card works
        Q=queue.Queue(24); r=np.random.default_rng(5); end=[False]
        def get(i): return i,{k:torch.from_numpy(np.stack([np.array(A[k][x]) for x in i])).pin_memory() for k in S}
        def ahead():
            with ThreadPoolExecutor(6) as p:
                jobs=[]
                while not end[0]:
                    while len(jobs)<6: jobs.append(p.submit(get,r.integers(0,c,64)))
                    Q.put(jobs.pop(0).result())
        threading.Thread(target=ahead,daemon=True).start(); W=torch.randn(3000,3000,device='cuda'); wrong={k:0 for k in S}
        for _ in range(60):
            i,D=Q.get(); D={k:v.to('cuda',non_blocking=True) for k,v in D.items()}
            for _ in range(6): W=(W@W); W=W/W.norm()
            for k in S: wrong[k]+=int((D[k].cpu().numpy()!=np.asarray(A[k][i])).any(axis=tuple(range(1,len(S[k])+1))).sum())
        end[0]=True; print('  wrong pieces on the card, of',60*64,wrong)
