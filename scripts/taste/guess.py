from where import DATA, HERE
# places for titles nobody has rated: from genres, country, decade and the words of the description
import pickle,json,re,numpy as np,collections,io,contextlib
with contextlib.redirect_stdout(io.StringIO()): from cine import T
ids,ZZ,mem=pickle.load(open(DATA+'/w/Z.pkl','rb')); ix={i:k for k,i in enumerate(ids)}
unit=lambda E:E/np.maximum(1e-9,np.linalg.norm(E,axis=1,keepdims=True))
G=['Action','Adventure','Animation','Biography','Comedy','Crime','Documentary','Drama','Family','Fantasy','History','Horror','Mystery','Romance','Sci-Fi','Sport','Thriller','War','Western','Reality-TV','Talk-Show','Game-Show','Music','Musical','Short','News','Game Show']
CO=['United States','United Kingdom','Japan','South Korea','India','France','Spain','Germany','Canada','Australia','Turkey','Italy','China','Mexico']
STOP=set('about after against also back been before between during find first from have into life must only over that their them they through time what when where which while will with world year years young story take than more down each other series film follows finds becomes gets around upon himself herself them this whose who your make makes comes when must however then named goes help sets begins under discovers tries learns'.split())
def words(x):
    t=((x.get('description')or'')[:200]+' '+x['name']).lower(); w=re.findall(r'[^\W\d_]+',t); return {a[:-1] if a[-1]=='s' else a for a in w if len(a)>3 and a not in STOP}
def year(x):
    m=re.match(r'\d{4}',x.get('releaseInfo')or''); return int(m[0]) if m else 2015
def dense(x):
    g=set(x.get('gs') or x.get('genres') or x.get('genre') or []); c=(x.get('country')or'').replace('USA','United States').split(',')[0].strip(); y=year(x)
    v=[a in g for a in G]+[c==a for a in CO]+[x['type']=='series']+[max(0,1-abs(y-d)/12) for d in(1950,1965,1980,1990,2000,2010,2020)]+[('Animation' in g) and c=='Japan',1]
    return np.array(v,float)
tr=[i for i in ids if i in T]; X=np.array([dense(T[i]) for i in tr]); Y=ZZ[[ix[i] for i in tr]]
W=[words(T[i]) for i in tr]; cn=collections.Counter(a for w in W for a in w); voc=[a for a,n in cn.most_common() if n>=12][:900]; vi={a:k for k,a in enumerate(voc)}
B=np.zeros((len(tr),len(voc))); 
for r,w in enumerate(W):
    for a in w:
        if a in vi:B[r,vi[a]]=1
def ridge(X,Y,l): return np.linalg.solve(X.T@X+np.diag(l),X.T@Y)
if __name__=='__main__':
    r=np.random.default_rng(1).random(len(tr))<.8; print(len(tr),X.shape,len(voc))
    c=lambda M,X_:(unit(X_@M)*Y).sum(1)[~r].mean()
    print('mean only',(unit(np.tile(Y.mean(0),(len(Y),1)))*Y).sum(1).mean()); M=ridge(X[r],Y[r],np.full(X.shape[1],2.)); print('genres etc',c(M,X))
    XB=np.hstack([X,B])
    for l in(5,15,40): print('with words',l,c(ridge(XB[r],Y[r],np.r_[np.full(X.shape[1],2.),np.full(len(voc),float(l))]),XB))
