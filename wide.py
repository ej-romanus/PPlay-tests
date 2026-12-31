# wide.py NAME NEW f n : the same network with f filters instead of its own and n more layers. New filters begin with nothing going out of them, new layers hand on what they get, so it begins exactly as good as NAME
import sys,torch,t2,os; H=os.path.dirname(os.path.abspath(__file__)); t2.ZERO=True
d=torch.load(f'{H}/n/{sys.argv[1]}.pt',map_location='cpu'); o=dict(d['o']); w=d['w']; F_=int(sys.argv[3]); n=int(sys.argv[4]); f=int(o['f']); l=int(o.get('l',8)); g=torch.Generator().manual_seed(1)
def grow(v,b,i,k):        # v [out in 3 3]; i, k: whether what comes in and goes out gets wider
    a,c=v.shape[:2]; V=torch.zeros(F_ if k else a,F_ if i else c,3,3); V[:a,:c]=v
    if k: V[a:]=torch.randn(V[a:].shape,generator=g)*(2/(9*V.shape[1]))**.5*.5
    B=torch.zeros(V.shape[0]); B[:a]=b; return V,B
W={}; W['head.w'],W['head.b']=grow(w['head.w'],w['head.b'],False,True); W['tail.w'],W['tail.b']=grow(w['tail.w'],w['tail.b'],True,False)
order=[('old',i) for i in range(l)]
for k in range(n): order.insert(1+round((k+1)*(l-1)/(n+1))+k,('new',k))
for j,(a,i) in enumerate(order):
    if a=='old': v,b=grow(w[f'body.{i}.w'],w[f'body.{i}.b'],True,True); v[:f,f:]=0
    else: v=torch.randn(F_,F_,3,3,generator=g)*.0015; v[:f,f:]=0; v[range(F_),range(F_),1,1]+=1; b=torch.zeros(F_)
    W[f'body.{j}.w'],W[f'body.{j}.b']=v,b
o.update(l=l+n,f=F_); m=t2.make(o); m.load_state_dict(W); torch.save(dict(o=o,t=d.get('t'),w=W),f'{H}/n/{sys.argv[2]}.pt')
a=t2.make(d['o']); a.load_state_dict(w); y,c=torch.rand(1,1,64,64),torch.rand(1,2,32,32)-.5
with torch.no_grad(): print('largest difference',float((a(y,c)[0]-m(y,c)[0]).abs().max()),'work',t2.work(a),t2.work(m))
