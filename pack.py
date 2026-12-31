# pack.py FOLDER : puts the pieces of all places into one file for each kind (FOLDER.all/) and removes the small ones when that worked
import sys,glob,os,numpy as np
from t2 import kept
D=sys.argv[1]; fs=sorted(f for f in glob.glob(D+'/*.npz') if '.tmp' not in f); A=D+'.all'; os.makedirs(A,exist_ok=True); w={k:open(f'{A}/{kept(k)}','wb') for k in 'ycYC'}; F=[]; N=[]
for f in fs:
    try: z=np.load(f); z={k:z[k] for k in z.files}
    except Exception as e: print(f,e); continue
    for k in w: w[k].write(z[k].astype(np.int16).tobytes())
    N.append(os.path.basename(f)[:-4]); F+=[int(z['f'])]*len(z['y'])
for q in w.values(): q.close()
np.save(f'{A}/f.npy',np.array(F,np.int8)); open(f'{A}/names.txt','w').write('\n'.join(N)); print(len(F),'pieces by film',np.bincount(F,minlength=8).tolist())
if 'keep' not in sys.argv: [os.remove(f) for f in fs]
