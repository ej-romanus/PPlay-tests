from where import DATA, HERE
# Collaborative embeddings for films; evaluated on held-out users.
import polars as pl, numpy as np, scipy.sparse as sp, time, sys
from numpy.linalg import cholesky
t=time.time()
F=pl.read_parquet(DATA+'/w/films.parquet'); R=pl.read_parquet(DATA+'/w/ratings.parquet')
N=int(sys.argv[1]) if len(sys.argv)>1 else 9000
F=F.head(N) if False else F.filter(pl.col('n')>=150)
ids=F['movieId'].to_numpy(); ix={m:i for i,m in enumerate(ids)}
R=R.filter(pl.col('movieId').is_in(ids.tolist()))
um=R.group_by('userId').agg(pl.len().alias('k'),pl.col('rating').mean().alias('um'))
R=R.join(um.filter(pl.col('k')>=15),on='userId')
u,uid=np.unique(R['userId'].to_numpy(),return_inverse=True)
i=np.array([ix[m] for m in ids]); lut=np.zeros(ids.max()+1,int); lut[ids]=np.arange(len(ids))
iid=lut[R['movieId'].to_numpy()]
rat=R['rating'].to_numpy(); mean=R['um'].to_numpy()
# liked: >= user's mean and >=3.5
like=((rat>=np.maximum(3.5,mean)) ).astype(np.float32)
dis=((rat<=mean-1)).astype(np.float32)
ts=R['timestamp'].to_numpy()
np.savez(DATA+'/w/m.npz',uid=uid.astype(np.int32),iid=iid.astype(np.int32),like=like,dis=dis,ids=ids,rat=rat,ts=ts)
print(len(u),len(ids),like.sum(),time.time()-t)
