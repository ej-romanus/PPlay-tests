import numpy as np, onnxruntime as o, sys, time, wave
P='/tmp/speech-lab/pk/x_silero_vad/silero_vad/data/silero_vad_16k_op15.onnx'
so=o.SessionOptions(); so.intra_op_num_threads=1; so.inter_op_num_threads=1
def wav(p):
    w=wave.open(p); x=np.frombuffer(w.readframes(w.getnframes()),np.int16).astype(np.float32)/32768
    return x.reshape(-1,w.getnchannels()) if w.getnchannels()>1 else x
def run(xs):
    # several signals of the same length at once
    s=o.InferenceSession(P,so); xs=np.atleast_2d(xs); n=xs.shape[1]//512; st=np.zeros((2,len(xs),128),np.float32); c=np.zeros((len(xs),64),np.float32); out=[]
    for i in range(n):
        x=xs[:,i*512:i*512+512]; p,st=s.run(None,{'input':np.concatenate([c,x],1),'state':st,'sr':np.array(16000)}); c=x[:,-64:]; out.append(p[:,0])
    return np.array(out).T
if __name__=='__main__':
    t=time.time(); x=wav(sys.argv[1]); 
    if x.ndim==2: x=x.mean(1)
    r=run(x); np.save(sys.argv[2],r[0]); print(sys.argv[1],r.shape,time.time()-t)
