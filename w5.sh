# w5.sh name kind hold clips mins [k=v ...]: pieces, the learned step, then its scores on the film that was held back
sleep $((RANDOM%150))
set -eo pipefail; n=$1; k=$2; h=$3; cl=$4; mi=$5; shift 5
T=1 python -c "import foll2,evalf2,prep,clips" 
python clips.py $cl h
if [ $k = x ]; then T=4 python mk444.py ${cl//,/ } 2>&1 | grep -v -i warn; fi
python prep.py $k $h d.npy 2>&1 | grep -v Svt | tail -2
T=4 python foll2.py $n $k $h data=d.npy mins=$mi "$@" 2>&1 | grep -v -i warn | awk 'NR<3||NR%8==0' ; rm -f d.npy d_t.npy d_r.npy
python evalf2.py out/$n.pt $k $cl 2>&1 | grep -v -i warn
python - "$n" <<'P'
import sys,base64,torch,io
n=sys.argv[1]; d=torch.load(f'out/{n}.pt'); b=io.BytesIO(); torch.save(d,b); s=base64.b64encode(b.getvalue()).decode()
for i in range(0,len(s),30000): print('WEIGHTS',n,i//30000,s[i:i+30000])
P
