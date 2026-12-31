# run.sh name "from to [pop]" "arguments of tr.py": makes drawings, learns, leaves the weights in a branch of their own
set -e
set -- "$1" "$2" "$3"; d=($2); df -h . | tail -1; date
timeout ${GEN:-2700} env J=4 OOF=.4 TINT=.35 SPIKES=1 STREAKS=0 v/bin/python make.py ${d[0]} ${d[1]} d1 ${d[2]:-0} || true
pkill -f make.py || true; rm -f d1/*.tmp.npz; ls d1 | wc -l; du -sh d1; date
put(){ rm -rf /tmp/o; mkdir /tmp/o; cp n/$1.pt out.txt /tmp/o/; (cd /tmp/o; git init -q; git add .; git -c user.name=lab -c user.email=lab@users.noreply.github.com commit -qm "$1"; git push -qf "https://x-access-token:$TOK@github.com/$GITHUB_REPOSITORY" HEAD:refs/heads/anime-r-$1); }
(T=4 v/bin/python tr.py $1 data=d1 $3 2>&1 | tee out.txt) &
P=$!; while kill -0 $P 2>/dev/null; do sleep 900 & wait -n $! $P || true; test -f n/$1.pt && put $1 || true; done; put $1; tail -3 out.txt
