# w6.sh data mins: only the share of light's finest detail is learned, each film held back once, then scored on it. MPS=1 is up to the caller.
d=${1:-d.npy}; mi=${2:-6}
for p in sparks:spa1,spa2,spa3 meridian:mer1,mer2,mer3 sol_levante:lev1,lev2,lev3 nocturne:noc1,noc2,noc3 cosmos:cos1,cos2; do
  h=${p%%:*}; cl=${p#*:}; n=t_h_${h:0:3}
  T=4 python foll3.py $n h $h data=$d mins=$mi 2>&1 | grep -v -i warn | awk 'NR<3||NR%8==0'
  python evalf3.py out/$n.pt h $cl 16,20,24 2>&1 | grep -v -i warn
done
