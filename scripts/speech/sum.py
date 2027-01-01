import numpy as np,glob
r=np.array([l.split()[1:] for f in glob.glob('r*.txt') for l in open(f) if l[0]=='R'],float); o=np.array([l.split()[1:] for f in glob.glob('o*.txt') for l in open(f) if l[0]=='O'],float)
for nm,s in (('made',r[:,0]<24),('real',r[:,0]>=24)):
  for t in (60,90,120,180,300,600):
    for q,qs in (('rate 1',r[:,2]==0),('others',r[:,2]>0)):
      x=r[s&qs&(r[:,1]==t)]
      if len(x): print(nm,t,q,'n',len(x),' '.join(f'>{c}: right {np.mean((x[:,3]>c)&(x[:,4]<.4)):.2f} wrong {np.sum((x[:,3]>c)&(x[:,4]>=.4))}' for c in (.95,.99)), 'median off %.3f'%np.median(x[x[:,3]>.95][:,4]) if (x[:,3]>.95).any() else '')
print('others files',len(o),'over .95',(o[:,3]>.95).sum(),'over .99',(o[:,3]>.99).sum(),'over .5',(o[:,3]>.5).sum())
print(r[(r[:,3]>.95)&(r[:,4]>=.4)]); print(o[o[:,3]>.9])
