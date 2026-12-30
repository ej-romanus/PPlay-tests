# mk444.py clip: an ordinary film with all its colour, made from the HDR master (nothing open has one): BT.709, a soft shoulder, and the 4:2:0 a disc would hold
import sys; from j import *
M=torch.tensor([[1.6605,-.5876,-.0728],[-.1246,1.1329,-.0083],[-.0182,-.1006,1.1187]])
for n in sys.argv[1:]:
    a=np.load(R+f'm/{n}_h.npy',mmap_mode='r'); o=np.lib.format.open_memmap(R+f'm/{n}x_s.npy','w+',np.uint16,(N,H*3//2,W)); t=np.lib.format.open_memmap(R+f'm/{n}x_t.npy','w+',np.uint16,(N,H,W,3))
    med=float(np.median(unpq(torch.from_numpy(a[24,::8,::8].astype(np.float32))/65535).amax(-1))); g=.09/max(med,1.)
    if n.startswith('lev'): g=.18/max(med,1.)
    for i in range(N):
        l=unpq(torch.from_numpy(a[i].astype(np.float32))/65535)@M.T*g; l=l.clamp(min=0); m=l.amax(-1,keepdim=True); l=l*(torch.where(m>.5,.5+.5*(1-torch.exp(-(m-.5)/.5)),m)/m.clamp(min=1e-6)); v=l.clamp(0,1)**.5
        t[i]=(v*65535).round().numpy().astype(np.uint16); kr,kb=KR['s']; y=kr*v[...,0]+(1-kr-kb)*v[...,1]+kb*v[...,2]; c=torch.stack([(v[...,2]-y)/(2*(1-kb)),(v[...,0]-y)/(2*(1-kr))])[:,None]
        c=F.conv2d(F.pad(c,(3,3,0,0),mode='replicate'),(torch.tensor([-1,0,9,16,9,0,-1.])/32)[None,None,None],stride=(1,2)); c=(c[:,:,::2]+c[:,:,1::2])/2
        o[i,:H]=torch.round(y*876+64).numpy(); o[i,H:]=torch.round(c*896+512).clamp(4,1019).numpy().reshape(H//2,W)
    print(n,med,g,float(np.mean(o[24,:H])),flush=True)
