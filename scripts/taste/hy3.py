from where import DATA, HERE
from hy2 import *
MG={}
import csv
gen={}
for r_ in csv.reader(open(DATA+'/ml/ml-latest/movies.csv')): gen[r_[1]]=r_[2]
an=A[:,tg.index('anime')]
F=np.array([[ 'Documentary' in gen.get(n,''), 'Children' in gen.get(n,''), 'Animation' in gen.get(n,'') and an[i]<.6, an[i]>=.6 ] for i,n in enumerate(name)],float)
print('flags',F.sum(0))
def fr(i):
    x=T[tt[i]]; 
    try: q=float(x.get('imdbRating') or 6)
    except: q=6
    p=(x.get('popularities')or{}); return q,p.get('trakt') or 0,p.get('moviedb') or 0
RT=np.array([fr(i) for i in S]); print(np.percentile(RT,[5,25,50,75,95],axis=0))
if __name__=='__main__':
    h,_=hybrid(.9,.5,48); hs=h[S]; z=lambda v:(v-v.mean())/v.std()
    q2=z(RT[:,0]); p2=z(np.log(RT[:,1]+1)); p3=z(np.log(RT[:,2]+.1)); pop=z(np.log(d[S]+20)); q=z(pq)
    print('corr q',np.corrcoef(q,q2)[0,1],'pop trakt',np.corrcoef(pop,p2)[0,1],'tmdb',np.corrcoef(pop,p3)[0,1])
    for f in(0,.2,.4,.6):
        v=unit(np.hstack([hs,f*F[S]])); s=v@v.T; score(s+.08*q+.03*pop,f'flags {f} table q/pop')
    v=unit(np.hstack([hs,.3*F[S]])); s=v@v.T
    for a,b in((.08,.03),(.08,0),(.05,.03),(.12,.03),(.12,.06)): score(s+a*q2+b*p2,f'runtime q {a} trakt {b}')
    score(s+.08*q2+.03*pop,'runtime q, table pop'); score(s+.08*q+.03*p2,'table q, trakt pop')
