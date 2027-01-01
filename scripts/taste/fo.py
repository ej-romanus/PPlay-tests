from where import DATA, HERE
from prof import *
EN={'United States','USA','United Kingdom','UK','Canada','Australia','Ireland','New Zealand'}
co=[(T[tt[i]].get('country')or'').split(',')[0].strip() if tt[i] in T else None for i in range(nI)]
gf=A[:,tg.index('foreign')]
FO=np.array([ (c not in EN if c else gf[i]>.7) and F[i][3]==0 for i,c in enumerate(co)],float); print('foreign',FO.sum(),FO[S].sum())
if __name__=='__main__':
    for w in(0,.35,.55,.8):
        v=unit(np.hstack([h,.35*F,w*FO[:,None]]))[S]; s[:]=v@v.T
        ev2(mk(0,neg=.2),f'foreign {w}',ks=(3,10))
