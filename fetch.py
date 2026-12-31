# fetch.py TAG [NAME...] : loads the drawings that GitHub's machines made (files of a pre-release of this public repository) and unpacks them beside the programs, three at a time, while they load. Needs: pip install zstandard
import sys,json,urllib.request,tarfile,os,concurrent.futures as cf,zstandard
R='https://api.github.com/repos/ej-romanus/PPlay-tests/releases/tags/'+sys.argv[1]; H=os.path.dirname(os.path.abspath(__file__))
A={a['name']:a['browser_download_url'] for a in json.load(urllib.request.urlopen(R))['assets'] if a['name'].endswith('.tar.zst')}
def one(n):
    d=n.split('.')[0]+'.all'
    if os.path.exists(f'{H}/{d}/0'): return n,'was there'
    t=f'{H}/{d}.new'
    with urllib.request.urlopen(A[n]) as r, zstandard.ZstdDecompressor().stream_reader(r) as z, tarfile.open(fileobj=z,mode='r|') as f: f.extractall(t,filter='data')
    os.replace(f'{t}/{d}',f'{H}/{d}'); os.rmdir(t); return n,open(f'{H}/{d}/0').read()+' pieces'
with cf.ThreadPoolExecutor(3) as p:
    for q in [p.submit(one,n) for n in sorted(A) if len(sys.argv)<3 or n.split('.')[0] in sys.argv[2:]]: print(*q.result(),flush=True)
