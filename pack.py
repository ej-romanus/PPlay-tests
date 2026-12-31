# pack.py folder: puts all pieces into the files that tr8.py reads, and removes each .npz once it is in them (saves half the room)
import sys,os,glob,numpy as np
def stem(k): return k if k.islower() or sys.platform not in ('win32','darwin') else k+'_'        # Windows and the Mac take y.bin and Y.bin for one and the same file
n=sys.argv[1]; at=f'{n}.all'; os.makedirs(at,exist_ok=True); out={k:open(f'{at}/{stem(k)}.bin','wb') for k in 'ycYCMzus'}; c=0
for f in sorted(glob.glob(f'{n}/*.npz')):
    if f.endswith('.tmp.npz'): os.remove(f); continue
    try:
        with np.load(f) as q: z={k:q[k] for k in q.files}        # closed before it is removed: Windows keeps an open file
    except Exception: print('unreadable',f); os.remove(f); continue
    for k in z.keys()&out.keys(): out[k].write(z[k].astype(np.uint8 if k=='M' else np.int16).tobytes())
    c+=len(z['y']); os.remove(f)
for q in out.values(): q.close()
open(f'{at}/0','w').write(str(c)); print(n,c,'pieces')
