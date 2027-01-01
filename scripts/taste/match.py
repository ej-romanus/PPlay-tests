from where import DATA, HERE
from ev import *
from cine import rt as IR
import unicodedata
def nz(s):
    s=unicodedata.normalize('NFKD',s.lower()).encode('ascii','ignore').decode(); s=s.replace('&','and'); s=re.sub(r"[^a-z0-9 ]+"," ",s.replace("'","")); return re.sub(r'\s+',' ',s).strip()
def ml_names(s):
    y=(re.findall(r'\((\d{4})',s) or [None])[-1]; b=re.sub(r'\s*\(\d{4}.*$','',s); out=[]
    main=re.sub(r'\s*\(.*$','',b); al=[main]+re.findall(r'\(([^()]*)\)',b)
    for a in al:
        a=re.sub(r'^a\.k\.a\. ','',a.strip()); m=re.match(r"^(.*), (The|A|An|La|Le|Les|Il|El|L'|Das|Der|Die|Los|Las|I)$",a)
        out.append(nz((m[2]+' '+m[1]) if m else a))
    return out,int(y) if y else None
byname={'movie':{},'series':{}}   # name -> [(votes,id,year)]
for i in range(nI):
    n,y=ml_names(name[i])
    for k,a in enumerate(n): byname['movie'].setdefault(a,[]).append((cnt[i]*20*(1 if k==0 else .5),tt[i],y))
for x in T.values():
    y=int((x.get('releaseInfo')or'0')[:4] or 0)
    byname[x['type']].setdefault(nz(x['name']),[]).append((IR.get(x['id'],(0,1))[1],x['id'],y))
def find(t,s):
    s=s.strip(); y=None; m=re.match(r'^(.*?) \((\d{4})\)$',s)
    c=byname[t].get(nz(m[1] if m else s)); y=int(m[2]) if m else None
    if not m:
        m2=re.match(r'^(.*\D)(\d\d)$',s)
        if m2 and not c or (m2 and byname[t].get(nz(m2[1])) and not (c and s in('Apollo 13','Friday the 13'))):
            c2=byname[t].get(nz(m2[1]))
            if c2: 
                yy=int(m2[2]); yy+=2000 if yy<40 else 1900; c3=[x for x in c2 if x[2] and abs(x[2]-yy)<=1]
                if c3: return max(c3)[1]
                if not c: c=c2
    if not c: return None
    if y: c=[x for x in c if x[2] and abs(x[2]-y)<=1] or c
    return max(c)[1]
C=[]
for l in open(HERE+'/clusters.txt'):
    p=[a.strip() for a in l.rstrip('\n').split('|')]
    if len(p)<4: continue
    while len(p)<5:p.append('')
    k,title,tags,se,fi=p[:5]
    seen={}; miss=[]
    for t,s in(('series',se),('movie',fi)):
        s=s.replace('Steins;Gate','Steins:Gate')
        for n in s.split(';'):
            n=n.strip()
            if not n: continue
            i=find(t,n)
            if i: seen[i]=t
            else: miss.append(n)
    C.append(dict(key=k,title=title,tags=[a.strip() for a in tags.split(',')],m=seen,miss=miss))
if __name__=='__main__':
    keys={l.split('=')[0] for l in open(HERE+'/vocab.txt')}
    print(len(C),sum(len(c['m']) for c in C),'missing',sum(len(c['miss']) for c in C)); print('bad tags',{t for c in C for t in c['tags']}-keys)
    json.dump(C,open(DATA+'/w/clusters.json','w'))
    ms=[n for c in C for n in c['miss']]; print('; '.join(sorted(set(ms)))[:6500])
