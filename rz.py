import urllib.request,io,zipfile
B='https://s3.amazonaws.com/download.opencontent.netflix.com/'
class R(io.RawIOBase):
    def __init__(s,k):
        s.u=B+k; s.p=0; r=urllib.request.urlopen(urllib.request.Request(s.u,method='HEAD'),timeout=60); s.n=int(r.headers['Content-Length'])
    def seekable(s):return True
    def readable(s):return True
    def tell(s):return s.p
    def seek(s,o,w=0): s.p=o if w==0 else s.p+o if w==1 else s.n+o; return s.p
    def readinto(s,b):
        n=min(len(b),s.n-s.p)
        if n<=0:return 0
        r=urllib.request.urlopen(urllib.request.Request(s.u,headers={'Range':f'bytes={s.p}-{s.p+n-1}'}),timeout=120).read(); s.p+=len(r); b[:len(r)]=r; return len(r)
def z(k): return zipfile.ZipFile(io.BufferedReader(R(k),1<<22))
