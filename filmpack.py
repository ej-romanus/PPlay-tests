# filmpack.py FOLDER : part*.npz with y and c only (pieces of films without answers) into FOLDER.all, as tr14.py reads them
import sys,os,glob,numpy as np
n=sys.argv[1].rstrip('/\\'); at=n+'.all'; os.makedirs(at,exist_ok=True); c=0
with open(f'{at}/y.bin','wb') as a, open(f'{at}/c.bin','wb') as b:
    for f in sorted(glob.glob(f'{n}/part*.npz')): z=np.load(f); a.write(z['y'].astype(np.int16).tobytes()); b.write(z['c'].astype(np.int16).tobytes()); c+=len(z['y']); print(f,len(z['y']))
open(f'{at}/0','w').write(str(c)); print(n,c,'pieces')
