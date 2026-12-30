from where import DATA, HERE
from prof import *
import pickle
O=np.load(DATA+'/w/old.npy'); print(O.shape,np.percentile(O,[50,90,99]),(O<=-1).mean(),np.isfinite(O).mean())
O=np.where(np.isfinite(O)&(O>-1),O,0)
import guess
Mj=json.load(open(DATA+'/w/out/TasteGuess.json')); M=np.array(Mj['map'])
gx=np.array([guess.dense(T[tt[i]]) for i in S]); gv=unit(np.hstack([unit(gx@M),.35*F[S]]))
cases[:]=cases[:1500]
if __name__=='__main__':
    b=.08*q+.03*pop
    score(O,'today'); score(s+b,'place'); 
    for w in(.1,.2,.4): score(s+w*O+b,f'place + {w} today')
    g=gv@gv.T; score(g+b,'guess both'); score(gv@V52.T+b,'seed guessed'); score(gv@V52.T+.3*O+b,'seed guessed + .3 today')
    score(gv@V52.T+.6*O+b,'seed guessed + .6 today')
