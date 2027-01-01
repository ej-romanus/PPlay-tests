import struct,re,sys
def vtt(p):
    t=open(p,encoding='utf-8-sig').read(); o=[]
    for m in re.finditer(r'(?:(\d+):)?(\d\d):(\d\d)[.,](\d{3})\s*-->\s*(?:(\d+):)?(\d\d):(\d\d)[.,](\d{3})[^\n]*\n(.*?)(?:\n\s*\n|\Z)',t,re.S):
        g=[int(x or 0) for x in m.groups()[:8]]
        o.append((g[0]*3600+g[1]*60+g[2]+g[3]/1000,g[4]*3600+g[5]*60+g[6]+g[7]/1000,m.group(9).replace('\n',' ')))
    return o
def boxes(b,a=0,e=None):
    e=len(b) if e is None else e
    while a+8<=e:
        n,k=struct.unpack('>I4s',b[a:a+8]); h=8
        if n==1: n=struct.unpack('>Q',b[a+8:a+16])[0]; h=16
        if n<8: break
        yield k,a+h,a+n; a+=n
def find(b,path,a=0,e=None):
    for k,s,t in boxes(b,a,e):
        if k==path[0]:
            if len(path)==1: yield s,t
            else: yield from find(b,path[1:],s,t)
def wvtt(p):
    b=open(p,'rb').read(); s,_=next(find(b,[b'moov',b'trak',b'mdia',b'mdhd'])); scale=struct.unpack('>I',b[s+12:s+16] if b[s]==0 else b[s+20:s+24])[0]
    o=[]; tops=list(boxes(b)); 
    dd=0
    for x in find(b,[b'moov',b'mvex',b'trex']): dd=struct.unpack('>I',b[x[0]+12:x[0]+16])[0]
    for i,(k,s,e) in enumerate(tops):
        if k!=b'moof': continue
        ms,me=next((s2,e2) for k2,s2,e2 in tops[i+1:] if k2==b'mdat')
        ts,te=next(find(b,[b'traf',b'tfdt'],s,e)); t=struct.unpack('>Q',b[ts+4:ts+12])[0] if b[ts] else struct.unpack('>I',b[ts+4:ts+8])[0]
        hs,he=next(find(b,[b'traf',b'tfhd'],s,e)); hf=struct.unpack('>I',b[hs:hs+4])[0]&0xffffff; q=hs+8+(8 if hf&1 else 0)+(4 if hf&2 else 0); d0=struct.unpack('>I',b[q:q+4])[0] if hf&8 else dd
        q2=q+(4 if hf&8 else 0); z0=struct.unpack('>I',b[q2:q2+4])[0] if hf&16 else 0
        rs,re_=next(find(b,[b'traf',b'trun'],s,e)); f,n=struct.unpack('>II',b[rs:rs+8]); f&=0xffffff; q=rs+8+(4 if f&1 else 0)+(4 if f&4 else 0); pos=ms
        for _ in range(n):
            d,z=d0,z0
            if f&0x100: d=struct.unpack('>I',b[q:q+4])[0]; q+=4
            if f&0x200: z=struct.unpack('>I',b[q:q+4])[0]; q+=4
            if f&0x400: q+=4
            if f&0x800: q+=4
            txt=[b[a:c].decode('utf8','replace') for a,c in find(b,[b'vttc',b'payl'],pos,pos+z)]
            if txt: 
                x=' '.join(txt).replace('\n',' ')
                if o and o[-1][2]==x and abs(o[-1][1]-t/scale)<.01: o[-1]=(o[-1][0],(t+d)/scale,x)
                else: o.append((t/scale,(t+d)/scale,x))
            t+=d; pos+=z
    return o
def stl(p):
    b=open(p,'rb').read(); fps=int(b[6:8]); tcp=b[256:264].decode(); o=[]
    off=int(tcp[:2])*3600+int(tcp[2:4])*60+int(tcp[4:6])+int(tcp[6:8])/fps
    for a in range(1024,len(b),128):
        r=b[a:a+128]; tc=lambda q:q[0]*3600+q[1]*60+q[2]+q[3]/fps
        txt=''.join(chr(c) if 32<=c<127 else ' ' for c in r[16:]).strip()
        if r[3] in(255,1): o.append((tc(r[5:9])-off,tc(r[9:13])-off,re.sub(' +',' ',txt)))
    return o,fps,tcp
def srt(p): return vtt(p)
if __name__=='__main__':
    F='/tmp/speech-lab/films/'
    for n,l in [('tos',wvtt(F+'tos.t.mp4')),('angel',wvtt(F+'angel.t.en.mp4')),('sintel',vtt(F+'sintel.eng.vtt')),('sintel ja',vtt(F+'sintel.ja.vtt'))]: print(n,len(l),l[:3],l[-1])
    for x in('en_CC','sv_SUBS','da_SUBS'):
        l,f,t=stl(F+f'meridian.{x}.stl'); print(x,f,t,len(l),l[:6],l[-2:])
