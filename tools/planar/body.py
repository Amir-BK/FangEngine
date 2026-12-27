import numpy as np, head as H
from rig import J,K,NAMES
j={n:J[n]/K for n in NAMES}
HEAD=np.array((0,144.6,2.0))
ss=lambda a,b,x: (lambda t:t*t*(3-2*t))(min(max((x-a)/(b-a),0),1))
rng=np.random.RandomState(7)
# ---- which bones a point follows: (first, second, the second's share)
def side(x): return 'Left' if x>=0 else 'Right'
def w_trunk(p):
    x,y,z=p
    if y<90: return ('Hips',side(x)+'UpLeg',.8*(1-ss(74,94,y))*ss(0,5,abs(x)))
    if y<103: return ('Hips','Spine',ss(90,103,y))
    if y<115: return ('Spine','Spine1',ss(103,115,y))
    return ('Spine1','Spine2',ss(114,127,y))
def w_arm(p):
    x=abs(p[0]); s=side(p[0])
    if x<30: return (s+'Arm','Spine2',1-ss(11,23,x))
    if x<58: return (s+'Arm',s+'ForeArm',ss(39,47,x))
    return (s+'ForeArm',s+'Hand',ss(65,70,x))
def w_leg(p):
    y=p[1]; s=side(p[0])
    if y>66: return (s+'UpLeg','Hips',.75*ss(78,93,y))
    if y>28: return (s+'UpLeg',s+'Leg',1-ss(44,54,y))
    return (s+'Leg',s+'Foot',1-ss(7,13,y))
def w_boot(p):
    s=side(p[0])
    if p[1]>11: return (s+'Leg',s+'Foot',1-ss(9,15,p[1]))
    return (s+'Foot',s+'ToeBase',ss(8.5,12.5,p[2]))
def w_neck(p):
    y=p[1]
    return ('Spine2','Neck',ss(134,139,y)) if y<141 else ('Neck','Head',ss(141,146,y))
w_head=lambda p:('Head','Head',0.)
w_chest=lambda p:('Spine2','Spine2',0.)
class Fig:
    def __init__(s): s.f=[]
    def add(s,mat,pts,out,w,tone=1.,blood=0,dirt=0):
        """a polygon facing `out`; one that is not flat is split into triangles"""
        p=[np.array(a,float) for a in pts]
        q=[p[i] for i in range(len(p)) if np.linalg.norm(p[i]-p[i-1])>.02]
        if len(q)<3: return
        n=sum(np.cross(q[i]-q[0],q[i+1]-q[0]) for i in range(1,len(q)-1))
        if np.linalg.norm(n)<1e-3: return
        n/=np.linalg.norm(n); m=sum(q)/len(q)
        flat=max(abs((a-m)@n) for a in q)
        if len(q)==4 and flat>.12:
            # along the diagonal that folds outwards
            d=(q[1]+q[3]-q[0]-q[2])@np.array(out)
            t=((0,1,3),(1,2,3)) if d>0 else ((0,1,2),(0,2,3))
            for i in t: s.add(mat,[q[k] for k in i],out,w,tone,blood,dirt)
            return
        if n@np.array(out)<0: q=q[::-1]
        s.f.append((mat,tone,q,[w(a) for a in q],[blood(a) if callable(blood) else blood for a in q],[dirt(a) if callable(dirt) else dirt for a in q]))
    def both(s,mat,pts,out,w,tone=1.,inner=.7,back=None,**k):
        s.add(mat,pts,out,w,tone,**k); s.add(back or mat,pts,-np.array(out),w,tone*inner,**k)
    def loft(s,rings,mat,w,closed=True,tone=1.,skip=None,axis=None,flip=1):
        """mat(strip,column) or one name"""
        for a in range(len(rings)-1):
            A,B=rings[a],rings[a+1]; n=len(A); ca=(sum(A)/n+sum(B)/n)/2 if axis is None else axis(a)
            for c in range(n if closed else n-1):
                if skip and skip(a,c): continue
                d=(c+1)%n; q=[A[c],A[d],B[d],B[c]]; m=mat(a,c) if callable(mat) else mat
                t=tone(a,c) if callable(tone) else tone
                s.add(m,q,(sum(q)/4-ca)*flip,w,t)
    def cap(s,ring,out,mat,w,tone=1.):
        c=sum(ring)/len(ring)
        for i in range(len(ring)): s.add(mat,[c,ring[i],ring[(i+1)%len(ring)]],out,w,tone)
    def slab(s,quad,lift,out,mat,w,tone=1.,inset=.35,edge=.82):
        """a pocket or a flap: a plate `lift` in front of four corners that lie on the cloth"""
        q=[np.array(a,float) for a in quad]; c=sum(q)/len(q); o=np.array(out,float); o/=np.linalg.norm(o)
        t=[a+o*lift+(c-a)/np.linalg.norm(c-a)*inset for a in q]
        s.add(mat,t,o,w,tone)
        for i in range(len(q)):
            d=(i+1)%len(q); s.add(mat,[q[i],q[d],t[d],t[i]],(q[i]+q[d])/2-c+o*.3,w,tone*edge)
sp=lambda v,e:np.sign(v)*abs(v)**e
def shell(rows,e=.8):
    """a trunk: rows (y, half width, front, back) -> f(angle from the front towards the left, y)"""
    R=np.array(rows,float)
    def f(a,y,off=0):
        hw,zf,zb=[np.interp(y,R[:,0],R[:,i]) for i in (1,2,3)]
        a=np.radians(a); return np.array(((hw+off)*sp(np.sin(a),e),y,(zf+zb)/2+((zf-zb)/2+off)*sp(np.cos(a),e)))
    return f
JACKET=[(77,19.2,13.4,-14.4),(84,18.2,12.6,-13.8),(92,16.4,11.0,-12.6),(100,16.0,10.8,-12.8),(108,16.8,10.8,-14.2),(117,18.4,11.4,-15.6),(125,19.4,11.4,-16.0),(131,19.2,10.2,-15.6),(136,15.8,7.6,-14.0),(141,7.6,4.6,-11.0)]
def jitter(r,amp): return [p+rng.uniform(-amp,amp,3)*np.array((1,.6,1)) for p in r]
# ---- the survivor's clothes
def open_edge(y): return np.interp(y,[77,92,110,125,133,137,141],[25,21,20,25,40,58,70])
def jacket(F,mat='top',trim='trim',lining='lining'):
    f=shell(JACKET)
    ys=[77,79.5,87,94,99,104,111,118,125,131,136,141]
    cols=[None,38,62,85,108,135,160,180]
    rings=[]
    for i,y in enumerate(ys):
        e=open_edge(y); r=[]
        half=[e]+[max(c,e+(c-24)*.35) if c<100 else c for c in cols[1:]]
        w=.5 if 2<i<8 else .15
        left=[f(a,y+(0 if i<2 else rng.uniform(-.8,.8)),rng.uniform(-w,w)) for a in half]
        right=[f(-a,y+(0 if i<2 else rng.uniform(-.8,.8)),rng.uniform(-w,w)) for a in half[:-1]][::-1]
        rings.append(left+right)
    n=len(rings[0])
    # a fold at the waist: every other point pulled in
    for i in (3,5):
        for c in range(1,n-1,2): rings[i][c]=rings[i][c]*np.array((.965,1,.965))+np.array((0,-1.,0))
    F.loft(rings,lambda a,c:trim if a==0 else mat,w_trunk,closed=False,tone=lambda a,c:.92 if a==0 else 1.,axis=lambda a:np.array((0,(ys[a]+ys[a+1])/2,-2.)))
    # the lining and the front edges: a strip turned in
    for c,s in ((0,1),(n-1,-1)):
        for i in range(len(ys)-1):
            a,b=rings[i][c],rings[i+1][c]; back=np.array((s*2.2,0,-1.2))
            F.add(mat,[a,b,b+np.array((0,0,-1.3)),a+np.array((0,0,-1.3))],np.array((-s,0,.0)),w_trunk,.8)
            # the placket
            o=np.array((0,0,.45)); d=np.array((s*2.1,0,-.35))
            F.add(mat,[a+o,b+o,b+o+d,a+o+d],np.array((0,0,1.)),w_trunk,1.07); F.add(mat,[a,b,b+o,a+o],np.array((-s,0,0)),w_trunk,.85); F.add(mat,[a+o+d,b+o+d,b+d*1.1-o*.6,a+d*1.1-o*.6],np.array((s,0,.2)),w_trunk,.7)
    hem=rings[0]; mid=np.array((0,80,-1.))
    for c in range(n-1): F.add(lining,[hem[c],hem[c+1],hem[c+1]*np.array((.9,1,.9))+np.array((0,1.5,0)),hem[c]*np.array((.9,1,.9))+np.array((0,1.5,0))],np.array((0,-1.,0)),w_trunk,.6)
    for s in (1,-1):
        def P(a,y,o=.35): return f(s*a,y,o)
        for (a0,a1,y0,y1,yf) in ((33,62,80.5,93,89.5),(34,62,113,122.5,119.6)):
            F.slab([P(a0,y0),P(a1,y0),P(a1,y1),P(a0,y1)],1.0,P((a0+a1)/2,y0)-np.array((0,y0,-3)),mat,w_trunk,1.05)
            F.slab([P(a0-1.5,yf,1.2),P((a0+a1)/2,yf-1.5,1.35),P(a1+1.5,yf,1.2),P(a1+1.5,y1+1,.4),P(a0-1.5,y1+1,.4)],.75,P((a0+a1)/2,y0)-np.array((0,y0,-3)),mat,w_trunk,1.12)
        # a shoulder seam: the yoke
    return f
def collar(F,mat='top'):
    # the neckline, from the throat round to the nape: (x, y, z), then the standing edge, then the fold's outer edge
    base=[(4.6,133.0,9.6),(6.9,135.8,6.2),(8.6,138.0,1.2),(8.4,139.4,-4.0),(5.6,140.2,-8.4),(0,140.4,-10.2)]
    top=[(6.3,136.4,8.6),(7.4,141.2,5.0),(8.2,143.6,.2),(7.8,144.6,-4.6),(5.0,145.0,-8.6),(0,145.2,-9.8)]
    fold=[(9.4,129.8,11.6),(12.4,134.2,8.2),(12.2,138.4,.6),(11.2,139.4,-6.2),(7.2,140.0,-11.6),(0,140.2,-13.4)]
    for s in (1,-1):
        m=np.array((s,1,1)); b,t,o=[[np.array(p)*m for p in r] for r in (base,top,fold)]; c=np.array((0,138,-1.))
        for i in range(5):
            q=[b[i],b[i+1],t[i+1],t[i]]; F.add(mat,q,c-sum(q)/4,w_chest,.78)
            q=[t[i],t[i+1],o[i+1],o[i]]; F.add(mat,q,sum(q)/4-c+np.array((0,2,0)),w_chest,1.08)
            F.add(mat,[q[3],q[2],q[2]*.97+np.array((0,140*.03-.6,0)),q[3]*.97+np.array((0,140*.03-.6,0))],np.array((0,-1.,0)),w_chest,.6)
        F.both(mat,[b[0],t[0],o[0]],np.array((-s*.5,.2,1.)),w_chest,1.1)
def shirt(F,mat='shirt',under='skin'):
    f=shell([(80,15.4,10.3,-9),(92,14.4,9.7,-9),(104,14,9.4,-9),(117,15.8,10.0,-9),(127,16.4,9.5,-9),(133,14,7.4,-9),(137.4,8,4.6,-9)])
    ys=[79.5,81.5,90,98,107,116,124,131,136.6]; cols=[-44,-23,0,23,44]; r=[]
    for i,y in enumerate(ys):
        r.append([f(a*(1 if y<130 else 1.25),y-(1.4 if y>136 and abs(a)<30 else 0)+(rng.uniform(-1,1) if 1<i<7 else 0),rng.uniform(-.5,.35) if 0<i<7 else 0) for a in cols])
    F.loft(r,mat,w_trunk,closed=False,tone=lambda a,c:.9 if a==0 else 1.,axis=lambda a:np.array((0,ys[a],-6.)))
    # the neckband: a flat ring that stands up a little round the neck
    ring=[np.array(p) for p in ((0,134.6,6.9),(4.6,135.6,5.9),(7.2,137.6,1.6),(7.2,138.8,-4),(4.6,139.6,-8),(0,139.8,-9.4))]
    for s in (1,-1):
        for i in range(5):
            a,b=ring[i]*np.array((s,1,1)),ring[i+1]*np.array((s,1,1)); u=np.array((.86,1,.84)); up=np.array((0,.9,0))
            F.add(mat,[a,b,b*u+up,a*u+up],np.array((0,1,.6)),w_neck if 0 else w_chest,.9)
            lo=np.array((1.35,1,1.12)); F.add(mat,[a,b,b*lo-np.array((0,2.4,0)),a*lo-np.array((0,2.4,0))],np.array((s*.2,1,1.)),w_chest,1.)
def neck(F,mat='skin',thin=1.):
    # (y, half width, front z, back z); the two cords and the throat are planes of their own
    rows=[(133.5,8.0,4.8,-9.4),(138.2,5.9*thin,3.9,-8.4),(142.5,5.4*thin,3.7,-7.2),(146.6,5.6*thin,4.8,-6.2),(149,5.9*thin,3.6,-5.4)]
    pts=[(0,1.02),(.42,.93),(.86,.45),(1.,-.15),(.72,-.82),(0,-1.)]
    rings=[]
    for y,hw,zf,zb in rows:
        m,d=(zf+zb)/2,(zf-zb)/2; h=[np.array((x*hw,y,m+z*d)) for x,z in pts]
        rings.append(h+[p*np.array((-1,1,1)) for p in h[1:-1]][::-1])
    F.loft(rings,mat,w_neck,tone=lambda a,c:.97 if a<2 else .93)
def tube(F,rows,n,axis,mat,w,s=1,tone=1.,phase=0,skip=None,cap=(0,0)):
    """rows: (along, off1, off2, r1, r2, fold): along x for an arm, y for a leg; fold pushes every other point out and in"""
    rings=[]
    for i,(t,o1,o2,r1,r2,fo) in enumerate(rows):
        r=[]
        for c in range(n):
            a=2*np.pi*(c+.5+phase)/n; k=fo*((1 if (c+i)%2 else -1)*rng.uniform(.1,1.1)+rng.uniform(-.35,.35)); g=1.3*min(fo*2,1)*np.sin(a+i*2.1+s)+rng.uniform(-.6,.6)*min(fo*2,1)
            u,v=(r1+k)*np.cos(a),(r2+k)*np.sin(a); al=t+g*(fo>.1)
            r.append(np.array((s*al,o1+v,o2+u)) if axis=='x' else np.array((s*o1+s*u,al,o2+v)))
        rings.append(r)
    F.loft(rings,mat,w,tone=tone,skip=skip)
    if cap[0]: F.cap(rings[0],rings[0][0]*0+np.array((-s,0,0) if axis=='x' else (0,1,0)),mat if not callable(mat) else mat(0,0),w,.7)
    if cap[1]: F.cap(rings[-1],np.array((s,0,0) if axis=='x' else (0,-1,0)),mat if not callable(mat) else mat(len(rows)-2,0),w,.7)
    return rings
SLEEVE=[(9,-1.6,.4,7.4,4.6,0),(15,-2.0,.2,7.9,6.0,.1),(21,-1.1,.1,7.6,6.7,.2),(28,-.5,0,7.0,6.5,.35),(35,-.3,0,6.7,6.2,.3),(39.5,-.2,-.2,6.7,6.2,.55),(43,-.1,-.6,6.5,6.2,.65),(46.5,-.1,-.3,6.7,6.2,.55),(53,-.1,0,6.3,5.8,.35),(59,-.1,0,5.7,5.4,.45),(62.4,0,0,5.3,5.0,.3)]
def sleeve(F,s,mat='top'):
    b=lambda r:[(x,a+132.8,c-6.2,d,e,f) for x,a,c,d,e,f in r]
    tube(F,b(SLEEVE),8,'x',mat,w_arm,s)
    tube(F,b([(61.8,0,0,5.0,4.7,0),(62.0,0,0,5.7,5.4,0),(66.6,0,0,5.4,5.1,0),(66.7,0,0,4.0,3.6,0)]),8,'x',mat,w_arm,s,tone=1.08)
def hand(F,s,mat='hand',thin=1.,claw=0):
    y0,z0=132.8,-6.; w=lambda p:(side(p[0])+'Hand',side(p[0])+'Hand',0.)
    def box(rows,m=mat,tone=1.,cap=1):
        rings=[]
        for x,y,z,hy,hz,tw in rows:
            rings.append([np.array((s*x,y0+y+a*hy+b*tw,z0+z+b*hz)) for a,b in ((1,.55),(.35,1),(-.8,.8),(-1,0),(-.8,-.8),(.35,-1),(1,-.55))])
        F.loft(rings,m,w,tone=tone)
        if cap: F.cap(rings[-1],np.array((s,0,0)),m,w,.95)
    box([(65.6,0,0,2.1,3.0,0),(69.6,.1,.1,1.9,3.2,0),(73.6,.2,.4,1.7,4.3,.1),(77.6,-.1,.2,1.35,4.3,.1)],cap=1)
    def finger(x,z,l,r,drop,tone=1.):
        pts=[(x,0.,1.),(x+l*.46,-drop*.35,.96),(x+l*.78,-drop*.8-claw*.5,.86),(x+l,-drop*1.35-claw*1.4,.6)]
        rings=[[np.array((s*px,y0+py+a*r*k*.95,z0+z+b*r*k)) for a,b in ((1,.5),(0,1),(-1,.5),(-1,-.5),(0,-1),(1,-.5))][:6] for px,py,k in pts]
        F.loft(rings,mat,w,tone=tone); F.cap(rings[-1],np.array((s,-.5,0)),mat,w,tone)
    for z,l,r,d in ((3.35,7.0,1.02*thin,2.0),(1.15,8.0,1.06*thin,2.4),(-1.05,7.5,1.0*thin,2.6),(-3.15,6.0,.9*thin,2.8)): finger(77.2,z,l,r,d,1.0)
    a=[(69.0,-.3,2.6,1.35),(72.6,-1.0,5.4,1.35),(76.0,-1.9,6.7,1.1),(78.8,-2.7,7.0,.65)]
    rings=[[np.array((s*(x+b*.5*r),y0+y+a_*r,z0+z+b*r)) for a_,b in ((1,.4),(.2,1),(-1,.4),(-.8,-.6),(.6,-.9))] for x,y,z,r in a]
    F.loft(rings,mat,w); F.cap(rings[-1],np.array((s,0,.3)),mat,w)
LEG=[(92,6.8,-.8,6.2,7.4,0),(84,8.4,-.8,7.4,9.2,.2),(77,8.6,-.4,8.5,9.8,.3),(68,8.4,0,7.7,8.7,.35),(59,8.3,.2,7.0,7.8,.3),(53,8.2,.4,6.6,7.3,.5),(49,8.2,.6,6.7,7.4,.7),(45,8.2,.1,6.4,7.1,.6),(38,8.2,-.6,6.3,7.2,.3),(30,8.2,-1.3,6.1,6.8,.4),(24.5,8.2,-1.7,6.0,6.6,.75),(20.5,8.2,-2.1,6.4,6.9,.8),(16.8,8.2,-2.4,6.1,6.8,.6),(13.4,8.2,-2.6,6.9,7.6,.3),(12.2,8.2,-2.6,6.7,7.4,0)]
def trousers(F,s,mat='jeans',rows=LEG,**k):
    rings=tube(F,rows,8,'y',mat,w_leg,s,**k)
    c=sum(rings[-1])/8
    for i in range(8):
        a,b=rings[-1][i],rings[-1][(i+1)%8]; F.add('dark',[a,b,c+(b-c)*.6+np.array((0,1.5,0)),c+(a-c)*.6+np.array((0,1.5,0))],np.array((0,-1.,0)),w_leg)
    return rings
def seat(F,mat='jeans'):
    f=shell([(72,5,5.5,-7),(77,14.6,9.4,-11.4),(84,14.6,8.8,-10.6),(93,13.0,7.6,-9.4)])
    r=[[f(a,y) for a in range(0,360,30)] for y in (72.5,77,84,93)]
    F.loft(r,mat,w_trunk); F.cap(r[0],np.array((0,-1.,0)),mat,w_trunk,.8)
def boot(F,s,mat='boot',sole='sole'):
    x=8.4
    # sections from the heel to the toe: (z, half width, top y, narrower at the top)
    sec=[(-10.0,3.0,9.0,.75),(-7.6,4.5,12.0,.8),(-2.0,4.9,13.0,.8),(2.6,4.8,11.0,.62),(6.6,5.2,8.2,.55),(10.8,5.5,6.6,.6),(14.8,4.9,5.6,.62),(17.6,3.0,4.0,.7)]
    r=[]
    for z,hw,t,k in sec:
        zz=z; r.append([np.array((s*(x+a*hw),y,zz)) for a,y in ((-1.,2.4),(-1.,2.4+(t-2.4)*.5),(-k,t),(-k*.0+.0,t+.45),(k,t),(1.,2.4+(t-2.4)*.5),(1.,2.4))])
    F.loft(r,mat,w_boot,closed=False,tone=lambda a,c:.93 if a>=6 else 1.05 if a==4 else 1.,axis=lambda a:np.array((s*x,3.,(sec[a][0]+sec[a+1][0])/2)))
    F.add(mat,r[0],np.array((0,0,-1.)),w_boot); F.add(mat,r[-1],np.array((0,.2,1.)),w_boot)
    # the shaft up into the trousers
    tube(F,[(19,8.2,-2.6,4.8,5.6,0),(12,8.3,-3.0,4.9,6.0,0),(8,8.4,-3.2,4.6,6.4,0)],8,'y',mat,w_boot,s)
    # the sole: heel and front, standing out all round
    for zs,y0 in (([(-10.9,2.8),(-8.4,4.7),(-2.5,5.2)],0.),([(-2.5,4.9),(6,5.5),(10.8,6.0),(15.2,5.4),(18.6,3.2)],.0)):
        o=[np.array((s*(x-hw),0,z)) for z,hw in zs]+[np.array((s*(x+hw),0,z)) for z,hw in zs[::-1]]; c=sum(o)/len(o); up=np.array((0,2.7,0))
        n=len(o)
        for i in range(n):
            a,b=o[i],o[(i+1)%n]; F.add(sole,[a,b,b+up,a+up],(a+b)/2-c,w_boot); F.add(sole,[c+up,a+up,b+up],np.array((0,1.,0)),w_boot,1.1); F.add(sole,[c,a,b],np.array((0,-1.,0)),w_boot,.7)
    for z,y in ((3.6,10.75),(5.6,9.35),(7.4,8.35)):
        F.slab([np.array((s*(x-2.6),y-.15,z-.45)),np.array((s*(x+2.6),y-.15,z-.45)),np.array((s*(x+2.6),y-.75,z+.45)),np.array((s*(x-2.6),y-.75,z+.45))],.35,(0,1,.6),'lace',w_boot,1.,.05)
# ---- the head and its hair
TONE=dict(skin='skin',beard='beard',lip='lip',ear='skin',back='skin',white='white',iris='iris',pupil='pupil',lash='lash',brow='hair')
def head(F,V=H.V,FF=H.F,strength=.6):
    for r,t,p,out in H.polys(V,FF):
        for s in (1,-1):
            m=np.array((s,1,1)); F.add(TONE[r],[a*m+HEAD for a in p],out*m,w_head,1+(t-1)*strength)
def lock(F,root,tip,wide,up,mat='hair',tone=1.,rise=1.1):
    """a tuft: a ridge from the root to a point, two planes on each side"""
    a,b=np.array(root,float),np.array(tip,float); u=np.array(up,float); u/=np.linalg.norm(u); d=b-a; x=np.cross(d,u); x/=np.linalg.norm(x)
    m=a+d*.45; L,R=m+x*wide,m-x*wide; r=m+u*rise; l0,r0=a+x*wide*.7,a-x*wide*.7; t=a+u*rise*.6
    for q,o,k in (([t,r,L,l0],u+x,1.03),([t,r0,R,r],u-x,.97),([r,b,L],u+x,1.),([r,R,b],u-x,.94),([L,b,R],-u,.7),([l0,L,R,r0],-u,.7),([t,l0,r0],-d,.9)):
        F.add(mat,[p+HEAD for p in q],o,w_head,tone*k)
def hair(F,V=H.V,mat='hair',grow=1.25,locks=True,recede=0):
    c=np.array((0,11,-1.)); names='crown top topa hla hl temh sidt sid bs bb bm ts tb tem ns1 nb1 nm earf'.split()
    o={}
    for n in names:
        p=np.array(V[n],float); d=p-c; o[n]=p+d/np.linalg.norm(d)*grow
    # the hairline: a widow's peak, bare temples, sideburns in front of the ears
    o['hl']=np.array((0,18.7,9.1)); o['pk']=np.array((1.9,19.5,8.9)); o['hla']=np.array((4.9,20.2,7.0)); o['temh']=np.array((7.3,17.6,5.2)); o['tem']=np.array((8.05,14.0,4.2)); o['sb']=np.array((8.35,10.2,3.0)); o['sbb']=np.array((8.3,9.4,1.3)); o['ear0']=np.array((8.6,12.6,.4)); o['ear1']=np.array((9.2,13.6,-2.4)); o['ear2']=np.array((8.6,9.8,-4.6))
    if recede: o['hl']=np.array((0,21.6,6.0)); o['pk']=np.array((2.0,21.9,5.4)); o['hla']=np.array((4.6,21.4,3.6)); o['temh']=np.array((7.2,18.8,1.6)); o['tem']=np.array((8.2,14.6,2.4))
    o['topa'][1]+=.5; o['top'][1]+=.7; o['crown'][1]+=.4
    o['ns1']=np.array((7.5,6.0,-4.6)); o['nb1']=np.array((4.9,4.6,-8.2)); o['nm']=np.array((0,4.2,-9.4))
    faces='hl pk topa top|pk hla topa|crown top topa sidt|topa hla temh sidt|temh tem sid sidt|tem ear0 sid|tem sb ear0|sb sbb ear0|sid ear0 ear1|sid ear1 bs|ear1 ear2 bs|bs ear2 ns1|sidt sid bs ts|crown sidt ts tb|ts bs bb|ts bb bm tb|bs ns1 nb1 bb|bb nb1 nm bm'.split('|')
    for i,f in enumerate(faces):
        for s in (1,-1):
            m=np.array((s,1,1)); q=[o[n]*m for n in f.split()]; F.add(mat,[p+HEAD for p in q],sum(q)/len(q)-c,w_head,1+.05*((i*7+(s>0)*3)%5-2)/2)
    edge='hl pk hla temh tem sb sbb ear0'.split()
    for s in (1,-1):
        for a,b in zip(edge,edge[1:]):
            m=np.array((s,1,1)); p,q=o[a]*m,o[b]*m; i=lambda v:v+(c-v)/np.linalg.norm(c-v)*1.5
            F.add(mat,[p,q,i(q),i(p)] if 0 else [p+HEAD,q+HEAD,i(q)+HEAD,i(p)+HEAD],np.array((0,-.8,.9)) if a!='sbb' else np.array((0,-1.,0)),w_head,.72)
    if not locks: return
    # tufts, not the same on both sides: root, tip, half width, the way it lifts
    L=[((-3.4,21.8,4.2),(-4.6,18.3,9.3),1.7),((-.6,22.4,4.4),(-1.4,18.0,10.3),1.8),((2.0,22.4,4.0),(2.9,18.6,9.9),1.7),((4.4,21.6,3.2),(6.1,18.0,7.9),1.6),((.8,23.2,2.0),(.8,19.9,10.2),1.9),((-2.2,23.2,1.2),(-3.6,21.3,8.2),1.9),((3.2,23.0,.4),(5.0,21.0,6.6),1.9),
       ((0,24.4,-2.0),(1.6,24.6,4.0),2.2),((-3.6,23.4,-2.6),(-6.0,22.4,2.8),2.0),((3.8,23.4,-3.0),(6.8,21.9,1.8),2.0),((0,23.6,-5.4),(-2.2,22.9,-10.4),2.2),((3.6,22.4,-5.8),(5.0,20.4,-10.2),2.0),((-3.6,22.4,-6.0),(-5.6,20.0,-9.8),2.0)]
    for s in (1,-1):
        L+=[((s*6.9,19.6,1.6),(s*8.9,14.9,3.4),1.6),((s*7.4,20.2,-1.8),(s*10.0,15.2,-1.2),1.9),((s*7.4,19.6,-5.0),(s*10.0,14.0,-5.8),1.9),((s*8.2,15.4,-3.4),(s*9.6,9.8,-5.2),1.6),((s*6.2,17.0,-8.4),(s*7.2,10.8,-9.4),1.9),((s*7.2,12.2,-6.4),(s*7.7,6.0,-6.8),1.6),((s*4.0,12.0,-9.6),(s*4.6,4.4,-9.8),1.9),((s*8.1,13.8,3.2),(s*8.5,9.0,2.6),.95)]
    L+=[((0,18.6,-10.0),(.8,11.6,-11.8),2.1),((0,12.4,-10.4),(-.6,3.6,-10.0),1.9)]
    for i,(a,b,w) in enumerate(L):
        jit=np.array((((i*37)%7-3)*.13,((i*53)%7-3)*.15,((i*29)%7-3)*.1)); m=(np.array(a)+np.array(b))/2-c
        lock(F,a,np.array(b)+jit,w,m,mat,.95+.03*(i%5))
# ---- a dead one: the same bones and cuts, gone hollow, in torn clothes
def noise(p,f,seed):
    """smooth, 0 to 1, about .5"""
    v=0.
    for i in range(4):
        r=np.random.RandomState(seed*31+i); d=r.normal(size=3); d/=np.linalg.norm(d); v+=np.sin((np.array(p)@d)*f*(.7+.25*i)+r.uniform(0,6.28))
    return min(max(.5+v*.22,0),1)
def dead_head():
    V=dict(H.V)
    def mv(n,x=0,h=0,z=0): a=V[n]; V[n]=(a[0]+x,a[1]+h,a[2]+z)
    for n in 'q3 q4'.split(): mv(n,-.95,.1,-.9)          # hollow cheeks under the bone
    mv('ck',.1,.1,.35); mv('cko',.25,.2,.3); mv('zyg',.2)
    for n in 'tem temb'.split(): mv(n,-.55)
    for n in 'l1 l2 l3 el1 el2 ei'.split(): mv(n,0,-.15,-.45)
    for n in 'eu1 eu2 eo'.split(): mv(n,0,-.2,-.5)
    for n in 'u0 u1 u2 u3'.split(): mv(n,0,.1,-.55)
    for n in 'nb nt nw nc'.split(): mv(n,-.2,0,-.35)
    mv('tip',0,.2,-.8); mv('sept',0,.4,-.6)
    # the jaw hangs open and a little to the back
    for n in 'seam lm mc'.split(): pass
    for n,d in dict(lipb=3.0,lb=2.9,dent=3.0,chin=3.0,chinb=3.0,cs=2.9,cb=2.8,q2=1.8,jm=1.8,jmb=1.7,jawc=.5,jawb=.4).items(): mv(n,0,-d,-d*.33)
    FF=[f for f in H.F if f[2] not in ('seam lipb lb lm','lm lb mc')]
    return V,FF
def zombie():
    F=Fig(); V,FF=dead_head(); c=np.array((0,9.5,1.))
    sink={'q1 q2 q3':.35,'cko q3 q4':.6,'ck q3 cko':.5,'q3 q2 jm':.5,'q3 jm q4':.65,'el1 l1 l2 el2':.8,'el2 l2 l3 eo':.8,'ei ns l1 el1':.75,'u1 eu1 eu2 u2':.7,'brm u1 u2':.75,'bri u0 u1 brm':.8,'brm u2 u3 bro':.7,'u2 eu2 eo u3':.75,'u0 ei eu1 u1':.75,'nr ns ei':.6,'u0 nr ei':.6,'tem bro temb':.35,'temb zyg earf':.2}
    gore={'phil lipt lp':.55,'phil lp mc q1':.35,'q1 mc q2':.4,'lipb dent lb':1.,'lb dent cs':1.,'lb cs q2 mc':.8,'dent chin cs':1.,'chin chinb cb cs':.9,'chinb throat cb':.6,'q2 cs jm':.3}
    eyes={}
    for (r,t,p,out),n in zip(H.polys(V,FF),[f[2] for f in FF]+['']*999):
        if r=='brow' : continue
        for s in (1,-1):
            m=np.array((s,1,1)); g=gore.get(n,0)*(1 if s>0 else .75)
            mat={'white':'white','iris':'white','pupil':'iris','lash':'dark','lip':'lip'}.get(r,'skin')
            F.add(mat,[a*m+HEAD for a in p],out*m,w_head,1,g,sink.get(n,0)*.8)
    # the open mouth: a dark hollow, two rows of teeth
    P=lambda n,s=1:np.array(V[n],float)*np.array((s,1,1))
    back=np.array((0,2.2,5.2))
    ring=[P('seam'),P('lm'),P('mc'),P('lb'),P('lipb'),P('lb',-1),P('mc',-1),P('lm',-1)]
    for i in range(8): F.add('dark',[ring[i]+HEAD,ring[(i+1)%8]+HEAD,back+HEAD],np.array((0,0,1.)),w_head,1,.35)
    up=[(-2.1,3.75,8.9),(-1.3,3.75,9.65),(0,3.8,9.9),(1.3,3.75,9.65),(2.1,3.75,8.9)]
    for i in range(4):
        for y,h,z,d in ((0,-.95-.12*(i%2),0,0),(-3.4,.75+.15*((i+1)%2),-1.0,.3)):
            if y<0 and i==1: continue
            a,b=[np.array(up[k])+np.array((0,y+(.25 if y<0 else .1),z)) for k in (i,i+1)]; g=(b-a)*.05
            F.add('white',[a+g+HEAD,b-g+HEAD,b-g+np.array((0,h,-.1))+HEAD,a+g+np.array((0,h,-.1))+HEAD],np.array((0,0,1.)),w_head,1,.0,.5)
    # what is left of the hair: a thin cap set back from the brow, and lank ends hanging from it
    hair(F,V,'hair',.55,False,recede=1.)
    for i,(a,b,w) in enumerate([((6.6,18.6,1.0),(8.9,10.4,4.6),1.5),((7.8,16.4,-1.6),(9.6,7.0,-1.0),1.7),((7.8,13.0,-4.6),(9.2,3.0,-4.6),1.8),((6.0,11.0,-8.0),(6.8,.6,-8.6),2.2),((2.2,11.0,-9.6),(2.6,-.6,-10.0),2.4),((-2.4,11.4,-9.6),(-3.0,.8,-10.2),2.4),((-6.0,11.0,-7.6),(-7.4,2.4,-7.8),2.2),((-7.8,14.6,-3.6),(-9.4,5.6,-3.4),1.8),((-7.2,17.6,.2),(-9.2,9.4,2.6),1.6),((-2.4,21.8,3.0),(-4.6,15.4,9.6),1.3),((2.0,22.6,2.2),(4.2,17.6,8.6),1.1),((-4.0,21.0,-5.0),(-5.6,16.4,-10.0),2.2),((3.4,21.4,-5.6),(3.6,15.6,-11.0),2.3)]):
        lock(F,a,b,w,(np.array(a)+np.array(b))/2-np.array((0,11,-1.)),'hair',1.,.55)
    neck(F,'skin',.88)
    # a torn shirt over a thin trunk
    f=shell([(76,18.2,12.2,-13.6),(84,17.0,11.4,-12.8),(96,14.6,9.8,-11.6),(106,14.8,9.4,-12.6),(117,16.8,10.0,-14.6),(126,17.8,9.8,-15.2),(131.5,17.4,8.6,-14.6),(136,13.0,6.0,-12.6),(139.5,7.0,4.0,-10.4)])
    cols=[0,22,45,68,92,118,145,180]; A=cols+[-a for a in cols[1:-1]][::-1]; n=len(A)
    ys=[80,84,91,98,105,112,119,126,131.5,136,139.5]; r=[]
    for i,y in enumerate(ys):
        e=[(-5.,1.5,-3.5,2.,-4.,.5,-6.,1.,-3.,3.,-5.,1.,-2.,2.5)[c%14] for c in range(n)] if i==0 else [rng.uniform(-1.8,1.8)*(1<i<8) for _ in A]
        r.append([f(a,y+(d if i==0 else d*.7),rng.uniform(-.6,.5) if 0<i<8 else .4*(i==0)) for a,d in zip(A,e)])
    # blood ran from the mouth down the chest, and out of the tears
    tears=[np.array((8.5,107,8.)),np.array((-9.5,96,7.5))]
    def stain(p):
        run=(1-ss(1.5,8.5,abs(p[0]+.8+3*(noise(p,.12,5)-.5))))*ss(-1,4,p[2])*ss(86,106,p[1])*(1.3-.75*noise(p,.45,9))
        return min(1,max([run]+[.95*(1-ss(3,9.5,np.linalg.norm(p-t))) for t in tears]))
    grime=lambda p:min(1,.05+.75*ss(.5,.85,noise(p,.2,3))+.35*(1-ss(80,96,p[1])))
    hole={(4,1):(0,1),(3,12):(0,1),(5,1):(1,),(8,3):(0,1)}
    ax=lambda m:m-np.array((0,m[1],-2.))
    for a in range(len(ys)-1):
        for c0 in range(n):
            d=(c0+1)%n; q=[r[a][c0],r[a][d],r[a+1][d],r[a+1][c0]]; m=sum(q)/4
            if (a,c0) in hole:
                # a ragged tear: strips of cloth left at the corners
                e=m-ax(m)/np.linalg.norm(ax(m))*1.0
                for i in range(4):
                    u,v=q[i],q[(i+1)%4]; F.add('top',[u,v,(u+v)/2+(e-(u+v)/2)*(.16 if i%2 else .3)],ax(m),w_trunk,1,.95,.3)
                continue
            F.add('top',q,ax(m),w_trunk,1,stain,grime)
            if a==0: F.add('top',q,-ax(m),w_trunk,1,0,1)
    # what the tears show: ribs
    for t,sg in ((0,1),(1,-1)):
        y0=float(tears[t][1]); R=[]
        for i in range(10): R.append([f(sg*a,y0-10+i*2.4-abs(a-36)*.04,-1.3+(.45 if i%2 else -.45)) for a in (-6,14,34,54,74,94)])
        F.loft(R,'skin',w_trunk,closed=False,axis=lambda a:np.array((0,100.,-2.)))
    F.f=[(m,t,q,w,([.42+.35*noise(p,.6,71) for p in q] if m=='skin' and all(84<p[1]<121 and abs(p[0])<20 for p in q) else bl),([.45]*len(q) if m=='skin' and all(84<p[1]<121 and abs(p[0])<20 for p in q) else d)) for m,t,q,w,bl,d in F.f]
    seat(F,'jeans')
    skinned=lambda p:.15+.5*ss(.55,.9,noise(p,.3,17))
    for s in (1,-1):
        # sleeves torn off at different lengths, thin arms in them
        b=lambda R:[(x,a+132.8,c0-6.2,d,e,fo) for x,a,c0,d,e,fo in R]
        cut=4 if s>0 else 8
        rows=[(x,o,p,u*.93,v*.93,fo*1.2) for x,o,p,u,v,fo in SLEEVE[:cut]]
        def part(fn,bl,di):
            st=len(F.f); v=fn(); F.f[st:]=[(m,t,q,w,[bl(p) for p in q],[di(p) for p in q]) for m,t,q,w,_,_ in F.f[st:]]; return v
        sleeve_dirt=lambda p:.15+.7*ss(.45,.8,noise(p,.25,21))
        def rags():
            R=tube(F,b(rows),8,'x','top',w_arm,s); last=R[-1]; mid=sum(last)/8
            rag=[p+np.array((s*(3.6 if i%2 else .6)*(1 if i%3 else 1.5),0,0)) for i,p in enumerate(last)]
            for i in range(8): F.both('top',[last[i],last[(i+1)%8],rag[(i+1)%8],rag[i]],(last[i]+last[(i+1)%8])/2-mid,w_arm)
        part(rags,lambda p:.8*ss(.72,.95,noise(p,.3,33)),sleeve_dirt)
        ARM=[(20,-.8,0,4.6,4.8,0),(28,-.6,0,4.5,4.3,.1),(36,-.2,0,3.9,3.7,.1),(42,0,-.3,3.7,3.9,.15),(45,0,-.6,4.1,4.0,.15),(50,0,0,4.2,3.8,.1),(58,0,0,3.4,3.0,.1),(65,0,0,2.7,2.3,0),(66.4,0,0,2.8,2.1,0)]
        def limb(): tube(F,b(ARM),7,'x','skin',w_arm,s); hand(F,s,'hand',.86,1.2)
        part(limb,lambda p:min(1,1.0*ss(60,80,abs(p[0]))*(.45+.8*noise(p,.5,41))+.9*ss(.74,.9,noise(p,.28,43))),skinned)
        LG=[(y,o,p,u*.9,v*.9,fo*1.2) for y,o,p,u,v,fo in LEG]
        # one knee is out, one leg ends in rags above the boot
        gone=lambda a,c0:s<0 and (a,c0) in ((4,1),(5,1),(5,2),(6,1))
        if s>0: LG=LG[:11]
        mud=lambda p:min(1,.1+.55*ss(.5,.85,noise(p,.17,51))+.75*(1-ss(10,46,p[1])))
        def legs():
            k0=[(66,8.3,.2,4.9,5.2,0),(52,8.2,1.0,5.2,5.6,.1),(47,8.2,.8,5.1,5.4,.15),(40,8.2,-.8,4.6,5.4,.1),(28,8.2,-1.6,4.2,5.2,.1),(16,8.2,-2.4,3.2,3.8,0),(9,8.2,-2.8,3.4,4.0,0)]
            if s>0: k0=[(y,o,p-.3,u*.8,v*.8,0) for y,o,p,u,v,_ in k0]
            tube(F,k0,7,'y','skin',w_leg,s); R=tube(F,LG,8,'y','jeans',w_leg,s,skip=gone); last=R[-1]; mid=sum(last)/8
            if s>0:
                rag=[p-np.array((0,(4.2 if i%2 else .8)*(1 if i%3 else 1.4),0)) for i,p in enumerate(last)]
                for i in range(8): F.both('jeans',[last[i],last[(i+1)%8],rag[(i+1)%8],rag[i]],(last[i]+last[(i+1)%8])/2-mid,w_leg)
        knee=np.array((-8.2,50,8.))
        part(legs,lambda p:max(.9*(1-ss(4,10,np.linalg.norm(p-knee))),.8*ss(.8,.95,noise(p,.2,57))),mud)
        part(lambda:boot(F,s),lambda p:0,lambda p:.35+.5*noise(p,.2,61))
    return F
def survivor():
    F=Fig(); seat(F)
    shirt(F); jacket(F); collar(F); neck(F)
    for s in (1,-1): sleeve(F,s); hand(F,s); trousers(F,s); boot(F,s)
    head(F); hair(F)
    return F
COL=dict(skin=(192,148,120),hand=(184,140,112),beard=(146,112,92),lip=(164,112,95),white=(192,186,174),iris=(84,64,48),pupil=(26,22,22),lash=(58,42,36),hair=(74,57,47),
 top=(66,74,56),trim=(62,69,53),lining=(52,50,44),shirt=(142,138,132),jeans=(70,84,102),boot=(92,68,54),sole=(56,48,42),lace=(60,48,40),dark=(34,30,30),wound=(112,34,28),teeth=(196,188,158),torn=(160,120,100))
def pose(F,drop=74,bend=12,fwd=0,look=0):
    """the points with the arms down, as the game's skinning does it"""
    def R(ax,d):
        a=np.radians(d); c,s=np.cos(a),np.sin(a); return {'z':np.array([[c,-s,0],[s,c,0],[0,0,1]]),'x':np.array([[1,0,0],[0,c,-s],[0,s,c]]),'y':np.array([[c,0,s],[0,1,0],[-s,0,c]])}[ax]
    M={n:(np.eye(3),np.zeros(3)) for n in NAMES}
    for sd,s in (('Left',1),('Right',-1)):
        A=R('x',-fwd)@R('z',-s*drop); o=j[sd+'Arm']; M[sd+'Arm']=(A,o-A@o)
        B=A@R('y',-s*bend); e=j[sd+'ForeArm']; ew=A@e+M[sd+'Arm'][1]; M[sd+'ForeArm']=(B,ew-B@e)
        C=B@R('x',-s*0); h=j[sd+'Hand']; hw=B@h+M[sd+'ForeArm'][1]; M[sd+'Hand']=(C,hw-C@h)
    T,Cc=[],[]
    for mat,t,p,w,bl,di in F.f:
        bl=sum(bl)/len(bl); di=sum(di)/len(di); bl=ss(.34,.66,bl)*.8; di=ss(.08,.62,di)
        q=[(M[a][0]@x+M[a][1])*(1-k)+(M[b][0]@x+M[b][1])*k for x,(a,b,k) in zip(p,w)]
        for i in range(1,len(q)-1): T.append((q[0],q[i],q[i+1])); c=np.array(COL[mat],float)*t; c=c+(np.array((82,66,42))-c)*di*.6; c=c+(np.array((92,18,14))-c)*bl; Cc.append(c)
    return np.array(T),np.array(Cc)
def show(F,name):
    from view import render
    from PIL import Image
    T,C=pose(F); print(name,'triangles',len(T),'vertices',sum(len(f[2]) for f in F.f))
    full=[render(T,C,y,center=(0,86,0),span=190,size=760) for y in (0,-35,-90,180)]
    bust=[render(T,C,y,center=(0,148,0),span=52,size=760,light=(-.45,.62,.64)) for y in (0,-38,38,-140)]
    o=Image.new('RGB',(760*4-4*240,1520//1)); 
    o=Image.new('RGB',(4*440+0,760+440))
    for i,im in enumerate(full): o.paste(im.crop((160,0,600,760)),(i*440,0))
    for i,im in enumerate(bust): o.paste(im.resize((440,440)),(i*440,760))
    o.save('../../build/shape/%s.png'%name)
    bust[1].save('../../build/shape/%s-bust.png'%name)
MATS=['skin','hand','beard','lip','white','iris','pupil','lash','hair','top','trim','lining','shirt','jeans','boot','sole','lace','dark']
def table(F,name):
    """points: 0.01 cm from the feet, two bones, the second's share, blood, dirt; faces: 3 or 4 points, material, tone in 1/100"""
    P={};pts=[];fc=[]
    for mat,t,p,w,bl,di in F.f:
        ids=[]
        for a,(u,v,k),b,d in zip(p,w,bl,di):
            rec=tuple(int(round(c*100)) for c in a)+(NAMES.index(u),NAMES.index(v),int(round(k*255)),int(min(max(b,0),1)*255),int(min(max(d,0),1)*255))
            if rec not in P: P[rec]=len(pts); pts.append(rec)
            ids.append(P[rec])
        while len(ids)>4: fc.append((*ids[:4],MATS.index(mat),int(round(t*100)))); ids=[ids[0]]+ids[3:]
        if len(ids)==3: ids=ids+[ids[0]]
        if len(ids)==4: fc.append((*ids,MATS.index(mat),int(round(t*100))))
    o='pub const %s_POINTS: [[i16; 8]; %d] = [\n'%(name,len(pts))
    rows=['[%s]'%', '.join(map(str,q)) for q in pts]
    o+=''.join('    '+', '.join(rows[i:i+4])+',\n' for i in range(0,len(rows),4))+'];\n'
    rows=['[%s]'%', '.join(map(str,q)) for q in fc]
    o+='pub const %s_FACES: [[u16; 6]; %d] = [\n'%(name,len(fc))+''.join('    '+', '.join(rows[i:i+6])+',\n' for i in range(0,len(rows),6))+'];\n'
    return o
def export(a,b,path):
    o='// Made by tools/planar-figures.sh; do not edit. The planar test pair (planar.rs builds the meshes from it).\n// A point: x, y, z in 0.01 cm (rest pose, from the feet), bone, second bone, the second one\'s share of 255, blood, dirt.\n// A face: its corners (the last is the first again for a triangle), material (planar.rs), tone in hundredths.\n'
    open(path,'w',newline='\n').write(o+table(a,'SURVIVOR')+table(b,'ZOMBIE'))
if __name__=='__main__':
    import sys,os
    a,b=survivor(),zombie(); here=os.path.dirname(os.path.abspath(__file__)); out=os.path.join(here,'..','..','build','shape'); os.makedirs(out,exist_ok=True)
    export(a,b,os.path.join(here,'..','..','world','worldlib','src','planardata.rs'))
    if '--picture' in sys.argv:
        os.chdir(here); show(a,'survivor')
        COL.update(skin=(142,152,132),hand=(142,152,132),lip=(120,66,62),white=(206,204,172),iris=(70,52,40),dark=(46,30,28),hair=(82,66,52),top=(134,132,126),jeans=(82,92,108),boot=(90,68,50),sole=(54,42,34),lace=(60,48,40))
        show(b,'zombie')
