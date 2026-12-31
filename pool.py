# pool.py : the pieces the network learns from lie on the graphics card, and a few of them change after every step. So no step waits for the disk or for the way to the card.
#   p=Pool('d2+tw11:2+rx',DEV,b=64); then before each step p.tick(), and the step takes any of p.R pieces out of p.T by numbers it draws itself. Every place is equally likely.
#   Make it before a step is recorded (torch.cuda.graph), and call tick() in the stream the steps run in, never while recording. The trainer has to wait for the step before last now and then (an event is enough): a recorded step costs the processor nothing, so it would run far ahead, and the pieces could not follow.
import os,glob,time,threading,queue,numpy as np,torch
from tr15 import stem        # Windows takes y.bin and Y.bin for one file, there the second is called Y_.bin
H_=os.path.dirname(os.path.abspath(__file__))
S={'y':(96,96),'c':(2,48,48),'Y':(192,192),'C':(2,96,96),'M':(192,192),'z':(96,96),'u':(2,48,48),'s':(2,)}
KIND={k:np.uint8 if k=='M' else np.int16 for k in S}; SIZE={k:int(np.prod(v))*KIND[k]().itemsize for k,v in S.items()}; PIECE=sum(SIZE.values())
def folders(names,root=H_):
    """name:weight joined by "+", the same files as ever: all pieces of a folder in one file for each kind. Gives (where, how many, share, kinds that are there) for each folder"""
    A=[]
    for one in names.split('+'):
        n,_,w=one.partition(':'); fs=[f for f in sorted(glob.glob(f'{root}/{n}/*.npz')) if not f.endswith('.tmp.npz')]; at=f'{root}/{n}.all'; mark=f'{at}/{len(fs)}'
        if not os.path.exists(mark):
            if not fs: raise SystemExit(f'no pieces in {root}/{n} and none in {at}')
            os.makedirs(at,exist_ok=True); out={k:open(f'{at}/{stem(k)}.bin','wb') for k in 'ycYCMzus'}; c=0
            for f in fs:
                try: z=np.load(f); z={k:z[k] for k in z.files}
                except Exception: continue
                for k in z.keys()&out.keys(): out[k].write(z[k].astype(KIND[k]).tobytes())
                c+=len(z['y'])
            for q in out.values(): q.close()
            open(mark,'w').write(str(c))
        c=int(open(mark).read()); has={}
        for k in S:
            f=f'{at}/{stem(k)}.bin'; b=os.path.getsize(f) if os.path.exists(f) else 0
            if b and b!=c*SIZE[k]: raise SystemExit(f'{f} has {b} bytes, {c} pieces need {c*SIZE[k]}: some pieces of this folder have {k} and others not, or it was cut short')        # else pieces and answers would not belong together
            if b: has[k]=f
        if c and float(w or 1)>0: A.append((at,c,float(w or 1),has))
    s=sum(a[2] for a in A); return [(at,c,w/s,has) for at,c,w,has in A]
class Pool:
    def __init__(s,names,dev='cuda',b=64,room=0.,use=6.,seed=1,root=H_,readers=2,K=32,keep=0.,say=True):
        """room: GB on the card, 0 = what is free without `keep`, which is for training (0 = a guess from b). use: how often a piece is taken on average before it goes"""
        t0=time.time(); s.cuda=str(dev).startswith('cuda'); s.b,s.use,s.K=b,use,K; s.A=folders(names,root); s.F=[{k:np.asarray(np.memmap(f,KIND[k],'r',shape=(c,*S[k]))) for k,f in has.items()} for _,c,_,has in s.A]; s.N=sum(a[1] for a in s.A); s.rng=np.random.default_rng(seed+77)
        if not room:
            if s.cuda: free,_=torch.cuda.mem_get_info(); room=min(1.5,max(.25,(free+torch.cuda.memory_reserved()-torch.cuda.memory_allocated())/1e9-(keep or .7+.022*b)))        # 1.5 GB: more would help little, those 7400 pieces are changed all the time anyway
            else: room=.25
        n=int(room*1e9/PIECE); want=max(c/p for _,c,p,_ in s.A); s.still=len(s.A)==1 and s.A[0][1]<=n        # one folder that fits as a whole: it lies there once and nothing has to change
        s.R=s.A[0][1] if s.still else max(1,min(n,int(np.ceil(want)))//K)*K        # if everything fits several times, once is enough
        s.T={k:torch.empty((s.R,*S[k]),dtype=torch.uint8 if k=='M' else torch.int16,device=dev) for k in S}
        s.got=np.zeros(len(s.A)); s.drawn=0; s.order=[np.empty(0,np.int64) for _ in s.A]; s.rounds=np.zeros(len(s.A),int); s.at=0; s.debt=0.; s.late=0; s.new=0; s.err=None; s.end=False; s.lock=threading.Lock()
        s._fill(max(readers,4))
        s.free,s.full,s.way=queue.Queue(),queue.Queue(),[]
        if s.still: s.th=[]
        else:
            s.V=[[s.T[k][a:a+K] for k in S] for a in range(0,s.R,K)]        # the places of the pool, cut once, so that a change is a single call
            for _ in range(readers+3): s.free.put(s._room(K))
            s.th=[threading.Thread(target=s._read,daemon=True) for _ in range(readers)]
            for t in s.th: t.start()
        if say: print(f'{s.R} of {s.N} pieces on the card, {s.R*PIECE/1e9:.2f} GB, {time.time()-t0:.1f} s to read them'+(', all of them' if s.still else f', each used about {use:g} times'),flush=True)
    def _room(s,n):
        t={k:torch.empty((n,*S[k]),dtype=torch.uint8 if k=='M' else torch.int16,pin_memory=s.cuda) for k in S}; return t,{k:v.numpy() for k,v in t.items()}
    def _next(s,n):
        """the next n pieces of the stream as (folder, number). Folders take turns so that any stretch has their shares; within a folder the order is random, and none comes again before all have been"""
        with s.lock:
            p=np.array([a[2] for a in s.A]); F=np.empty(n,np.int64); I=np.empty(n,np.int64)
            for j in range(n):
                s.drawn+=1; a=int(np.argmax(p*s.drawn-s.got)); s.got[a]+=1
                if not len(s.order[a]): s.order[a]=s.rng.permutation(s.A[a][1]); s.rounds[a]+=1
                F[j],I[j]=a,s.order[a][-1]; s.order[a]=s.order[a][:-1]
            return F,I
    def _load(s,N,F,I):
        """pieces from the disk straight into memory the card can fetch from. One call for each folder and kind: every call has to ask Python for its turn when it is back, and between them the training goes on"""
        at=0
        for a in np.unique(F):        # F is sorted
            i=I[F==a]; n=len(i); _,_,_,has=s.A[a]
            for k in S:
                o=N[k][at:at+n]
                if k not in has: o[:]=(255 if 'Y' in has else 0) if k=='M' else -1 if k=='Y' else 99; continue        # Y is -1: a piece of a film without an answer, and M 0
                np.take(s.F[a][k],i,0,o,'clip')        # clip, or numpy takes a way round by a copy
                if k=='M': np.minimum(o,250,o)        # a real picture never counts as a drawn one
            at+=n
    def _fill(s,readers):
        """at the start: in the order of the files, which a slow disk likes, each piece to the place it has in the stream"""
        F,I=s._next(s.R); o=np.lexsort((I,F)); jobs=queue.Queue(); lock=threading.Lock()
        for a in range(0,s.R,64): jobs.put(o[a:a+64])
        def run():
            try:
                t,N=s._room(64)
                while not s.err:
                    try: at=jobs.get_nowait()
                    except queue.Empty: break
                    s._load(N,F[at],I[at])
                    with lock:
                        i=torch.from_numpy(at).to(s.T['y'].device)
                        for k in S: s.T[k].index_copy_(0,i,t[k][:len(at)].to(i.device))        # waits until it is there: the memory is used again at once
            except BaseException as e: s.err=e
        th=[threading.Thread(target=run,daemon=True) for _ in range(readers)]; [t.start() for t in th]; [t.join() for t in th]
        if s.err: raise s.err
    def _read(s):
        try:
            while not s.end:
                try: t,N=s.free.get(timeout=.5)
                except queue.Empty: continue
                F,I=s._next(s.K); o=np.lexsort((I,F)); s._load(N,F[o],I[o]); s.full.put((t,N))
        except BaseException as e: s.err=e
    def tick(s,b=None):
        """between two steps: the oldest pieces make room for new ones, as many as were used up. The copies run in the card's own order, after the last step and before the next: nobody waits, and no step sees half a piece. If the disk is late the pieces stay longer"""
        if s.err: raise s.err
        if s.still: return
        while s.way and s.way[0][1].query(): s.free.put(s.way.pop(0)[0])        # the card has fetched it, so the memory can be used again. Asked here and not by the threads that read: they never talk to the card, as nothing else may while a step is recorded
        s.debt=min(s.debt+(b or s.b)/s.use,4.*s.K+(b or s.b)/s.use)
        while s.debt>=s.K:
            try: t,N=s.full.get_nowait()
            except queue.Empty: s.late+=1; return
            torch._foreach_copy_(s.V[s.at],[t[k] for k in S],non_blocking=s.cuda)
            if s.cuda: ev=torch.cuda.Event(); ev.record(); s.way.append(((t,N),ev))
            else: s.free.put((t,N))
            s.at=(s.at+1)%len(s.V); s.debt-=s.K; s.new+=s.K
    def close(s):
        s.end=True
        for t in s.th: t.join()
