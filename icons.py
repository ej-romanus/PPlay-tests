import json,os,random
os.makedirs('svg/ic',exist_ok=True)
for p,k in (('noto',900),('fluent-emoji',900),('game-icons',250)):
    d=json.load(open(f'npm/{p}/package/icons.json')); W,H=d.get('width',16),d.get('height',16); r=random.Random(1); ks=[x for x in d['icons'] if not (p=='fluent-emoji' and 'high-contrast' in x)]; r.shuffle(ks)
    for x in ks[:k]: i=d['icons'][x]; w,h=i.get('width',W),i.get('height',H); open(f'svg/ic/{p}_{x}.svg','w').write(f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {w} {h}" width="{w}" height="{h}">{i["body"]}</svg>')
