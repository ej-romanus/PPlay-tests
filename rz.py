import urllib.request,urllib.error,http.client,io,zipfile,time,random
def ask(q,t,left=9):   # the server says 503 when it is asked too often: wait longer each time
    for i in range(left):
        try:
            r=urllib.request.urlopen(q,timeout=t); return r.headers,r.read()
        except (urllib.error.URLError,http.client.HTTPException,ConnectionError,TimeoutError) as e:
            if i==left-1 or (isinstance(e,urllib.error.HTTPError) and e.code not in (429,500,502,503,504)): raise RuntimeError(str(e)) from None
            time.sleep(min(120,3*2**i)*(.5+random.random()))
B='https://s3.amazonaws.com/download.opencontent.netflix.com/'
class R(io.RawIOBase):
    def __init__(s,k):
        s.u=B+k; s.p=0; s.n=int(ask(urllib.request.Request(s.u,method='HEAD'),60)[0]['Content-Length'])
    def seekable(s):return True
    def readable(s):return True
    def tell(s):return s.p
    def seek(s,o,w=0): s.p=o if w==0 else s.p+o if w==1 else s.n+o; return s.p
    def readinto(s,b):
        n=min(len(b),s.n-s.p)
        if n<=0:return 0
        r=ask(urllib.request.Request(s.u,headers={'Range':f'bytes={s.p}-{s.p+n-1}'}),120)[1]; s.p+=len(r); b[:len(r)]=r; return len(r)
def z(k): return zipfile.ZipFile(io.BufferedReader(R(k),1<<22))
