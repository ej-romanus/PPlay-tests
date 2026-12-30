# w2.sh name kind hold clips mins [k=v ...]: pieces, training, then scores on the film that was held back
set -e; n=$1; k=$2; h=$3; cl=$4; mi=$5; shift 5
python prep.py $k $h d.npy 2>&1 | grep -v Svt | tail -3
T=4 python mend.py $n $k $h data=d.npy mins=$mi "$@" 2>&1 | grep -v -i warn | awk 'NR<3||NR%6==0' ; rm -f d.npy d_t.npy
python clips.py $cl $k; python evalm.py out/$n.pt $k $cl 2>&1 | grep -v -i warn; rm -f out/$n.log
python - "$n" <<'P'
import sys,base64,torch,io
n=sys.argv[1]; d=torch.load(f'out/{n}.pt'); d['w']={k:v.half() for k,v in d['w'].items()}; b=io.BytesIO(); torch.save(d,b); s=base64.b64encode(b.getvalue()).decode()
for i in range(0,len(s),30000): print('WEIGHTS',n,i//30000,s[i:i+30000])
P
