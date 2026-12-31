set -e
sudo apt-get update -qq; sudo apt-get install -y -qq ffmpeg libegl1 libgles2 fonts-dejavu fonts-liberation fonts-freefont-ttf >/dev/null
python3 -m venv v; v/bin/pip install -q torch --index-url https://download.pytorch.org/whl/cpu; v/bin/pip install -q skia-python scipy numpy opencv-python-headless
mkdir -p npm; cd npm
get(){ mkdir -p $2; curl -sf https://registry.npmjs.org/$1/-/$(basename $1)-$3.tgz | tar xz -C $2; }
for p in lorelei adventurer notionists open-peeps micah croodles big-smile personas toon-head core; do get @dicebear/$p $p 9.4.3; done
get @iconify-json/noto noto 1.2.10; get @iconify-json/fluent-emoji fluent-emoji 1.2.7; get @iconify-json/game-icons game-icons 1.2.4
mkdir -p node_modules/@dicebear; ln -sfn ../../core/package node_modules/@dicebear/core; cp ../av.mjs .; node av.mjs; cd ..; v/bin/python icons.py
ls svg/av | wc -l; ls svg/ic | wc -l; nproc; grep -m1 "model name" /proc/cpuinfo; grep -c amx_bf16 /proc/cpuinfo || true
