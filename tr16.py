# tr16.py name k=v ... (tr15 for a graphics card that would otherwise wait for the processor) : trains PPlay's network for anime. Called like tr15.py, same lesson, same files. Data: folders of pieces joined by "+" (name:weight)
# The pieces lie on the card (pool.py), and one step is recorded there and repeated by one call (step.py, with the losses in kernels.py). If one of these does not work on a machine, a line says why, and it goes on without.
#   more options: graph=0 call by call, own=0 without kernels.py, room=GB for the pieces on the card (0 = chosen by itself), use=how often a piece is taken before it makes room for another
import os,sys,time,torch
H=os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0,H); import tr15 as V
from pool import Pool
from step import Step,fill
def main():
    name=sys.argv[1]; o=fill({}); D=V.DEV; cuda=D=='cuda'
    for a in sys.argv[2:]: k,v=a.split('=',1); o[k]=type(o[k])(v)
    torch.set_num_threads(int(os.environ.get('T','2'))); torch.manual_seed(o['seed']); os.makedirs(f"{H}/{o['out']}",exist_ok=True)
    if cuda: free,all_=torch.cuda.mem_get_info(); torch.cuda.set_per_process_memory_fraction(min(1.,max(.05,(free-2e8)/all_)))        # Windows would lend the card the laptop's own memory, which is many times slower, and say nothing. Better to stop at once
    p=Pool(o['data'],D,b=o['b'],room=o['room'],use=o['use'],seed=o['seed'],root=H); print(name,o,p.N,'pieces',flush=True)
    s=Step(o,p.T,p.R,D,H); o=s.o; print(f'in each step {s.nd} drawn, {s.na} real with an answer, {s.nf} of films',flush=True)
    t0=last=time.time(); n=n0=0; lost=0
    while True:
        n+=1; f=o['begin']+(1-o['begin'])*(time.time()-t0)/60/o['mins']
        if f>=1: break
        p.tick(); s(f)
        if n%20==0 and time.time()-last>o['every']:
            z=s.sums(); m=z[4]; l=int(s.f.lost); sp=(n-n0)/(time.time()-last); n0=n
            print(n,f'{sp:.1f} a second',f'{f:.2f} light {z[0]/m*1000:.3f} slope {z[1]/m*1000:.3f} colour {z[2]/m*1000:.3f} critic {z[3]/m:.3f} still {z[5]/m*1000:.3f}'+(f' told {z[6]/m*1000:.3f}' if s.TE else '')+(f'   {l-lost} steps left out' if l-lost>m*.05 else ''),flush=True)        # a few are normal: the card's half numbers were scaled up too far
            lost=l; last=time.time(); s.save(name,o); old=dict(o); V.tune(o,name); s.changed(old); p.b=s.b; p.use=o['use']
    s.save(name,o,True); print('done',n-1,flush=True); p.close()
if __name__=='__main__':
    try: main()
    except torch.cuda.OutOfMemoryError as e: raise SystemExit(f'too much for the memory of the card: take a smaller b, or room=.5. {str(e)[:200]}')
