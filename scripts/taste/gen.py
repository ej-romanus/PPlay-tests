from where import DATA, HERE
import polars as pl, numpy as np, time
t=time.time(); ids=np.load(DATA+'/w/m.npz')['ids']
g=pl.read_csv(DATA+'/ml/ml-latest/genome-scores.csv',schema_overrides={'relevance':pl.Float32})
mi=g['movieId'].to_numpy(); ti=g['tagId'].to_numpy(); r=g['relevance'].to_numpy()
um,inv=np.unique(mi,return_inverse=True); M=np.zeros((len(um),ti.max()),np.float32); M[inv,ti-1]=r
row={m:i for i,m in enumerate(um)}; idx=np.array([row.get(m,-1) for m in ids]); A=np.full((len(ids),M.shape[1]),np.nan,np.float32); ok=idx>=0; A[ok]=M[idx[ok]]
np.save(DATA+'/w/genome.npy',A); print(A.shape,ok.sum(),time.time()-t)
tg=pl.read_csv(DATA+'/ml/ml-latest/genome-tags.csv')['tag'].to_list(); print(' ; '.join(tg))
