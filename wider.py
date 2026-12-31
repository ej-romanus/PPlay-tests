# wider.py NAME NEW n : the same network with n more layers in its body. Each new layer hands on what it gets (after a ReLU nothing is below zero, so that changes nothing), then it can learn
import sys,torch,t2,os; H=os.path.dirname(os.path.abspath(__file__)); t2.ZERO=True
d=torch.load(f'{H}/n/{sys.argv[1]}.pt',map_location='cpu'); o=dict(d['o']); l=int(o.get('l',8)); n=int(sys.argv[3]); w=d['w']; f=w['head.w'].shape[0]; g=torch.Generator().manual_seed(1)
order=[('old',i) for i in range(l)]
for k in range(n): order.insert(1+round((k+1)*(l-1)/(n+1))+k,('new',k))       # never after the last one, which has no ReLU
W={k:v for k,v in w.items() if not k.startswith('body.')}
for j,(a,i) in enumerate(order):
    if a=='old':
        for k,v in w.items():
            if k.startswith(f'body.{i}.'): W[f'body.{j}.'+k.split('.',2)[2]]=v.clone()
    else:
        e=torch.zeros(f,f,3,3); e[range(f),range(f),1,1]=1; W[f'body.{j}.w']=e+torch.randn(e.shape,generator=g)*.0015; W[f'body.{j}.b']=torch.zeros(f)
o['l']=l+n; m=t2.make(o); m.load_state_dict(W); torch.save(dict(o=o,t=d.get('t'),w=W),f'{H}/n/{sys.argv[2]}.pt')
a=t2.make(d['o']); a.load_state_dict(w); y,c=torch.rand(1,1,64,64),torch.rand(1,2,32,32)-.5
with torch.no_grad(): print(order,'largest difference',float((a(y,c)[0]-m(y,c)[0]).abs().max()),'work',t2.work(a),t2.work(m))
