from where import DATA, HERE
import sys; 
from tagmap import *
from fold import FOLD
TG=json.load(open(HERE+'/tags.json')); CL=json.load(open(DATA+'/w/clusters.json')); ki={k:i for i,k in enumerate(keys)}
H,_=hybrid(.9,.5,48); at={t:i for i,t in enumerate(tt)}
def bn(tags):
    b=np.zeros(len(keys)); 
    for a in tags:
        if a in ki:b[ki[a]]=1
    return b
b8=binary(8); M8=fit(b8,H)
# hand tags: also check against MovieLens where I tagged films it knows
both=[i for i in TG if i in at]; print('tagged and in MovieLens',len(both))
P=apply(np.array([bn(TG[i]) for i in both]),M8); print('  cos of my tags to the real place',np.mean((P*H[[at[i] for i in both]]).sum(1)))
R=np.array([bn(TG[i]) for i in TG]); Vt_=dict(zip(TG,apply(R,M8)))
def base(i,hide=()): 
    if i in at and i not in hide: return H[at[i]]
    return Vt_.get(i)
def colvec(c,hide=()):
    m=[base(i,hide) for i in c['m']]; m=[x for x in m if x is not None]
    t=apply(bn([FOLD.get(a,a) for a in c['tags']])[None],M8)[0]
    return unit((.35*t+.65*unit(np.mean(m,0)[None])[0])[None])[0]
CVs=np.array([colvec(c) for c in CL])
if __name__=='__main__':
    CV=np.array([colvec(c) for c in CL]); mem=collections.defaultdict(list) if 'collections' in globals() else {}
    from collections import defaultdict; mem=defaultdict(list)
    for k,c in enumerate(CL):
        for i in c['m']: mem[i].append(k)
    size=np.array([len(c['m']) for c in CL])
    # held-out films: what does the place from tags + collections give?
    fl=[i for i in both if mem.get(i)]; T_=H[[at[i] for i in fl]]
    CVh=np.array([colvec(c,set(fl)) for c in CL])
    pt=np.array([Vt_[i] for i in fl]); pc=unit(np.array([CVh[mem[i]].mean(0) for i in fl]))
    for a in(0,.3,.5,.7,1): print(len(fl),'collections share',a,'cos',(unit((1-a)*pt+a*pc)*T_).sum(1).mean())
    np.save(DATA+'/w/CV.npy',CV)
    Z={}
    for i in set(TG)|set(mem)|set(at):
        if i in at: Z[i]=H[at[i]]; continue
        p=Vt_.get(i); c=unit(CV[mem[i]].mean(0)[None])[0] if mem.get(i) else None
        Z[i]= p if c is None else c if p is None else unit((.6*p+.4*c)[None])[0]
    ids=list(Z); ZZ=np.array([Z[i] for i in ids]); print(ZZ.shape)
    import pickle; pickle.dump((ids,ZZ,dict(mem)),open(DATA+'/w/Z.pkl','wb'))
    nm={i:T[i]['name'] for i in T}; nm.update({t:name[i] for t,i in at.items() if t not in nm}); ty={i:T[i]['type'] for i in T}
    ix={i:k for k,i in enumerate(ids)}; ser=np.array([ty.get(i)=='series' for i in ids]); fil=np.array([i in T and ty[i]=='movie' for i in ids])
    names={ (ty.get(i),nm[i]):i for i in ids}
    def near(t,n):
        i=names[(t,n)]; s=ZZ@ZZ[ix[i]]; 
        a=[nm[ids[k]] for k in np.argsort(-np.where(ser,s,-9)) if ids[k]!=i][:9]; b=[nm[ids[k]] for k in np.argsort(-np.where(fil,s,-9)) if ids[k]!=i][:7]
        print(f'{n}: {"; ".join(a)}\n      films: {"; ".join(b)}')
    for n in('Breaking Bad','Friends','The Bear','Attack on Titan','Dark','Bridgerton','The Office','Planet Earth','Squid Game','Crash Landing on You','Game of Thrones','Chernobyl','Ted Lasso','Severance','Bluey','Sherlock','Rick and Morty','Steins;Gate 0'): near('series',n)
    for n in('Oppenheimer','Sinners','Parasite','Superbad','Interstellar','Paddington in Peru','Anora','The Dark Knight','Get Out','Past Lives'): near('movie',n) if ('movie',n) in names else print('no',n)
