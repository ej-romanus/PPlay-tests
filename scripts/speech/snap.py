from hmm import *
def gains(p):
    n=len(p); c=np.concatenate([[0],np.cumsum(p)]); g=np.full(n,-9.)
    t=np.arange(6,n-13); g[t]=(c[t+13]-c[t])/13-(c[t]-c[t-6])/6; return g
def snap(g,starts,off,reach=1.,least=.6,cost=.6):
    o=[]; j=np.arange(-int(reach*25),int(reach*25)+1)
    for a in starts:
        i=int(round((a+off)*25)); u=np.clip(i+j,0,len(g)-1); s=g[u]-abs(j)/25/reach*cost; b=s.argmax(); o.append(j[b]/25 if g[u][b]>least else None)
    return o
if __name__=='__main__':
    D=reals()
    for k,off in (('meridian',-.04),('meridian-da',.48),('tos',.28),('sintel',-.44)):
        x,l=D[k]; g=gains(x[:,0]); s=snap(g,[a for a,b in l],off); q=np.array([v for v in s if v is not None]); print(k,len(l),'no beginning found',sum(v is None for v in s),'moves: median %.2f, half within %.2f, nine of ten within %.2f'%(np.median(q),np.median(abs(q)),np.quantile(abs(q),.9)), 'over .5:',[(round(a+off,1),v) for (a,b),v in zip(l,s) if v and abs(v)>.5][:12])
    en=np.array([a for a,b in D['meridian'][1]]); x,l=D['meridian-da']; g=gains(x[:,0]); se=snap(g,en,-.04); en2=en-.04+np.array([v or 0 for v in se])
    a=np.array([a for a,b in l]); s=snap(g,a,.48); a2=a+.48+np.array([v or 0 for v in s])
    near=lambda u,v:np.array([abs(v-q).min() for q in u])
    for nm,u,v in (('da as it is, best shift, to en',a+.48,en-.04),('da placed, to en',a2,en-.04),('da placed to en placed',a2,en2),('sound: da to en before',a+.48,en-.04)):
        d=near(u,v); print(nm,'median %.2f, within .2: %.2f, within .5: %.2f'%(np.median(d),(d<.2).mean(),(d<.5).mean()))
