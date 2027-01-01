"""Writes what the app ships: Taste.bin (places of titles) and TasteTitles.tsv (the names of those it may suggest)."""
import sys,struct,json,pickle,csv
from where import DATA, HERE
from hy3 import *
from fo import FO,EN
import match
ids,ZZ,mem=pickle.load(open(DATA+'/w/Z.pkl','rb')); TG=json.load(open(HERE+'/tags.json')); J=json.load(open(HERE+'/judged.json')); CL=json.load(open(DATA+'/w/clusters.json'))
at={t:i for i,t in enumerate(tt)}; h,_=hybrid(.9,.5,48); vec={}
pqa=(mn*cnt+3.3*200)/(cnt+200); lp=np.log(d+20); lpm,lps=lp[S].mean(),lp[S].std()
def flags(i):
    x=T.get(i); g=set((x.get('gs') or x.get('genres') or x.get('genre') or []) if x else []); t=set(TG.get(i,[])); jp=bool(x) and (x.get('country')or'').startswith('Japan')
    a='Animation' in g or 'animated' in t or 'anime' in t
    f=[bool(g&{'Documentary','Reality-TV','Talk-Show','Game-Show'}) or bool(t&{'doc','reality'}), 'Family' in g and a or 'kids' in t, a and not('anime' in t or jp and a), 'anime' in t or (a and jp)]
    fo=bool(x) and bool(x.get('country')) and x['country'].split(',')[0].strip() not in EN and not f[3]
    if i in at:
        m=F[at[i]]; fo=fo or bool(FO[at[i]]); f=[f[0] or m[0],f[1] or m[1],(f[2] or m[2]) and not m[3],f[3] or m[3]]
    return np.array(f+[(.55/.35)*(fo and not f[3])],float)
def unit1(v): return v/np.linalg.norm(v)
import guess
MIX={'seventies','goldenage','classicsbig','kindsofnew','christmas','cultfavourites','beauty','roadtrips','eighties','quietfilms','adventure','petrolheads','videogames','fierce','queer','spanishworld','indian','turkish','frenchfilm','japanesefilm','koreanfilm','nordic','bigdocs','twists','puzzles','biopics','offbeat'}
Mg=guess.ridge(guess.X,guess.Y,np.full(guess.X.shape[1],2.))
TGv={}
import build  # hand-tag places
for i,z_ in zip(ids,ZZ):
    ser=T.get(i,{}).get('type')=='series'
    v=z_
    if ser and i in at:   # MovieLens knows a few series through very few people: my tags count as much
        t=build.Vt_.get(i); c=build.CVs[mem[i]].mean(0) if mem.get(i) else None
        o=[x for x in(t,c) if x is not None]
        if o: v=unit1(.3*z_+.7*unit1(sum(unit1(x) for x in o)))
    if i not in at and i not in TG and i in T:   # only known by its collections: some of those hold very different titles
        tight=[k for k in mem.get(i,[]) if CL[k]['key'] not in MIX]; g_=unit1(guess.dense(T[i])@Mg)
        v=unit1(.5*unit1(build.CVs[tight].mean(0))+.5*g_) if tight else unit1(.2*v+.8*g_)
    vec[i]=unit1(np.r_[v,.35*flags(i)])
def quality(i):
    if i in J: return [35,50,62,75,90][J[i]]
    if i in TG: return 62
    if i in at: return float(np.clip(35+(pqa[at[i]]-3)*50,0,100))
    return 60
def pop(i): 
    if i in at and i not in TG: return float(np.clip((lp[at[i]]-lpm)/lps,-3,3))
    return .4 if i in TG else -.5
allv=np.array([vec[i] for i in ids]); sc=np.abs(allv).max(); print('scale',sc)
order=sorted(range(len(ids)),key=lambda k:int(ids[k][2:]))
out=bytearray(struct.pack('<4sHHf',b'TST1',53,0,float(sc))+struct.pack('<I',len(ids)))
for k in order:
    i=ids[k]; out+=struct.pack('<IBB',int(ids[k][2:]),int(round(quality(i))),int(round((pop(i)+3)*42)))+np.round(allv[k]/sc*127).astype(np.int8).tobytes()
# places for titles nobody rated
import guess
M=guess.ridge(guess.X,np.array([vec[i][:48] for i in guess.tr]),np.full(guess.X.shape[1],2.)).astype(np.float32)
fea=guess.G+['@'+c for c in guess.CO]+['#series']+['#%d'%y for y in(1950,1965,1980,1990,2000,2010,2020)]+['#anime','#1']
json.dump({'features':fea,'map':[[round(float(x),3) for x in r] for r in M]},open(DATA+'/w/out/TasteGuess.json','w'),separators=(',',':'))
# names
GM={'Children':'Family','Sci-Fi':'Sci-Fi','Musical':'Music','Film-Noir':'Crime','IMAX':'','(no genres listed)':''}
GL=['Action','Adventure','Animation','Biography','Comedy','Crime','Documentary','Drama','Family','Fantasy','History','Horror','Mystery','Romance','Sci-Fi','Sport','Thriller','War','Western','Reality-TV','Talk-Show','Game-Show','Music']
inC=defaultdict(list) if 'defaultdict' in globals() else __import__('collections').defaultdict(list)
for k,c in enumerate(CL):
    for i in c['m']: inC[i].append(k)
rows=[];src=[0,0]
special=re.compile(r'Louis C\.K\.|Bill Cosby')
for i in ids:
    if i in T:
        x=T[i]; g=x.get('gs') or x.get('genres') or x.get('genre') or []; n=x['name']; y=(re.match(r'\d{4}',x.get('releaseInfo')or'') or [''])[0]; ty=x['type'][0]; day=(x.get('released')or'')[:10]
        if quality(i)<50 and not inC.get(i): continue
        src[0]+=1
    else:
        k=at[i]
        if not((pqa[k]>=3.5 and cnt[k]>=500) or inC.get(i)) or special.search(name[k]) or not re.search(r'\(\d{4}',name[k]): continue
        y=re.findall(r'\((\d{4})',name[k])[-1]; b=re.sub(r'\s*\(\d{4}.*$','',name[k]); b=re.sub(r'\s*\(.*$','',b); m=re.match(r"^(.*), (The|A|An|La|Le|Les|Il|El|L'|Das|Der|Die|Los|Las|I)$",b)
        n=(m[2]+('' if m[2]=="L'" else ' ')+m[1]) if m else b; g=[GM.get(a,a) for a in gen[name[k]].split('|')]; ty='M'; day=''; src[1]+=1
    gs=[a for a in dict.fromkeys(g) if a in GL]
    rows.append((ty,int(i[2:]),n.replace('\t',' '),y,''.join(chr(97+GL.index(a)) for a in gs)))
rows.sort(key=lambda r:r[1]); open(DATA+'/w/out/TasteTitles.tsv','w').write('\n'.join('\t'.join(map(str,r)) for r in rows)+'\n')
open(DATA+'/w/out/Taste.bin','wb').write(out)
json.dump({c['key']:[int(i[2:]) for i in c['m']] for c in CL},open(DATA+'/w/out/TasteCollections.json','w'),separators=(',',':'))
print('named',len(rows),src)
import os
for f in os.listdir(DATA+'/w/out'): print(f,os.path.getsize(DATA+'/w/out/'+f))
