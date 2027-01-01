import sys
from data import *
import struct
R=np.random.default_rng(3); f=open('films.bin','wb'); n=0
def put(name,lev,sil50,lines):
    m=min(len(lev),len(sil50)); f.write(struct.pack('<ii',m,len(lines))); f.write(np.asarray(lev[:m],'<f4').tobytes()); f.write(np.asarray(sil50[:m],'<f4').tobytes()); f.write(np.asarray(lines,'<f8').tobytes())
at50=lambda p:np.interp((np.arange(int(len(p)*1.6))+.5)/50,(np.arange(len(p))+.5)*.032,p)
for k in range(24):
    z=np.load(f'/tmp/speech-lab/syn/{k}.npz'); put(k,z['lev'],at50(z['sil']),[tuple(l) for l in z['lines']]); n+=1
E_,D=films()
for k,l,w,q in (('tos',E_['tos'],'tos',1),('sintel',E_['sintel'],'sintel',1),('mer',E_['meridian'],'meridian',25/23.976),('merda',D['meridian'],'meridian',25/23.976)):
    put(k,levels(sil.wav('/tmp/speech-lab/films/'+w+'.voice.wav')),at50(np.load(f'/tmp/speech-lab/feat/{w}.voice.sil.npy')),[(a*q,b*q) for a,b,_ in l])
