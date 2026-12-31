# fetch.py TAG [NAME...] : loads the drawings that GitHub's machines made (files of a pre-release of this public repository) and unpacks them beside the programs, three at a time, while they load. Needs: pip install zstandard
import sys,json,urllib.request,tarfile,os,concurrent.futures as cf,zstandard
R='https://api.github.com/repos/ej-romanus/PPlay-tests/releases/tags/'+sys.argv[1]; H=os.path.dirname(os.path.abspath(__file__))
A={a['name']:a['browser_download_url'] for a in json.load(urllib.request.urlopen(R))['assets'] if a['name'].endswith('.tar.zst')}
def stem(k): return k if k.islower() or sys.platform not in ('win32','darwin') else k+'_'        # Windows and the Mac take y.bin and Y.bin for one and the same file
def named(m,p):
    m=tarfile.data_filter(m,p); d,_,b=m.name.rpartition('/'); s,x=os.path.splitext(b); return m.replace(name=(d+'/' if d else '')+stem(s)+x,deep=False) if x=='.bin' else m
def one(n):
    d=n.split('.')[0]+'.all'
    if os.path.exists(f'{H}/{d}/0'): return n,'was there'
    t=f'{H}/{d}.new'
    with urllib.request.urlopen(A[n]) as r, zstandard.ZstdDecompressor().stream_reader(r) as z, tarfile.open(fileobj=z,mode='r|') as f: f.extractall(t,filter=named)
    os.replace(f'{t}/{d}',f'{H}/{d}'); os.rmdir(t); return n,open(f'{H}/{d}/0').read()+' pieces'
with cf.ThreadPoolExecutor(3) as p:
    for q in [p.submit(one,n) for n in sorted(A) if len(sys.argv)<3 or n.split('.')[0] in sys.argv[2:]]: print(*q.result(),flush=True)
