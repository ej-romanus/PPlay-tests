from where import DATA, HERE
import polars as pl, numpy as np, time
t=time.time()
d=DATA+'/ml/ml-latest/'
r=pl.read_csv(d+'ratings.csv',schema_overrides={'userId':pl.Int32,'movieId':pl.Int32,'rating':pl.Float32,'timestamp':pl.Int64})
l=pl.read_csv(d+'links.csv',schema_overrides={'imdbId':pl.Utf8}); m=pl.read_csv(d+'movies.csv')
s=r.group_by('movieId').agg(pl.len().alias('n'),pl.col('rating').mean().alias('mean'),(pl.col('rating')>=4).mean().alias('love'),(pl.col('rating')<=2).mean().alias('hate')).sort('n',descending=True)
s=s.join(l,on='movieId').join(m,on='movieId'); s.write_parquet(DATA+'/w/films.parquet')
print(s.head(5)); 
for k in (20,50,100,200,500,1000): print(k,(s['n']>=k).sum())
r.write_parquet(DATA+'/w/ratings.parquet'); print(time.time()-t)
