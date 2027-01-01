# kernels.py : the losses of step.py, and how they pull at the picture, as a few kernels of our own. Each reads what lies around a dot once and does all sums there, instead of hundreds of small operations that carry every map from the card's memory and back.
# Compiled when it starts, by the compiler that comes with torch (torch 2.8 or newer). step.py compares them with its own slow way on the first pieces, and does without them if they differ. t/host.py compiles the same text for the processor, to test it.
import struct,torch,tr15 as V
SRC=r'''
#ifdef HOST
 #define K(name,...) void name(int B,__VA_ARGS__)
 #define EACH for(int t=0;t<256;t++)
 #define SYNC
 #define SHARED static
 #define ADD(p,v) *(p)+=(v)
#else
 #define K(name,...) __global__ void name(__VA_ARGS__)
 #define B ((int)blockIdx.x)
 #define EACH for(int t=threadIdx.x,go=1;go;go=0)
 #define SYNC __syncthreads();
 #define SHARED __shared__
 #define ADD(p,v) atomicAdd(p,v)
 #define REAL float
 #define fn __device__ __forceinline__
#endif
typedef REAL R; typedef const REAL* In; typedef REAL* Out; typedef const int* Ints; typedef const unsigned char* Bytes;
fn int cl(int i,int n){return i<0?0:i>=n?n-1:i;}
fn R mx(R a,R b){return a>b?a:b;}
fn R mn(R a,R b){return a<b?a:b;}
fn R up(R a){return a>0?a:(R)0;}
fn R sg(R a){return (R)((a>0)-(a<0));}
fn R rt(R a){
#ifdef HOST
 return std::sqrt(a);
#else
 return sqrtf(a);
#endif
}
fn R len(R a){return rt(a*a+(R)1e-6);}
/* a dot of a pile of n pictures, W wide and high */
#define DOT(n,W) int I=B*256+t; if(I>=(n)*(W)*(W)) continue; int x=I%(W),y=I/(W)%(W),p=I/((W)*(W)); int P=p*(W)*(W); (void)x;(void)y;(void)p;(void)P;
/* how far a dot is from the mean of the 3 x 3 around it: grain */
K(grain,In Y,Out G,int n,int W){ EACH{ DOT(n,W) R s=0; int c=0; for(int j=y-1;j<=y+1;j++) for(int i=x-1;i<=x+1;i++) if(i>=0&&j>=0&&i<W&&j<W){s+=Y[P+j*W+i];c++;} s=Y[I]-s/c; G[I]=s<0?-s:s; } }
/* the middle one of all numbers of a picture (none below 0), exactly: counted by their upper bits, then the next, then the last. One block a picture */
K(middle,const float* G,float* o,int n,int W){
 SHARED int h[2048]; SHARED int key,rank; if(B>=n) return; const float* g=G+B*W*W;
 EACH{ if(!t){key=0;rank=(W*W-1)/2;} } SYNC
 for(int l=0;l<3;l++){ int sh=l==0?19:l==1?8:0, w=l==2?256:2048;
  EACH{ for(int i=t;i<2048;i+=256) h[i]=0; } SYNC
  EACH{ for(int i=t;i<W*W;i+=256){ union{float f;int i;}u; u.f=g[i]; u.i&=0x7fffffff; if(l&&(u.i>>(l==1?19:8))!=key) continue; int k=l?(u.i>>sh)&(w-1):u.i>>sh; if(k>2047)k=2047; ADD(&h[k],1); } } SYNC
  EACH{ if(!t){ int k=0,r=rank; while(k<w-1&&r>=h[k]) r-=h[k++]; rank=r; key=l?key*w+k:k; } } SYNC }
 EACH{ if(!t){ union{float f;int i;}u; u.i=key; o[B]=u.f; } } }
/* tr15's bolder without `dark`: a little steeper, at real edges only */
K(bold,In Y,In N,Out O,In w,int n,int W,float crisp){ EACH{ DOT(n,W) R a=Y[I],hi=a,lo=a,h5=a,l5=a,g=0,m=N[p];
 for(int j=-2;j<=2;j++) for(int i=-2;i<=2;i++){ R v=Y[P+cl(y+j,W)*W+cl(x+i,W)]; g+=w[j+2]*w[i+2]*v; h5=mx(h5,v); l5=mn(l5,v); if(j>-2&&j<2&&i>-2&&i<2){hi=mx(hi,v);lo=mn(lo,v);} }
 R u=mn(mx((h5-l5-mn((R).015+11*m,(R).2))/((R).03+4*m),0),1); O[I]=mn(mx(a+crisp*u*(a-g),lo),hi); } }
/* blur by 5 x 5, and the way back (which number went where, for the gradient; the outermost dots stood for those beyond the edge too) */
K(blur5,In X,Out O,In w,int n,int W){ EACH{ DOT(n,W) R g=0; for(int j=-2;j<=2;j++) for(int i=-2;i<=2;i++) g+=w[j+2]*w[i+2]*X[P+cl(y+j,W)*W+cl(x+i,W)]; O[I]=g; } }
fn R share(In w,int r,int to,int from,int W){ R s=0; if(to>0&&to<W-1){int k=to-from; return k<-r||k>r?(R)0:w[k+r];} for(int k=-r;k<=r;k++) if(cl(from+k,W)==to) s+=w[k+r]; return s; }
K(back5,In X,Out O,In w,int n,int W){ EACH{ DOT(n,W) R a[5],g=0; for(int i=-2;i<=2;i++) a[i+2]=x+i<0||x+i>=W?(R)0:share(w,2,x,x+i,W);
 for(int j=y-2;j<=y+2;j++) if(j>=0&&j<W){ R b=share(w,2,y,j,W); for(int i=-2;i<=2;i++) if(a[i+2]!=0) g+=b*a[i+2]*X[P+j*W+x+i]; } O[I]+=g; } }
/* wide blurs, along (d=1) or down (d=W). w: a row of 25 for each kind, r: how far each reaches, kind: which one a picture gets. X2: taken off X first */
K(blur,In X,In X2,Out O,In w,Ints r,Ints kind,int two,int along,int n,int W){ EACH{ DOT(n,W) int c=kind[p],q=r[c],z=along?x:y,d=along?1:W,s=I-z*d; R g=0; In v=w+25*c;
 for(int k=-q;k<=q;k++){ int i=s+cl(z+k,W)*d; g+=v[k+q]*(two?X[i]-X2[i]:X[i]); } O[I]=g; } }
/* and back. soft: X is the blurred difference, of which only what is above .004 counts, by f; add: on top of what is in O */
K(back,In X,Out O,In w,int r,int soft,int add,int along,int n,int W,float f){ EACH{ DOT(n,W) int z=along?x:y,d=along?1:W,s=I-z*d; R g=0;
 for(int k=z-r;k<=z+r;k++) if(k>=0&&k<W){ R v=X[s+k*d]; if(soft) v=v>(R).004?(R)f:v<(R)-.004?-(R)f:(R)0; if(v!=0) g+=v*share(w,r,z,k,W); } if(add) O[I]+=g; else O[I]=g; } }
/* largest of A and smallest of Z in a row of k dots */
K(ext,In A,In Z,Out a,Out z,Ints k,int along,int n,int W){ EACH{ DOT(n,W) int q=k[p]/2,c=along?x:y,d=along?1:W,s=I-c*d; R h=A[I],l=Z[I]; for(int i=c-q;i<=c+q;i++) if(i>=0&&i<W){ h=mx(h,A[s+i*d]); l=mn(l,Z[s+i*d]); } a[I]=h; z[I]=l; } }
/* the same, but keeps where they lie in X, so that the gradient finds its way. first: A and Z are not there yet */
K(place,In X,Ints A,Ints Z,int* a,int* z,int first,int swap,int k,int along,int n,int W){ EACH{ DOT(n,W) int q=k/2,c=along?x:y,d=along?1:W,s=I-c*d,h=-1,l=-1; R H=0,L=0;
 for(int i=c-q;i<=c+q;i++) if(i>=0&&i<W){ int j=s+i*d,u=first?j:swap?Z[j]:A[j],v=first?j:swap?A[j]:Z[j]; R e=X[u],f=X[v]; if(h<0||e>H){H=e;h=u;} if(l<0||f<L){L=f;l=v;} } a[I]=h; z[I]=l; } }
/* tr15's ends: where brightness changes in every direction */
K(endh,In g,Out o,In w,int n,int W){ EACH{ DOT(n,W) R a=0,b=0,c=0; for(int k=-5;k<=5;k++){ int i=cl(x+k,W); R u=i>0&&i<W-1?(g[P+y*W+i+1]-g[P+y*W+i-1])/2:(R)0,v=y>0&&y<W-1?(g[P+y*W+W+i]-g[P+y*W-W+i])/2:(R)0; a+=w[k+5]*u*u; b+=w[k+5]*v*v; c+=w[k+5]*u*v; } int N=n*W*W; o[I]=a; o[N+I]=b; o[2*N+I]=c; } }
K(endv,In o,In N,Out e,In w,int n,int W){ EACH{ DOT(n,W) R a=0,b=0,c=0; int M=n*W*W; for(int k=-5;k<=5;k++){ int i=P+cl(y+k,W)*W+x; a+=w[k+5]*o[i]; b+=w[k+5]*o[M+i]; c+=w[k+5]*o[2*M+i]; } R h=(a-b)/2; R u=up(rt(up((a+b)/2-rt(h*h+c*c+(R)1e-12)))-(R).008-(R)1.5*N[p]); e[I]=u/(u+(R).03); } }
K(max5,In X,Out O,int n,int W){ EACH{ DOT(n,W) R h=X[I]; for(int j=y-2;j<=y+2;j++) for(int i=x-2;i<=x+2;i++) if(i>=0&&j>=0&&i<W&&j<W) h=mx(h,X[P+j*W+i]); O[I]=h; } }
/* how much each dot counts: more where something is drawn. sum: all of them with the ends' share (tw, only the first nd pictures have it) */
K(box,In Y,Out S,int n,int W){ EACH{ DOT(n,W) R s=0; for(int i=x-4;i<=x+4;i++) if(i>=0&&i<W) s+=Y[P+y*W+i]; S[I]=s; } }
K(off,In Y,In S,Out O,int n,int W){ EACH{ DOT(n,W) R s=0; int c=0; for(int j=y-4;j<=y+4;j++) if(j>=0&&j<W){s+=S[P+j*W+x];c++;} int a=x<4?x:4,b=W-1-x<4?W-1-x:4; s=Y[I]-s/(c*(a+b+1)); O[I]=s<0?-s:s; } }
K(count,In D,In tw,Out o,Out sum,int nd,int n,int W,float line,float faint,float tip){ SHARED R s[256];
 EACH{ s[t]=0; DOT(n,W) R r=0; for(int j=y-2;j<=y+2;j++) for(int i=x-2;i<=x+2;i++) if(i>=0&&j>=0&&i<W&&j<W) r+=D[P+j*W+i]; r/=25; r=1+line*(r/(r+faint)); o[I]=r; s[t]=p<nd?r*(1+tip*tw[I]):r; } SYNC
 EACH{ if(!t){ R a=0; for(int i=0;i<256;i++) a+=s[i]; ADD(sum,a); } } }
/* bit 1: a flat colour, nothing of the drawing near (g: the largest grain around); bit 2: a wide soft slope, where an edge isn't pushed */
K(marks,In g,In a,In z,In N,unsigned char* o,int nd,int n,int W){ EACH{ DOT(n,W) o[I]=(p<nd&&g[I]<(R).0012?1:0)|(a[I]-z[I]<(N[p]<(R).005?10*N[p]:(R).05)&&N[p]>(R).0006?2:0); } }
/* how far a thin dark line (c - X) or a bright gap (X - o) may stand out: the largest near by, times f, and a little */
K(hath,In X,In o,In c,Out a,Out b,Ints k,int n,int W){ EACH{ DOT(n,W) int q=k[p]/2; R h=c[I]-X[I],l=X[I]-o[I]; for(int i=x-q;i<=x+q;i++) if(i>=0&&i<W){ int j=P+y*W+i; h=mx(h,c[j]-X[j]); l=mx(l,X[j]-o[j]); } a[I]=h; b[I]=l; } }
K(hatv,In a,In b,Out A,Out Z,Ints k,In f,In more,int n,int W){ EACH{ DOT(n,W) int q=k[p]/2; R h=a[I],l=b[I]; for(int i=y-q;i<=y+q;i++) if(i>=0&&i<W){ h=mx(h,a[P+i*W+x]); l=mx(l,b[P+i*W+x]); } A[I]=h*f[p]+more[p]; Z[I]=l*f[p]+more[p]; } }
/* thin lines and narrow gaps of the answer that the network's picture X lacks. yo, yc: the answer opened and closed */
K(thin,In X,Ints jo,Ints jc,In Y,In yo,In yc,In N,Out G,int n,int W,float f){ EACH{ DOT(n,W) R lo=(R).02+6*N[p],h=yc[I]-Y[I],g=0; if(h>lo&&h-(X[jc[I]]-X[I])-(R).005>0){ R w=f/(h+(R).06); ADD(&G[jc[I]],-w); g+=w; } h=Y[I]-yo[I]; if(h>lo&&h-(X[I]-X[jo[I]])-(R).005>0){ R w=f/(h+(R).06); ADD(&G[jo[I]],w); g-=w; } if(g!=0) ADD(&G[I],g); } }
/* lines and gaps that stand out more than they may; above .15 a fifth of the push stays */
K(made,In X,Ints jo,Ints jc,In A,In Z,Out G,int n,int W,float f){ EACH{ DOT(n,W) R g=0,e=X[jc[I]]-X[I]-A[I]; if(e>0){ R w=e>(R).15?f*(1-(R).8):(R)f; ADD(&G[jc[I]],w); g-=w; } e=X[I]-X[jo[I]]-Z[I]; if(e>0){ R w=e>(R).15?f*(1-(R).8):(R)f; ADD(&G[jo[I]],-w); g+=w; } if(g!=0) ADD(&G[I],g); } }
/* the mean difference in squares of 8 x 8 */
K(low,In L,In Y,In M,Out o,int nd,int n,int W){ int V=W/8; EACH{ int I=B*256+t; if(I>=n*V*V) continue; int x=I%V,y=I/V%V,p=I/(V*V); R s=0; for(int j=0;j<8;j++) for(int i=0;i<8;i++){ int q=(p*W+y*8+j)*W+x*8+i; s+=(L[q]-Y[q])*(p<nd?(R)1:M[q-nd*W*W]); } o[I]=s/64; } }
/* one difference D between two dots next to each other (e: the same in the answer): pull (w), too little steepness (m), noise (q). Gives the slope, adds the first part to s */
fn R pull(R D,R e,R w,R m,R q,R *s){ R l=len(D),g=w*D/l+q*sg(D); *s+=w*(l-(R)1e-3); if((e<0?-e:e)>(R).02&&-D*sg(e)-(R).004>0) g-=m*sg(e); return g; }
/* everything about brightness that looks at dots near by. c: b of the batch and the strengths */
K(light,In L,In Y,In M,In w,In tw,Bytes mk,In v8,Out G,Out sum,In c,int nd,int n,int W){ SHARED R s1[256]; SHARED R s2[256];
 EACH{ s1[t]=s2[t]=0; DOT(n,W) int dr=p<nd,O=nd*W*W; R wr=dr?(R)1:c[1],a=c[0],b=c[2],tip=c[3];
  #define D_(i) ((L[i]-Y[i])*(dr?(R)1:M[(i)-O]))
  #define T_(i) (dr?1+tip*tw[i]:(R)1)
  #define W_(i) (w[i]*T_(i)*a)
  #define M_(i) (mk[i]&2?(R)0:wr*T_(i))
  R d=D_(I),g=0,n1=b*W*(W-1),n2=b*W*(W-2),wi=W_(I),mi=M_(I),qi=mk[I]&1?c[8]/n1:(R)0,gr=c[4]*wr/n1,st=c[5]/n1,s=0,no=0;
  if(x>1&&y>1&&x<W-2&&y<W-2){ R l=len(d),f=wi*wr/(b*(W-4)*(W-4)); g+=f*d/l; s1[t]=f*(l-(R)1e-3); }
  for(int k=0;k<2;k++){ int z=k?y:x,o=k?W:1;
   if(z>0) g+=pull(d-D_(I-o),Y[I]-Y[I-o],gr*wi,st*M_(I-o),qi,&s);
   if(z<W-1) g-=pull(D_(I+o)-d,Y[I+o]-Y[I],gr*W_(I+o),st*mi,mk[I+o]&1?c[8]/n1:(R)0,&no);
   if(z>1) g+=pull(d-D_(I-2*o),Y[I]-Y[I-2*o],0,(R).5*c[5]/n2*M_(I-2*o),0,&no);
   if(z<W-2) g-=pull(D_(I+2*o)-d,Y[I+2*o]-Y[I],0,(R).5*c[5]/n2*mi,0,&no); }
  s2[t]=s; int V=W/8; g+=2*c[6]*v8[(p*V+y/8)*V+x/8]/(b*V*V*64);
  if(c[7]>0){ R hi=Y[I],lo=hi,l=Y[I]+d; for(int j=y-2;j<=y+2;j++) for(int i=x-2;i<=x+2;i++) if(i>=0&&j>=0&&i<W&&j<W){ R v=Y[P+j*W+i]; hi=mx(hi,v); lo=mn(lo,v); } g+=c[7]*wi/(b*W*W)*((l-hi-(R).002>0)-(lo-l-(R).002>0)); }
  int e=(x<4)+(y<4)+(x>=W-4)+(y>=W-4); if(e) g+=c[9]*e*d/len(d)/(b*16*W);
  G[I]=g*(dr?(R)1:M[I-O]); } SYNC
 EACH{ if(!t){ R a=0,b=0; for(int i=0;i<256;i++){a+=s1[i];b+=s2[i];} ADD(&sum[0],a); ADD(&sum[1],b); } } }
/* colour, two maps a picture, h wide. A picture's half of M: the mean of four */
fn R half(In M,int p,int y,int x,int W){ int i=(p*W+2*y)*W+2*x; return (M[i]+M[i+1]+M[i+W]+M[i+W+1])/4; }
#define KD(p,k,y,x) ((X[((p)*2+(k))*h*h+(y)*h+(x)]-C[((p)*2+(k))*h*h+(y)*h+(x)])*((p)<nd?(R)1:half(M,(p)-nd,y,x,2*h)))
K(lowk,In X,In C,In M,Out o,int nd,int n,int h){ int V=(h-2)/8; EACH{ int I=B*256+t; if(I>=n*2*V*V) continue; int x=I%V,y=I/V%V,k=I/(V*V)%2,p=I/(2*V*V); R s=0; for(int j=0;j<8;j++) for(int i=0;i<8;i++) s+=KD(p,k,1+y*8+j,1+x*8+i); o[I]=s/64; } }
K(tint,In X,In C,In M,Bytes mk,In v8,Out G,Out sum,In c,int nd,int n,int h){ SHARED R s1[256]; int V=(h-2)/8,W=2*h;
 EACH{ s1[t]=0; int I=B*256+t; if(I>=n*2*h*h) continue; int x=I%h,y=I/h%h,k=I/(h*h)%2,p=I/(2*h*h); R b=c[0],wr=p<nd?(R)1:c[1],d=KD(p,k,y,x),g=0,n1=2*b*h*(h-1),f=c[3]*wr/n1;
  if(x>0&&y>0&&x<h-1&&y<h-1){ R l=len(d),a=wr/(2*b*(h-2)*(h-2)); g+=c[2]*a*d/l; s1[t]=a*(l-(R)1e-3); int i=(x-1)/8,j=(y-1)/8; if(i<V&&j<V){ R v=v8[((p*2+k)*V+j)*V+i]; g+=c[2]*(c[4]*2*v+c[5]*sg(v))/(2*b*V*V*64); } }
  for(int q=0;q<4;q++){ int o=q<2?1:h,z=q<2?x:y,r=q&1; if(r?z>=h-1:z<1) continue; int J=r?I+o:I-o; int x2=q<2?(r?x+1:x-1):x,y2=q<2?y:(r?y+1:y-1); R e=KD(p,k,y2,x2),D=r?e-d:d-e,E=r?C[J]-C[I]:C[I]-C[J],a=f*D/len(D); if((E<0?-E:E)>(R).015&&-D*sg(E)-(R).003>0) a-=f*sg(E);
   if(q<2&&p<nd){ int i=(p*W+2*y)*W+2*(r?x+1:x); a+=c[6]/n1*sg(D)*((mk[i]&1)+(mk[i+1]&1)+(mk[i+W]&1)+(mk[i+W+1]&1))/4; } g+=r?-a:a; }
  int e=(x<2)+(y<2)+(x>=h-2)+(y>=h-2); if(e) g+=c[7]*e*d/len(d)/(b*16*h);
  G[I]=g*(p<nd?(R)1:half(M,p-nd,y,x,W)); } SYNC
 EACH{ if(!t){ R a=0; for(int i=0;i<256;i++) a+=s1[i]; ADD(&sum[2],a); } } }
/* the second view: the same as the first one (still), and as crisp as the answer (two). at: where it lies in the first; H: its width, the outer 8 don't count */
K(view,In L2,In L,In Y,In M,In w,In tw,Bytes mk,const long long* j_,const long long* at,Out g2,Out G,Out sum,In c,int nd,int ne,int n,int W,int H){ SHARED R s1[256]; int S=H-16;
 EACH{ s1[t]=0; DOT(n,H) g2[I]=0; x-=8; y-=8; if(x<0||y<0||x>=S||y>=S) continue; int q=(int)j_[p],F=(q*W+(int)at[2*p]+y)*W+(int)at[2*p+1]+x,dr=q<nd,O=nd*W*W; R wr=dr?(R)1:q<ne?c[1]:(R)0,a=c[0],tip=c[3],n0=(R)n*S*S,n1=(R)n*S*(S-1),st=c[10],tm=c[11],d=L2[I]-L[F],e=L2[I]-Y[F],g=0,no=0;
  #define V_(i) (q<ne&&!dr?M[(i)-O]:(R)1)
  #define E_(i) (q<ne&&(mk[i]&4)?(R)0:w[i]*a)
  R wj=E_(F),ws=wr*W_(F)*V_(F),h=st*wj*d/len(d)/n0; s1[t]=(d<0?-d:d)*wj/n0; R u=tm*ws*e/len(e)/n0;
  for(int k=0;k<2;k++){ int z=k?y:x,o=k?H:1,o2=k?W:1; R D;
   if(z>0){ D=d-(L2[I-o]-L[F-o2]); h+=(R).5*st*wj*D/len(D)/n1; if(tm>0) u+=pull(e-(L2[I-o]-Y[F-o2]),Y[F]-Y[F-o2],tm*c[4]*ws/n1,(R).5*tm*c[5]/n1*(q<ne?M_(F)*V_(F):(R)0),0,&no); }
   if(z<S-1){ D=(L2[I+o]-L[F+o2])-d; h-=(R).5*st*E_(F+o2)*D/len(D)/n1; if(tm>0) u-=pull((L2[I+o]-Y[F+o2])-e,Y[F+o2]-Y[F],tm*c[4]*wr*W_(F+o2)*V_(F+o2)/n1,(R).5*tm*c[5]/n1*(q<ne?M_(F+o2)*V_(F+o2):(R)0),0,&no); } }
  (void)g; g2[I]=h+u; G[F]-=h; } SYNC
 EACH{ if(!t){ R a=0; for(int i=0;i<256;i++) a+=s1[i]; ADD(&sum[3],a); } } }
'''
NAMES=[l[2:l.index(',')] for l in SRC.split('\n') if l.startswith('K(')]
class Card:
    """compiles SRC with what torch brings, starts a kernel on the queue torch is on (so it is recorded like everything else)"""
    def __init__(s):
        import os,torch.utils.cpp_extension as E; from torch.cuda._utils import _nvrtc_compile,_cuda_load_module
        E.CUDA_HOME=E.CUDA_HOME or os.path.dirname(os.path.abspath(__file__))        # torch wants to name a folder with NVIDIA's own header files, and stops if there is none, as on a computer with nothing but torch. SRC needs none of them, so any folder will do
        x=_nvrtc_compile('extern "C" {'+SRC+'}',NAMES[0]); s.k=_cuda_load_module(x[0] if isinstance(x,tuple) else x,NAMES)        # it asks for the name of a kernel that is in there, and gives back (program, name)
    def __call__(s,name,n,*a): s.k[name](grid=((n+255)//256,1,1),block=(256,1,1),args=[struct.unpack('i',struct.pack('f',x))[0] if isinstance(x,float) else x for x in a])        # torch hands over a Python float as a double, but the kernels take float: so its 32 bits travel as an int
class Losses:
    """the same two questions as in step.py: answers (what is known before the network speaks) and pixels (how each loss pulls at L, K and L2)"""
    def __init__(s,S,run=None):
        o=S.o
        if o['dark'] or o['crop']%4 or not all(o[k] for k in ('crisp','tip','steep','grey','thin','inv','calm','mass','still')): raise ValueError('an option they do not know')        # what the lesson has is built in; anything else goes the slow way
        s.S=S; s.run=run or Card(); s.changed()
    def changed(s):
        S,o=s.S,s.S.o; b,nd,ne,dev=S.b,S.nd,S.ne,S.dev; F=lambda x:torch.tensor(x,device=dev,dtype=torch.get_default_dtype()); J=lambda x:torch.tensor(x,device=dev,dtype=torch.int32); s.w={}; s.r={}
        for g in (.7,.8,1.2,1.6,1.8,2.5,4.): V.gauss(torch.zeros(1,1,8,8,device=dev),g); r,w,_=V._G[g]; s.r[g]=r; s.w[g]=w.flatten().clone()
        row=lambda g:torch.cat([s.w[g],s.w[g].new_zeros(25-len(s.w[g]))]); s.tab=torch.stack([row(g) for g in (2.5,4.,1.8,1.2)]); s.rad=J([s.r[g] for g in (2.5,4.,1.8,1.2)]); s.k0,s.k1=J([0]*b),J([1]*b); s.nine=J([9]*b)
        nf=b-nd; s.kh=J([9]*nd+[13]*nf); s.kp=J([5]*nd+[7]*nf); s.hf=F([1.1]*nd+[o['loose']]*nf); s.hm=F([.006]*nd+[.008]*nf); s.f3=F([0.]*nd+[3.]*nf)
        s.c=F([0.,o['realw'],b,o['tip'],o['grad'],o['steep'],o['low'],o['rim'],o['calm'],o['edge'],o['still'],o['two']]); s.ck=F([b,o['realw'],o['col'],o['colg'],o['lowc'],o['l1'],o['calm'],o['edge']]); s.none=F([0.])
    def middle(s,X):
        """how much grain there is: the middle one of all differences to the dots around"""
        n,W=len(X),X.shape[-1]; G=torch.empty_like(X); s.run('grain',X.numel(),X,G,n,W)
        if X.dtype!=torch.float32: return G,G.flatten(1).median(1).values        # only when it is tested
        m=X.new_empty(n); s.run('middle',256*n,G,m,n,W); return G,m
    def hats(s,X,k):
        """opened and closed: thin bright gaps gone, thin dark lines gone"""
        n,W=len(X),X.shape[-1]; a,z,c,d=(torch.empty_like(X) for _ in range(4)); r=lambda *q:s.run('ext',X.numel(),*q,n,W); r(X,X,a,z,k,1); r(a,z,c,d,k,0); r(d,c,a,z,k,1); r(a,z,c,d,k,0); return c,d
    def places(s,X):
        n,W=len(X),X.shape[-1]; a,z,c,d=(torch.empty(X.shape,dtype=torch.int32,device=X.device) for _ in range(4)); r=lambda *q:s.run('place',X.numel(),X,*q,n,W); r(a,z,c,d,1,0,9,1); r(c,d,a,z,0,0,9,0); r(a,z,c,d,0,1,9,1); r(c,d,a,z,0,0,9,0); return a,z
    @torch.no_grad()
    def answers(s,B):
        S,run=s.S,s.run; o=S.o; nd,ne,b=S.nd,S.ne,S.b; Y=B['Y'].contiguous(); W=Y.shape[-1]; P=W*W; e=torch.empty_like; q={}
        if nd: G,n=s.middle(Y[:nd]); Z=Y.clone(); run('bold',nd*P,Y[:nd],n,Z[:nd],s.w[.8],nd,W,float(o['crisp'])); Y=Z
        X=e(Y); tw=s.none
        if ne: G,n=s.middle(Y[:ne]); q['n']=n
        if nd:
            y=Y[:nd]; run('blur5',nd*P,y,X[:nd],s.w[.7],nd,W); t=y.new_empty(3,*y.shape); a,tw=e(y),e(y); run('endh',nd*P,X[:nd],t,s.w[1.6],nd,W); run('endv',nd*P,t,n,a,s.w[1.6],nd,W); run('max5',nd*P,a,tw,nd,W); q['tw']=tw; q['yo'],q['yc']=s.hats(y,s.nine)
        a,d,w=e(Y),e(Y),e(Y); sm=Y.new_zeros(1); run('box',b*P,Y,a,b,W); run('off',b*P,Y,a,d,b,W); run('count',b*P,d,tw,w,sm,nd,b,W,float(o['line']),float(o['faintw']),float(o['tip'])); s.c[0]=b*P/sm[0]
        if ne:
            y=Y[:ne]; a,z,c,d=(e(y) for _ in range(4)); N=ne*P; run('ext',N,G,G,a,z,s.nine,1,ne,W); g=e(y); run('ext',N,a,z,g,c,s.nine,0,ne,W)
            run('blur',N,y,y,a,s.tab,s.rad,s.k0,0,1,ne,W); run('blur',N,a,a,z,s.tab,s.rad,s.k0,0,0,ne,W); run('ext',N,z,z,a,c,s.nine,1,ne,W); run('ext',N,a,c,z,d,s.nine,0,ne,W); q['mk']=torch.empty(y.shape,dtype=torch.uint8,device=y.device); run('marks',N,g,z,d,n,q['mk'],nd,ne,W)
            if S.na and not o['rsteep']: q['mk'][nd:ne]|=2        # see step.py: no pull towards steeper edges in real pictures
            if o['even']: q['mk'].bitwise_or_((q['mk']&2)*2*B['twin'][:ne].to(torch.uint8)[:,None,None,None])        # grain is another one in every picture of a film, so it need not stand still
        hm=s.hm.clone()
        if nd<b:        # films and real pictures: only where the film itself shows a trace of a line
            U=B['U'][nd:].contiguous(); N=len(U)*P; _,m=s.middle(U); k=torch.where(m>.006,2,3).int(); a=e(U); run('blur',N,U,U,a,s.tab,s.rad,k,0,1,len(U),W); run('blur',N,a,a,X[nd:],s.tab,s.rad,k,0,0,len(U),W); hm[nd:]+=3*m
        O,C=s.hats(X,s.kh); a,z,h,g=(e(Y) for _ in range(4)); run('hath',b*P,X,O,C,a,z,s.kp,b,W); run('hatv',b*P,a,z,h,g,s.kp,s.hf,hm,b,W); q.update(Y=Y,w=w,inv=(h,g))
        if S.TE: w=w*s.c[0]; q['w0']=torch.cat([w[:nd]*(1+o['tip']*tw),w[nd:]]) if nd else w        # only a teacher asks for it, as a map
        return q
    @torch.no_grad()
    def pixels(s,B,A,L,K,L2,j,at):
        S,run=s.S,s.run; o=S.o; nd,ne,b=S.nd,S.ne,S.b; L,K,L2=L.contiguous(),K.contiguous(),L2.contiguous(); Y,C=A['Y'],B['C'].contiguous(); W=L.shape[-1]; h=W//2; P=W*W; N=b*P; M=B['M'].contiguous() if S.na else s.none; tw=A.get('tw',s.none); mk=A.get('mk',s.none); e=torch.empty_like; G=torch.zeros_like(L); gK=torch.zeros_like(K); sm=L.new_zeros(4)
        if ne:
            v=L.new_empty(ne,1,W//8,W//8); run('low',v.numel(),L,Y,M,v,nd,ne,W); run('light',ne*P,L,Y,M,A['w'],tw,mk,v,G,sm,s.c,nd,ne,W)
            V8=(h-2)//8; v=L.new_empty(ne,2,V8,V8); run('lowk',v.numel(),K,C,M,v,nd,ne,h); run('tint',ne*2*h*h,K,C,M,mk,v,gK,sm,s.ck,nd,ne,h)
        g2=e(L2); run('view',L2.numel(),L2,L,Y,M,A['w'],tw,mk,j,at,g2,G,sm,s.c,nd,ne,len(j),W,L2.shape[-1])
        if nd: x=L[:nd]; jo,jc=s.places(x); run('thin',nd*P,x,jo,jc,Y,A['yo'],A['yc'],A['n'],G,nd,W,o['thin']/N)
        a,z=e(L),e(L); w=s.w[4.]; run('blur',N,L,Y,a,s.tab,s.rad,s.k1,1,1,b,W); run('blur',N,a,a,z,s.tab,s.rad,s.k1,0,0,b,W); run('back',N,z,a,w,12,1,0,0,b,W,o['mass']/N); run('back',N,a,G,w,12,0,1,1,b,W,0.)
        run('blur5',N,L,a,s.w[.7],b,W); jo,jc=s.places(a); z.zero_(); run('made',N,a,jo,jc,*A['inv'],z,b,W,o['inv']/N); run('back5',N,z,G,s.w[.7],b,W)
        return sm[0],sm[1]/(o['grad'] or 1),sm[2],sm[3],G,gK,g2
