# pack.py <net.pkl> App/Player/Tracks/Lines.bin: the numbers as App/Player/Tracks/LineNet.swift reads them.
import pickle,sys
import numpy as np
P=pickle.load(open(sys.argv[1],'rb'))
with open(sys.argv[2],'wb') as f:
    f.write(b'LNN1')
    for k in ('a','ab','b','bb','c','cb','n'): f.write(np.asarray(P[k],'<f4').tobytes())
