from where import DATA, HERE
import gzip,json,collections
L=json.load(gzip.open(DATA+'/raw/cinemeta.json.gz'))
rt={}
for i,line in enumerate(gzip.open(DATA+'/raw/title.ratings.tsv.gz','rt')):
    if i: a,b,c=line.split('\t'); rt[a]=(float(b),int(c))
man=json.load(open(DATA+'/raw/manifest.json')); print([(c['type'],c['id'],c.get('name')) for c in man['catalogs']])
T={}
for k,v in L.items():
    for x in v: T.setdefault(x['id'],x)
print(len(T), collections.Counter(x['type'] for x in T.values()))
def show(k,n=25):
    print('\n',k,len(L.get(k,[])))
    for x in L.get(k,[])[:n]: 
        r=rt.get(x['id'],(None,0)); print('  ',x['name'][:40],x.get('releaseInfo'),x.get('imdbRating'),r[1],(x.get('popularities')or{}).get('trakt'),(x.get('country')or'')[:20],x.get('genres'))
if __name__=='__main__':
    for k in ('movie|top|Comedy|2','series|top|Drama|1','series|imdbRating|None|0','movie|imdbRating|None|0','movie|year|2026|0','series|top|Animation|0','movie|top|War|3'): show(k,14)
    for t in('movie','series'):
        for p in range(6):
            ids=[x['id'] for k,v in L.items() if k.startswith(t+'|top|') and k.endswith('|%d'%p) for x in v]
            v=sorted(rt.get(i,(0,0))[1] for i in ids); q=sorted(rt.get(i,(0,0))[0] for i in ids); n=len(v)
            if n: print(t,p,n,'votes q10/25/50',v[n//10],v[n//4],v[n//2],'rating',q[n//10],q[n//4],q[n//2])
