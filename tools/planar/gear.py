# What the planar people carry on their backs and on their heads: four packs, their straps, three hats and the hair that shows under one.
import numpy as np, head as H, body as B
from body import Fig,shell,w_trunk,w_pack,w_head,HEAD,TEE,HERS
from clothes import grow,V3,band,plate
rng=B.rng
# ---- packs
def box(F,rows,mat,z=0.,cap=1,w=w_pack,tone=1.,ch=.3):
    """an upright bag: rows (y, half width, front z, back z), its corners cut off by a share `ch`"""
    R=[]
    for y,hw,zf,zb in rows:
        c=min(hw,(zf-zb)/2)*ch*2; R.append([V3(x,y,k) for x,k in ((-hw+c*.4,zf),(hw-c*.4,zf),(hw,zf-c*.4),(hw,zb+c),(hw-c,zb),(-hw+c,zb),(-hw,zb+c),(-hw,zf-c*.4))])
    mid=lambda a:sum(R[a]+R[a+1])/16
    F.loft(R,mat,w,tone=tone,axis=mid)
    if cap: F.cap(R[0],V3(0,-1,0),mat,w,.7); F.cap(R[-1],V3(0,1,0),mat,w,1.08)
    return R
def roll(F,y,z,r,x0,x1,mat,w=w_pack,n=9,ends=None,tone=1.):
    """a rolled blanket or mat that lies across"""
    a=2*np.pi*(np.arange(n)+.5)/n; R=[[V3(x,y+r*k*np.sin(t),z+r*k*np.cos(t)) for t in a] for x,k in ((x0,.93),(x0+1,1.),((x0+x1)/2,1.02),(x1-1,1.),(x1,.93))]
    F.loft(R,mat,w,tone=lambda i,c:tone*(1+.05*((c%3)-1)))
    for e,s in ((R[0],-1),(R[-1],1)):
        m=sum(e)/n; F.cap(e,V3(s,0,0),mat,w,.8); inn=[m+(p-m)*.5+V3(s*.12,0,0) for p in e]; F.add(ends or 'dark',inn,V3(s,0,0),w)
def strip(F,pts,wide,lift,mat,out,w=w_trunk,tone=1.):
    """a strap laid along points, `out` the way it lies up from what is under it"""
    P=[V3(*p) for p in pts]; o=[V3(*(out(p) if callable(out) else out)) for p in P]; o=[a/np.linalg.norm(a) for a in o]
    u=lambda v:v/np.linalg.norm(v); D=[u(P[i+1]-P[i]) for i in range(len(P)-1)]; D=[D[0]]+[u(a+b) for a,b in zip(D,D[1:])]+[D[-1]]; X=[u(np.cross(d,k))*wide/2 for d,k in zip(D,o)]
    for i in range(len(P)-1):
        e=[X[i],X[i+1]]; t=[o[i]*lift,o[i+1]*lift]
        a,b=P[i],P[i+1]; F.add(mat,[a-e[0]+t[0],a+e[0]+t[0],b+e[1]+t[1],b-e[1]+t[1]],o[i]+o[i+1],w,tone)
        for s in (1,-1): F.add(mat,[a+s*e[0],b+s*e[1],b+s*e[1]+t[1],a+s*e[0]+t[0]],s*(e[0]+e[1]),w,tone*.75)
    for i,s in ((0,-1),(len(P)-1,1)):
        d,e=D[i],X[i]; t=o[i]*lift; F.add(mat,[P[i]-e,P[i]+e,P[i]+e+t,P[i]-e+t],d*s,w,tone*.7)
def buckle(F,x,y,z,w=1.5,h=1.3,d=.5):
    F.slab([V3(x-w,y-h,z),V3(x+w,y-h,z),V3(x+w,y+h,z),V3(x-w,y+h,z)],-d if 0 else d,V3(0,0,-1),'metal',w_pack,1.,.25)
def side_pocket(F,s,x,y0,y1,z0,z1,out,mat,flap=None,w=w_pack):
    R=[[V3(s*a,y,z) for a,z in ((x-1,z0),(x+out*k,z0-.8),(x+out*k,z1+.8),(x-1,z1))] for y,k in ((y0,.8),(y0+1.5,1.),(y1-1,1.),(y1,.85))]
    m=lambda i:V3(s*(x-2),(y0+y1)/2,(z0+z1)/2); F.loft(R,mat,w,closed=False,axis=m,tone=.97); F.add(mat,R[0],V3(0,-1,0),w,.7); F.add(mat,R[-1],V3(0,1,0),w,1.05)
    if flap:
        F.slab([V3(s*(x+out),y1-5,z0-.6),V3(s*(x+out),y1-5,z1+.6),V3(s*(x+out*.85),y1+.4,z1+.6),V3(s*(x+out*.85),y1+.4,z0-.6)],.6,V3(s,0,0),flap,w,1.08,.1)
def daypack():
    F=Fig(); box(F,[(94,11.5,-10,-24.0),(96,13.2,-10,-26.5),(107,14.0,-10,-27.8),(118,13.8,-10,-27.6),(127,12.6,-10,-25.4),(133,9.6,-10.5,-21.0),(135,6.0,-11.5,-17.0)],'pack')
    # the outer pocket and the zips
    box(F,[(96.5,9.4,-24,-29.4),(98,10.2,-24,-31.0),(107,10.4,-24,-31.8),(112.5,9.6,-24,-30.4),(114,8.0,-25,-28.0)],'pack',tone=.96)
    strip(F,[(-9.6,110.6,-29.2),(-6.8,111.2,-31.0),(6.8,111.2,-31.0),(9.6,110.6,-29.2)],1.0,.4,'dark',(0,.5,-1),w=w_pack,tone=1.5)
    strip(F,[(-13.4,114,-22.0),(-12.4,125,-22.6),(-8.2,132.2,-20.6),(0,134.0,-19.8),(8.2,132.2,-20.6),(12.4,125,-22.6),(13.4,114,-22.0)],1.1,.45,'strap',lambda p:V3(p[0],(p[1]-114)*.9,-9),w=w_pack)
    strip(F,[(-2.6,133.2,-15),(-2.2,137.4,-15.6),(2.2,137.4,-15.6),(2.6,133.2,-15)],1.5,.6,'strap',lambda p:V3(p[0]*.6,1,0),w=w_pack)
    F.slab([V3(-3.4,102,-31.2),V3(3.4,102,-31.2),V3(3.4,105.6,-31.6),V3(-3.4,105.6,-31.6)],.5,V3(0,0,-1),'packtrim',w_pack,1.1)
    for s in (1,-1): side_pocket(F,s,13.2,96,106,-13,-23.4,2.2,'packtrim')
    return F
def field():
    F=Fig(); box(F,[(92,13.6,-10,-25.0),(94,15.0,-10,-27.0),(106,15.6,-10,-28.4),(118,15.2,-10,-28.0),(126,14.6,-10,-26.6)],'pack')
    # the lid hangs over it, two leather straps hold it down
    box(F,[(116.5,13.6,-26,-29.6),(120,15.9,-10,-29.6),(125,15.9,-10,-28.8),(129.5,14.0,-10.5,-25.6),(131,10.8,-11,-22.0)],'pack',tone=1.07)
    for s in (1,-1):
        strip(F,[(s*7.2,130.0,-20),(s*7.2,127.6,-26.8),(s*7.2,119,-29.4),(s*7.2,108,-28.4),(s*7.2,97,-27.4)],2.2,.6,'packtrim',lambda p:V3(0,max(p[1]-124,0)*.3,-1),w=w_pack)
        buckle(F,s*7.2,113.2,-28.9); side_pocket(F,s,15.0,96,113,-12.6,-24.6,3.4,'pack','packtrim')
    box(F,[(96,5.0,-26,-29.6),(97,5.4,-26,-30.8),(106,5.4,-26,-31.4),(108,4.8,-26,-29.8)],'pack',tone=.95); F.slab([V3(-5.4,103,-31.0),V3(5.4,103,-31.0),V3(5.0,108.2,-30.0),V3(-5.0,108.2,-30.0)],.6,V3(0,.1,-1),'packtrim',w_pack,1.05)
    roll(F,86.4,-19.6,4.9,-15.6,15.6,'roll')
    for s in (1,-1): roll(F,86.4,-19.6,5.35,s*7.2-1.2,s*7.2+1.2,'packtrim')
    return F
def hiking():
    F=Fig(); box(F,[(88,12.6,-11,-24.6),(90.5,14.2,-10.5,-27.6),(103,15.6,-10,-31.0),(118,15.8,-10,-32.0),(130,15.0,-11,-30.4),(136,13.2,-12,-28.0)],'pack')
    box(F,[(88.3,14.3,-11.5,-26.6),(89,14.9,-10.8,-28.8),(98,15.7,-10.6,-31.0),(98.4,15.2,-11,-30.2)],'packtrim')
    # the lid, a pocket of its own, and the mat strapped on it
    box(F,[(134,14.0,-12.4,-30.2),(135.4,14.8,-12,-31.2),(140,14.0,-12.6,-29.6),(142,11.4,-14,-26.6)],'packtrim',tone=1.1)
    roll(F,147.0,-21.4,5.1,-17.6,17.6,'roll',w=w_pack)
    for s in (1,-1):
        roll(F,147.0,-21.4,5.5,s*8.4-1.1,s*8.4+1.1,'strap',w=w_pack)
        strip(F,[(s*8.4,141,-30.2),(s*8.4,132,-30.8),(s*8.4,118,-32.0),(s*8.4,103,-31.0),(s*8.4,92,-28.6)],1.8,.5,'strap',(0,0,-1),w=w_pack); buckle(F,s*8.4,127.5,-31.8)
        side_pocket(F,s,15.4,91,112,-13.4,-26.4,3.8,'pack','packtrim')
        for y in (117,126): strip(F,[(s*15.7,y,-11.5),(s*15.9,y,-22),(s*14.2,y,-29.4)],1.2,.4,'strap',lambda p:V3(p[0],0,-4 if p[2]<-25 else 0),w=w_pack)
    # a tall pocket down the middle, and a bottle at the side
    box(F,[(101,5.6,-28,-32.6),(102.5,6.2,-28,-34.4),(120,6.2,-28,-35.2),(123,5.2,-28,-33.2)],'pack',tone=.94)
    strip(F,[(-5.2,119.6,-34.2),(5.2,119.6,-34.2)],.9,.7,'dark',(0,.3,-1),w=w_pack,tone=1.6)
    a=2*np.pi*(np.arange(8)+.5)/8; R=[[V3(-17.4+r*np.cos(t),y,-20+r*np.sin(t)) for t in a] for y,r in ((108,2.7),(116.5,2.7),(118.6,1.5),(120.8,1.5))]; F.loft(R,'metal',w_pack); F.cap(R[-1],V3(0,1,0),'dark',w_pack,1.4)
    return F
def tactical():
    F=Fig(); box(F,[(93,13.4,-10,-25.4),(94.4,14.6,-10,-26.6),(110,15.0,-10,-27.4),(126,14.6,-10,-26.8),(131,12.8,-10.6,-24.0),(132.2,10.0,-11.4,-20.6)],'pack',ch=.2)
    box(F,[(95,11.4,-25,-31.4),(96,12.2,-25,-32.6),(108.4,12.2,-25,-32.8),(110,11.2,-25,-31.4)],'pack',tone=.95,ch=.22)
    box(F,[(112,10.4,-25,-30.4),(113,11.2,-25,-31.4),(123.6,10.8,-25,-31.0),(125,9.8,-25,-29.6)],'pack',tone=1.05,ch=.22)
    # webbing in rows, stitched down every few centimetres
    for y in (98.4,101.8,105.2): 
        strip(F,[(-11.2,y,-32.7),(11.2,y,-32.7)],1.5,.35,'strap',(0,0,-1),w=w_pack)
        for x in (-7.4,-3.7,0,3.7,7.4): F.add('dark',[V3(x-.2,y-.75,-33.15),V3(x+.2,y-.75,-33.15),V3(x+.2,y+.75,-33.15),V3(x-.2,y+.75,-33.15)],V3(0,0,-1),w_pack,1.3)
    strip(F,[(-10.2,122.2,-30.8),(10.2,122.2,-30.8)],.9,.6,'dark',(0,.3,-1),w=w_pack,tone=1.6)
    F.slab([V3(-4,115,-31.2),V3(4,115,-31.2),V3(4,119.4,-31.0),V3(-4,119.4,-31.0)],.4,V3(0,0,-1),'roll',w_pack,1.1)
    strip(F,[(-3.6,131.6,-15.6),(-3.0,136.0,-16.4),(3.0,136.0,-16.4),(3.6,131.6,-15.6)],2.0,.8,'strap',lambda p:V3(p[0]*.6,1,0),w=w_pack)
    for s in (1,-1):
        for y in (103,119):
            strip(F,[(s*14.7,y,-11),(s*14.9,y,-22),(s*13.0,y,-26.8)],1.6,.45,'strap',lambda p:V3(p[0],0,-5 if p[2]<-25 else 0),w=w_pack); F.slab([V3(s*14.9,y-1.3,-15.6),V3(s*14.9,y-1.3,-18.6),V3(s*14.9,y+1.3,-18.6),V3(s*14.9,y+1.3,-15.6)],.9,V3(s,0,0),'dark',w_pack,1.5,.2)
        side_pocket(F,s,14.4,94,99.5,-13,-23.6,1.8,'packtrim')
    return F
def straps(her,thick):
    """what goes round the wearer: over a shirt (0), a jacket (1) or a vest (2)"""
    F=Fig(); rng.seed(31); rows=grow(HERS if her else TEE,3.2 if thick==2 else 1.5 if thick else .15); f=shell(rows); R=np.array(rows)
    def at(x,y,back=0,off=0):
        lo,hi=0.,90.
        for _ in range(24):
            m=(lo+hi)/2; lo,hi=(m,hi) if f(m,y)[0]<x else (lo,m)
        a=180-lo if back else lo; return a
    top=np.interp(9.2,[r[1] for r in rows[::-1]],[r[0] for r in rows[::-1]])   # how high the shoulder is there
    for s in (1,-1):
        P=[];N=[]
        for x,y,b in ((11.6,99,0),(11.2,107,0),(10.6,115,0),(10.2,122,0),(9.8,128,0),(9.7,131.5,0),(9.8,top-3.4,0),(9.8,top-3.0,1),(9.8,132,1),(9.6,126,1)):
            a=at(x,y,b); p=f(a,y); n=f(a,y,1)-p; k=np.interp(y,[128,top-3],[0,1.3]); n=n/np.linalg.norm(n)+V3(0,k,0); P.append(p*V3(s,1,1)); N.append(n*V3(s,1,1))
        for i,p in enumerate(P): N[i]/=np.linalg.norm(N[i])
        K={tuple(p):n for p,n in zip(P,N)}
        wp=lambda p,a=P[-1],b=P[-2]: w_pack(p) if p[2]<-5 and np.linalg.norm(p-a)<np.linalg.norm(p-b) else w_trunk(p)
        strip(F,P,4.6,1.2,'strap',lambda p:K[tuple(p)],w=wp)
        # the adjuster below, back round the ribs to the pack
        Q=[(49,99.6),(62,97.6),(82,96.2),(104,95.6),(126,95.2),(142,95)]; q=[f(s*a,y) for a,y in Q]; K2={tuple(p):f(s*a,y,1)-p for p,(a,y) in zip(q,Q)}
        wq=lambda p,a=q[-1],b=q[-2]: w_pack(p) if np.linalg.norm(p-a)<np.linalg.norm(p-b) else w_trunk(p)
        strip(F,q,1.8,.6,'strap',lambda p:K2[tuple(p)],w=wq)
        p=P[1]; F.slab([p+N[1]*1.2+V3(x,y,0) for x,y in ((-1.6,-1.2),(1.6,-1.2),(1.6,1.2),(-1.6,1.2))],.5,N[1],'metal',w_trunk,1.,.2)
    a0=at(9.4,121.5); q=[f(a,121.5,.5) for a in (a0,a0*.5,0,-a0*.5,-a0)]; strip(F,q,1.8,.6,'strap',(0,0,1)); o=f(0,121.5,1.1); F.slab([o+V3(x,y,0) for x,y in ((-1.9,-1.3),(1.9,-1.3),(1.9,1.3),(-1.9,1.3))],.6,V3(0,0,1),'dark',w_trunk,1.5,.2)
    return F
def belt(her):
    """the hip belt of the largest pack, wide enough for a jacket"""
    F=Fig(); f=shell(grow(HERS if her else TEE,2.0))
    band(F,f,85,90.5,1.3,'strap'); o=f(0,87.8,1.4); F.slab([o+V3(x,y,0) for x,y in ((-3,-2),(3,-2),(3,2),(-3,2))],.8,V3(0,0,1),'dark',w_trunk,1.5,.3)
    for s in (1,-1): plate(F,f,s*34,s*66,84,91.6,2.2,'packtrim',off=1.2)
    return F
# ---- hats, in the head's own centimetres (from the head's joint)
CROWN=[(11.5,9.35,9.9,-11.9),(15.0,9.5,10.2,-12.0),(18.0,9.3,10.0,-11.8),(20.6,8.6,9.0,-10.9),(23.2,7.0,6.9,-9.0),(25.2,4.4,3.6,-6.0),(26.1,1.2,.0,-2.4)]
def on_head(F,rows,grow=0.,n=12,e=.92,tilt=0.,lift=0.):
    f=shell(rows,e); return lambda a,y,off=0.: (lambda p:p+V3(0,tilt*p[2]+lift,0))(f(a,y,grow+off))
def hload(F,rings,mat,tone=1.,out=1,c=V3(0,14,-1.),w=w_head):
    for i in range(len(rings)-1):
        a,b=rings[i],rings[i+1]; n=len(a)
        for k in range(n):
            q=[a[k],a[(k+1)%n],b[(k+1)%n],b[k]]; m=sum(q)/4; F.add(mat,[p*F.hs+HEAD for p in q],(m-c)*out,w,(tone(i,k) if callable(tone) else tone))
def cap(her):
    F=Fig(.955 if her else 1.); g=on_head(F,CROWN,tilt=.10); A=np.arange(12)*30.; Y=[16.4,18.6,20.8,23.2,25.2,26.1]
    hload(F,[[g(a,y,0) for a in A] for y in Y],'hat',lambda i,k:1.06 if k in (11,0) else 1.-.03*(k%2)); c=V3(0,17,-1)
    hload(F,[[g(a,16.4,-1.2)+V3(0,.5,0) for a in A],[g(a,16.4,0) for a in A]],'dark',1.2,c=V3(0,30,0))
    # the peak, bent over the brow, with its edge
    U=[g(a,16.6,.05) for a in (-58,-36,-13,13,36,58)]; E=[V3(x,y,z) for x,y,z in ((-8.6,15.7,12.0),(-6.6,15.6,16.4),(-2.6,16.2,18.6),(2.6,16.2,18.6),(6.6,15.6,16.4),(8.6,15.7,12.0))]; t=V3(0,-.55,0)
    U=[p+V3(0,.2,0) for p in U]
    for i in range(5):
        P=lambda *q:[p*F.hs+HEAD for p in q]; F.add('hattrim',P(U[i],U[i+1],E[i+1],E[i]),V3(0,1,0),w_head,1.1); F.add('hattrim',P(U[i]+t,U[i+1]+t,E[i+1]+t,E[i]+t),V3(0,-1,0),w_head,.7); F.add('hattrim',P(E[i],E[i+1],E[i+1]+t,E[i]+t),V3(0,0,1),w_head,.9)
    b=V3(0,26.3-.12,-1.2)+V3(0,-.1,0); r=[b+V3(1.1*np.cos(t),0,1.1*np.sin(t)) for t in np.radians(np.arange(6)*60)]; r2=[p*V3(.6,1,.6)+V3(0,.7,-.4) for p in r]; hload(F,[r,r2],'hattrim',c=b-V3(0,3,0)); F.add('hattrim',[p*F.hs+HEAD for p in r2],V3(0,1,0),w_head,1.1)
    return F
def beanie(her):
    F=Fig(.955 if her else 1.); rng.seed(41); g=on_head(F,CROWN,.35,tilt=.16); A=np.arange(12)*30.; h=lambda a,y,o=0:g(a,y,o)+V3(0,(y-15)*.09,(y-15)*-.12)
    hload(F,[[h(a,y,.1+.3*((k+i)%2)) for k,a in enumerate(A)] for i,y in enumerate((17,19.4,21.8,24.0,25.6,26.1))],'hat',lambda i,k:1.+.04*((k%2)*2-1))
    A=np.arange(16)*22.5; f=lambda y,o:[g(a,y,o+.22*(k%2)) for k,a in enumerate(A)]
    hload(F,[f(14.2,.0),f(14.3,.9),f(18.4,1.0),f(18.8,.2)],'hattrim',lambda i,k:(.7,1.,1.12)[i]*(1.05 if k%2 else .95),c=V3(0,16.4,-1))
    return F
def boonie(her):
    F=Fig(.955 if her else 1.); rng.seed(42); rows=[(14,9.6,10.3,-12.1),(18,9.5,10.2,-12.0),(22.6,8.8,9.2,-11.0),(24.8,7.9,8.0,-10.0),(25.4,3.0,2.4,-4.8)]; g=on_head(F,rows,.2,tilt=.08); A=np.arange(12)*30.
    hload(F,[[g(a,y) for a in A] for y in (16.2,19.4,22.6,24.8,25.4)],'hat',lambda i,k:1.+.03*((k%2)*2-1)); F.add('hat',[g(a,25.4)*F.hs+HEAD for a in A],V3(0,1,0),w_head,1.04)
    hload(F,[[g(a,y,o) for a in A] for y,o in ((16.6,.1),(16.7,.5),(18.8,.5),(18.9,.1))],'hattrim',c=V3(0,17.7,-1))
    # the brim, limp: down at the sides' front and back, up a little at the sides
    wave=[-1.6,-1.2,-.1,.7,-.2,-1.7,-2.4,-1.6,.1,.9,-.3,-1.4]
    inn=[g(a,16.2,-.2) for a in A]; mid=[g(a,16.2,3.4)+V3(0,-.5+w*.35,0) for a,w in zip(A,wave)]; out=[g(a,16.2,6.6)+V3(0,-1.1+w,0) for a,w in zip(A,wave)]
    d=V3(0,-.45,0); up=V3(0,-60,0)
    hload(F,[inn,mid],'hat',lambda i,k:1.05-.05*i+.03*(k%2),c=up)
    hload(F,[mid,out],'hat',lambda i,k:1.0-.04*i+.03*(k%2),c=up,w=B.w_brim_swing)
    hload(F,[[p+d for p in inn],[p+d for p in mid]],'hat',.62,c=-up)
    hload(F,[[p+d for p in mid],[p+d for p in out]],'hat',.62,c=-up,w=B.w_brim_swing)
    hload(F,[out,[p+d for p in out]],'hattrim',.9,w=B.w_brim_swing)
    return F
def helmet(her):
    """crisp planar tactical helmet with brow rim and chinstrap"""
    F=Fig(.955 if her else 1.); g=on_head(F,CROWN,1.05,tilt=.06,lift=.20); A=np.arange(12)*30.
    low=lambda a:14.0+2.8*max(np.cos(np.radians(a)),0)-1.4*max(-np.cos(np.radians(a)),0)
    hload(F,[[g(a,max(y,low(a)) if i else low(a),0.) for a in A] for i,y in enumerate((13.6,17.4,20.4,23.2,25.2,26.1))],'hat',lambda i,k:1.+.035*((k%2)*2-1))
    F.add('hat',[g(a,26.1)*F.hs+HEAD for a in A],V3(0,1,0),w_head,1.05)
    hload(F,[[g(a,low(a),-0.35) for a in A],[g(a,low(a)-.25,.8) for a in A],[g(a,low(a)+.65,.8) for a in A],[g(a,low(a)+.85,0.) for a in A]],'hattrim',c=V3(0,15,-1))
    for s in (1,-1):
        P=[V3(s*9.2,13.6,1.6),V3(s*8.5,6.2,1.6),V3(s*6.2,-.6,4.6),V3(s*1.,-3.4,8.6)]
        strip(F,[p*F.hs+HEAD for p in P],1.0,.25,'strap',lambda p:V3(p[0],(p[1]-150)*.3,3),w=w_head)
    return F
def bandana(her):
    """knotted forehead bandana with two short dynamic knot tails behind the head"""
    F=Fig(.955 if her else 1.); g=on_head(F,CROWN,.05,tilt=.04); A=np.arange(16)*22.5
    hload(F,[[g(a,y,o) for a in A] for y,o in ((15.6,.05),(15.8,.55),(18.2,.55),(18.4,.1))],'hat',lambda i,k:(.86,1.04,1.10)[i]*(1.03 if k%2 else .96),c=V3(0,17,-1))
    # folded knot at the back of the head
    kc=V3(0,15.8,-11.2)*F.hs+HEAD
    F.slab([kc+V3(-2.0,-1.2,-.2),kc+V3(2.0,-1.2,-.2),kc+V3(2.0,1.2,-.2),kc+V3(-2.0,1.2,-.2)],1.4,V3(0,0,-1),'hattrim',w_head,1.05,.25)
    # two trailing tails weighted to HairBack0..1 so they gently sway with the hair solver
    for s,dx,dy in ((1,3.4,-10.2),(-1,-3.0,-8.6)):
        a=V3(s*1.2,15.2,-11.8)*F.hs+HEAD
        b=V3(s*dx,15.2+dy,-14.6)*F.hs+HEAD
        x=V3(1.15,0,0)
        F.both('hattrim',[a-x*.7,a+x*.7,b+x*1.05,b-x*1.05],V3(s*.2,0,-1),B.w_back_hair,1.02)
    return F
def sunglasses(her):
    """what the dead wear too (dead.py, glasses), with a frame of its own"""
    F=Fig(.955 if her else 1.); at=lambda x,y,z:V3(x,y,z)*F.hs+HEAD
    for s in (1,-1):
        F.both('hat',[at(s*x,y,z) for x,y,z in ((1.3,11.9,11.1),(5.9,11.9,9.8),(6.3,10.7,9.4),(5.0,8.7,9.9),(2.6,8.5,10.9),(1.4,10.0,11.2))],V3(s*.32,0,1),w_head,1.)
        F.both('hattrim',[at(s*5.8,11.7,9.6),at(s*8.6,11.9,3.8),at(s*8.6,11.3,3.8),at(s*5.8,11.0,9.6)],V3(s,0,0),w_head,.9)
    F.both('hattrim',[at(-1.4,11.8,11.15),at(1.4,11.8,11.15),at(1.4,11.3,11.15),at(-1.4,11.3,11.15)],V3(0,0,1),w_head,.9)
    return F
def tucked(name,V,hs):
    """a cut with a hat on: what would come through the crown is pressed flat, what is wholly under it is left out"""
    G=B.cut('short' if name=='short' else name,V,hs); F=Fig(hs); f=shell(CROWN,.92); c=V3(0,14,-1.)
    if name=='crest': G=Fig(hs); B.hair(G,V,'shaved',.12,False)
    for mat,tone,p,w,bl,di in G.f:
        q=[(a-HEAD)/hs for a in p]
        if min(a[1] for a in q)>16.6: continue
        o=[]
        for a in q:
            if a[1]>12.5 and not (name=='ponytail' and a[2]<-10.5):
                y=min(a[1],25.); t=np.degrees(np.arctan2(a[0],a[2]+1.)); r=np.hypot(a[0],a[2]+1.); k=f(t,y,-.9); m=np.hypot(k[0],k[2]+1.)
                lim=m+(1-min(max((a[1]-12.5)/3.,0),1))*4.
                if r>lim: a=V3(a[0]*lim/r,y,(a[2]+1.)*lim/r-1.)
            o.append(a*hs+HEAD)
        F.t.append('base'); F.f.append((mat,tone,o,w,bl,di))
    return F
PACKS=dict(DAYPACK=daypack,FIELD=field,HIKING=hiking,TACTICAL=tactical); HATS=dict(CAP=cap,BEANIE=beanie,BOONIE=boonie,HELMET=helmet,BANDANA=bandana,SUNGLASSES=sunglasses)
