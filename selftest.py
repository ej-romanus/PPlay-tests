# selftest.py k=v ... : a few minutes on the machine that trains. Which number of pieces a step (b) is best for tr16.py, and what do the recorded step (graph=1) and the own kernels (own=1) bring? The last line is the call for tr16.py
#   python selftest.py data=d2+tw11:2+rx start=m4      sizes=32,64 sec=5 go into it too. Nothing is saved, no other program is touched. Nothing else may use the card meanwhile, or the numbers are wrong.
import os,sys,time,json,gc,subprocess,threading
H_=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H_)
LESSON=dict(realw=.02,crisp=.85,gan=.0025,ganfrom=.1,steep=18,lr=8e-4,dark=0,calm=35,rim=9,fringe=.1,still=7,stillb=12,col=2,colg=6,mass=5,loose=2.4,tip=8,thin=1.3,faintw=.015,inv=50,two=.5,grey=1,even=4)
def smi(*q):
    """what the card says of itself, one answer for each question (None: this driver doesn't know it)"""
    def ask(q):
        try: r=subprocess.run(['nvidia-smi','--query-gpu='+','.join(q),'--format=csv,noheader,nounits','-i','0'],capture_output=True,text=True,timeout=8)
        except (OSError,subprocess.TimeoutExpired): return None
        a=[x.strip() for x in r.stdout.strip().split('\n')[0].split(',')]; return a if r.returncode==0 and len(a)==len(q) else None
    a=ask(q) or ([(ask([x]) or [None])[0] for x in q] if len(q)>1 else [None]); return [None if x is None or x.startswith('[') or 'N/A' in x else x for x in a]        # one unknown word spoils the whole answer, then each is asked alone
WHY={4:'power limit',8:'the card slows itself down (heat or power)',32:'heat (driver)',64:'heat (card)',128:'the mains adapter or the laptop asks for less'}
def why(x):
    try: x=int(x,16)
    except (TypeError,ValueError): return ''
    return ', '.join(v for k,v in WHY.items() if x&k)
def number(x):
    try: return float(x)
    except (TypeError,ValueError): return None
def machine():
    import torch; print('torch',torch.__version__,'cuda',torch.version.cuda,'python',sys.version.split()[0],'processors',os.cpu_count(),flush=True)
    if torch.cuda.is_available():
        q=['name','driver_version','memory.free','memory.total','temperature.gpu','power.draw','enforced.power.limit','clocks.sm','clocks.max.sm','clocks.mem','clocks.max.mem','pcie.link.gen.max','pcie.link.width.current','pstate']; a=smi(*q)
        print('card',torch.cuda.get_device_name(0)); print('  '+', '.join(f'{k} {v}' for k,v in zip(q[1:],a[1:]) if v is not None) or '  nvidia-smi says nothing',flush=True)
    if os.name=='nt':
        try:
            import ctypes
            class P(ctypes.Structure): _fields_=[('ac',ctypes.c_ubyte),('flag',ctypes.c_ubyte),('left',ctypes.c_ubyte),('saver',ctypes.c_ubyte),('t',ctypes.c_ulong),('full',ctypes.c_ulong)]
            p=P(); ctypes.windll.kernel32.GetSystemPowerStatus(ctypes.byref(p)); print('mains:',{0:'NOT PLUGGED IN: the card runs at a fraction of its speed',1:'plugged in'}.get(p.ac,'unknown')+(', battery saver ON' if p.saver==1 else ''))
            r=subprocess.run(['powercfg','/getactivescheme'],capture_output=True,text=True,errors='replace',timeout=8); print('power plan:',r.stdout.strip()[-60:],flush=True)
        except Exception as e: print('mains: could not ask,',repr(e)[:80],flush=True)
class Watch(threading.Thread):
    """asks the card twice a second while it works"""
    def __init__(s): super().__init__(daemon=True); s.a=[]; s.on=True; s.w=next((x for x in ('clocks_event_reasons.active','clocks_throttle_reasons.active') if smi(x)[0]),'pstate')        # the newer and the older name for the same
    def run(s):
        q=('utilization.gpu','temperature.gpu','clocks.sm','power.draw',s.w)
        while s.on:
            a=smi(*q)
            if a[0] is None: return
            s.a.append(a); time.sleep(.5)
    def end(s):
        s.on=False; s.join(10); n=lambda i:[x for x in (number(a[i]) for a in s.a) if x is not None]; m=lambda i,f:f(n(i)) if n(i) else None; mean=lambda v:sum(v)/len(v); w=sorted({why(a[4]) for a in s.a}-{''})
        return dict(busy=m(0,mean),temp=m(1,max),mhz=m(2,mean),watt=m(3,mean),why='; '.join(w) if s.w!='pstate' else '')
def one(o,sec):
    """one setting, in a program of its own: when it ends the card is as empty as before, whatever went wrong"""
    import torch,tr15 as V; from pool import Pool,PIECE; from step import Step
    dev=V.DEV; cuda=dev=='cuda'; torch.set_num_threads(int(os.environ.get('T','2'))); r={}
    try:
        if cuda:
            free,total=torch.cuda.mem_get_info(); torch.cuda.set_per_process_memory_fraction(max(.05,(free-2e8)/total)); r['free']=free/1e9        # Windows would lend the card the laptop's own memory when it is full, which is many times slower. Better to hear at once that it is too much
        p=Pool(o['data'],dev,b=o['b'],room=.25,root=H_,say=False); go=Step(o,p.T,p.R,dev,H_); n=0
        if cuda: torch.cuda.reset_peak_memory_stats()        # what the check of the kernels took for a moment is not what a step needs
        def step(): p.tick(); go(.5)        # in the middle of the lesson, when everything in it is on
        wait=lambda:torch.cuda.synchronize() if cuda else None
        t=time.time()
        while n<8 or time.time()-t<min(3,sec): step(); n+=1        # the first steps look for the best way to calculate, and the fifth is recorded
        r['own']=int(bool(go.kern)); r['note']=go.why.get('own','')
        if cuda and 'graph' in go.why: raise RuntimeError('could not record: '+go.why['graph'])
        wait(); w=Watch()
        if cuda: w.start()
        c=time.process_time(); t=time.time(); n=0
        while n<3 or time.time()-t<sec: step(); n+=1
        wait(); t=time.time()-t; z=go.sums(); r.update(light=z[0]/z[4]*1000,steps=n/t,pieces=n*o['b']/t,cpu=(time.process_time()-c)/t,late=p.late)
        if cuda: r.update(w.end()); r.update(mem=torch.cuda.max_memory_reserved()/1e9,pool=p.R*PIECE/1e9)
        p.close()
    except Exception as e: r=dict(r,bad='too large for the card' if 'out of memory' in str(e).lower() else f'{type(e).__name__}: {str(e)[:300]}')
    print('@'+json.dumps(r),flush=True); sys.stdout.flush(); os._exit(0)        # at once, without waiting for threads
def run(a,b,graph,sec,own=1):
    try: q=subprocess.run([sys.executable,os.path.abspath(__file__),'--one',*[f'{k}={v}' for k,v in a.items()],f'b={b}',f'graph={graph}',f'own={own}',f'sec={sec}'],capture_output=True,text=True,errors='replace',timeout=90+4*sec)
    except subprocess.TimeoutExpired: r=dict(bad='took too long, ended')
    else: x=[l for l in q.stdout.split('\n') if l.startswith('@')]; r=json.loads(x[-1][1:]) if x else dict(bad='ended early: '+(q.stderr.strip().split('\n') or [''])[-1][:300])
    f=lambda k,t:t.format(r[k]) if r.get(k) is not None else ''
    print(f'b={b:<4} graph={graph} own={r.get("own",own)}  '+(r['bad'] if 'bad' in r else f"{r['steps']:5.1f} steps a second, {r['pieces']:5.0f} pieces{f('mem',', {:.1f} GB')}{f('busy',', card {:.0f}% busy')}{f('mhz',', {:.0f} MHz')}{f('watt',', {:.0f} W')}{f('temp',', {:.0f} C')}, processor {r['cpu']*100:.0f}% of one core"+(f", held back by: {r['why']}" if r.get('why') else '')+(', THE DISK IS LATE' if r['late']>r['steps']*sec*.2 else '')+(', LIGHT IS NO NUMBER' if r['light']!=r['light'] else '')+(f"   own kernels are not used: {r['note'][:200]}" if r['note'] else '')),flush=True); return r
def main():
    import glob
    a=dict(x.split('=',1) for x in sys.argv[1:] if '=' in x); sizes=[int(x) for x in a.pop('sizes','32,64,96,128,192,256').split(',')]; sec=float(a.pop('sec',5)); a.setdefault('data','+'.join(sorted(os.path.basename(f)[:-4] for f in glob.glob(f'{H_}/*.all'))))
    if not a['data']: raise SystemExit('no pieces here: say data=FOLDER')
    machine(); t0=time.time(); R={}
    for graph,own in (1,1),(1,0),(0,1),(0,0):        # the first pair that works at all counts
        best=0; worse=0
        for b in sizes:
            r=R[b,graph,own]=run(a,b,graph,sec,own)
            if r.get('bad')=='too large for the card': break        # so are the larger ones
            if 'could not record' in r.get('bad',''): break
            v=r.get('pieces',0); worse=worse+1 if v<best*.97 else 0; best=max(best,v)
            if worse>1: break
        if best: break
        print(f'graph={graph} own={own} does not work here, so another way')
    good={k:r for k,r in R.items() if 'bad' not in r}
    if not good: raise SystemExit('no setting worked')
    top=max(r['pieces'] for r in good.values()); b,g,w=min(k for k,r in good.items() if r['pieces']>=.97*top)        # as good as the best: then the smaller one, which learns in more steps
    way={(g,w):good[b,g,w]}
    for k in {(0,w),(g,0)}-{(g,w)}:        # the same size without the one, and without the other
        r=run(a,b,k[0],sec,k[1])
        if 'bad' not in r: way[k]=r
    (g,own),r=max(way.items(),key=lambda x:x[1]['pieces']); room=max(.25,min(1.5,r['free']-(r['mem']-r['pool'])-.4)) if 'mem' in r else 0
    print(f"BEST: {r['steps']:.1f} steps, {r['pieces']:.0f} pieces a second   ({time.time()-t0:.0f} s)")
    print(f"python tr16.py NAME data={a['data']} start={a.get('start','m4')} mins=40 b={b} graph={g} own={own}"+(f' room={room:.2f} ' if room else ' ')+' '.join(f'{k}={v}' for k,v in {**LESSON,**a}.items() if k not in ('data','start')))
if __name__=='__main__':
    if '--one' in sys.argv:
        a=dict(x.split('=',1) for x in sys.argv if '=' in x); sec=float(a.pop('sec')); from step import fill; o=fill(dict(start='m4'))
        for k,v in {**LESSON,**a}.items(): o[k]=type(o[k])(v)
        one(o,sec)
    else: main()
