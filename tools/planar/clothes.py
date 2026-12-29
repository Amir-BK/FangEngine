# The garments, packs and hats of the planar man and woman, each a figure of its own that body.py's exporter writes as a table. What replaces
# something (a jacket the T-shirt, shorts the trousers) is a whole garment; what is worn over it (vest, straps, pockets) follows the shell below.
import numpy as np, head as H, body as B
from body import Fig,shell,w_trunk,w_arm,w_leg,w_chest,w_head,ss,HEAD,TEE,HERS,LEG,tube
rng=B.rng
V3=lambda *a:np.array(a,float)
def grow(rows,d,hem=0):
    """a trunk that lies `d` outside another; less at the neck, where all of them end at the same collar"""
    o=[]
    for y,hw,zf,zb in rows:
        k=d*np.interp(y,[131,140],[1.,.45]); o.append((y,hw+k,zf+k,zb-k))
    y,hw,zf,zb=o[0]; return [(y-hem,hw-.2,zf-.2,zb+.2)]+o if hem else o
A=[0,20,42,66,92,118,146,180]; A=A+[-a for a in A[1:-1]][::-1]
YS=[80,81.6,89,97,104,111,118.5,125.5,131.5,136,140]
front=lambda a:max(np.cos(np.radians(a)),0)**1.5
SHOULDER=[(17.2,-2.2,1.8,5.6,5.8,0),(22.0,-0.8,0.6,5.8,5.4,.1),(27.5,-0.5,0,5.9,5.3,.2)]
further=lambda d:[(x+d*k,)+r for (x,*r),k in zip([(a[0],*a[1:]) for a in SHOULDER],(1.,.7,.3)) for r in [tuple(r)]]   # for a trunk that is wider
LONG=[(34,-.5,0,6.7,6.0,.3),(39,-.3,-.2,6.5,5.9,.5),(43,-.1,-.6,6.3,5.9,.6),(46.5,-.1,-.4,6.5,6.0,.5),(53,-.1,0,6.1,5.5,.35),(59,-.1,0,5.5,5.1,.4),(62.4,0,0,5.0,4.6,.2)]
def trunk(F,rows,mat,ys=YS,fold=.45,dip=3.6,low=2,w=w_trunk):
    """rings of a top with armholes: 14 points each, the last one the neckline"""
    f=shell(rows); R=[]
    for i,y in enumerate(ys):
        d=low<=i<7; a_=fold*(1 if i<6 else .55)
        R.append([f(a,y+(rng.uniform(-1.3,1.3) if d else 0),rng.uniform(-a_,a_) if d else 0)-V3(0,dip*front(a)*(i==10)+dip*.36*front(a)*(i==9),0) for a in A])
    F.loft(R,mat,w,tone=lambda a,c:.93 if a==0 else 1.,skip=lambda a,c:6<=a<=8 and c in (3,4,9,10),axis=lambda a:V3(0,ys[a],-2.))
    for k in range(14):   # the hem turned in
        p,q=R[0][k],R[0][(k+1)%14]; i=lambda v:v*V3(.9,1,.9)+V3(0,1.4,0); F.add('dark',[p,q,i(q),i(p)],V3(0,-1,0),w,1.)
    return f,R
def holes(R,s):
    f,m,k=(3,4,5) if s>0 else (11,10,9); return [R[9][m],R[9][f],R[8][f],R[7][f],R[6][f],R[6][m],R[6][k],R[7][k],R[8][k],R[9][k]]
def sleeves(F,R,rows,mat,thin=1.,wide=0.,cuff=None):
    key=lambda q:tuple(np.round(q,3))
    for s in (1,-1):
        hole=holes(R,s); edge={key(q) for q in hole}; w=lambda q:w_trunk(q) if key(q) in edge else w_arm(q); rings=[hole]
        def ring(x,oy,oz,rz,ry,fo,w_i):
            g=lambda:rng.uniform(-fo,fo)*1.5
            return [V3(s*(x+g()),132.8+oy+(ry*thin+w_i)*np.sin(a)+g(),-6.2+oz+(rz*thin+w_i)*np.cos(a)+g()) for a in np.radians(90-36*np.arange(10))]
        for idx,r in enumerate(rows):
            w_i=wide*(0.30 if idx==0 else 0.65 if idx==1 else 1.0)
            rings.append(ring(*r,w_i))
        F.loft(rings,mat,w)
        end=rings[-1]
        if cuff:
            C=[ring(*c,wide) for c in ((61.9,0,0,4.6,4.3,0),(62.2,0,0,5.2,4.9,0),(66.8,0,0,4.7,4.3,0))]; F.loft(C,cuff,w_arm); end=C[-1]
        m=sum(end)/10
        for i in range(10): u,v=end[i],end[(i+1)%10]; F.add('dark',[u,v,m+(v-m)*.7-V3(s*2.5,0,0),m+(u-m)*.7-V3(s*2.5,0,0)],V3(s,0,0),w_arm)
def neckline(F,R,mat,up=1.5,k=.86,tone=.86):
    c=V3(0,0,-2.); U=V3(k,1,k)
    for i in range(14):
        p,q=R[-1][i],R[-1][(i+1)%14]; g=lambda v:c+(v-c)*U+V3(0,up,0); quad=[p,q,g(q),g(p)]; m=sum(quad)/4
        F.add(mat,quad,V3(m[0],4,m[2]+2),w_chest,tone)
        F.add(mat,[g(p),g(q),g(q)*V3(.95,1,.95)-V3(0,2.4,0),g(p)*V3(.95,1,.95)-V3(0,2.4,0)],V3(-m[0],0,-2.-m[2]),w_chest,.6)
def band(F,f,y0,y1,off,mat,skip=0,tone=1.,w=w_trunk):
    """a band round the trunk: a hem, a belt; `skip` degrees left open in front"""
    a=[x for x in range(-180,180,24)] if not skip else list(np.linspace(skip,360-skip,15)); n=len(a)
    r=[[f(x,y,o) for x in a] for y,o in ((y0,off*.4),(y0,off),(y1,off),(y1,off*.2))]
    F.loft(r,mat,w,closed=not skip,tone=lambda i,c:tone*(.7 if i==0 else 1. if i==1 else 1.05),axis=lambda i:V3(0,(y0+y1)/2+(6 if i==0 else -6 if i==2 else 0),-2))
def plate(F,f,a0,a1,y0,y1,lift,mat,off=.2,tone=1.05,yt=None,w=w_trunk):
    """a pocket on the cloth between two angles and two heights"""
    m=(a0+a1)/2; q=[f(a0,y0,off),f(m,y0-.3,off),f(a1,y0,off),f(a1,y1,off),f(m,y1,off),f(a0,y1,off)]; o=f(m,(y0+y1)/2,3)-f(m,(y0+y1)/2)
    F.slab(q,lift,o,mat,w,tone)
# ---- tops
def jacket(her):
    F=Fig(); rng.seed(21); rows=grow(HERS if her else TEE,1.2); f,R=trunk(F,rows,'top',[78.5,80]+YS[2:],dip=3.0)
    sleeves(F,R,further(1.4)+LONG,'top',.9 if her else 1.,.75,'trim')
    band(F,f,77.6,83.4,.55,'trim')
    # the fly over the zip
    y=[83.4,92,101,110,119,127,133,136.4]; L=[f(-3,v,.75) for v in y]; Q=[f(9,v,.75) for v in y]; l=[f(-3.5,v,-.1) for v in y]; q=[f(10,v,-.1) for v in y]
    for i in range(7):
        F.add('top',[L[i],Q[i],Q[i+1],L[i+1]],V3(0,0,1),w_trunk,1.08); F.add('top',[Q[i],q[i],q[i+1],Q[i+1]],V3(1,0,0),w_trunk,.75); F.add('top',[L[i],l[i],l[i+1],L[i+1]],V3(-1,0,0),w_trunk,.75)
    for s in (1,-1):
        plate(F,f,s*27,s*58,112,121,1.0,'top'); plate(F,f,s*25.5,s*59.5,118.6,122.6,1.7,'top',tone=1.12)
        plate(F,f,s*30,s*64,86,97,1.0,'top'); plate(F,f,s*28.5,s*65.5,94,98.4,1.7,'top',tone=1.12)
    # a stand-up collar, open in front: a wall round the neck, its fold lying on the shoulders
    c=V3(0,0,-2.); ang=[14,34,62,92,122,152,180]; ang=ang+[360-a for a in ang[:-1]][::-1]
    e=shell([(136,9.6,7.0,-10.6),(147,8.8,6.4,-10.2)]); y0=lambda a:139.2-3.4*front(a); 
    foot=[e(a,y0(a)-1.6,.6) for a in ang]; inn=[e(a,y0(a)+4.4+.5*(1-front(a)),-.5) for a in ang]; top=[e(a,y0(a)+4.6+.5*(1-front(a)),.5) for a in ang]; out=[e(a,y0(a)-.9-.6*front(a),2.6) for a in ang]; und=[e(a,y0(a)-1.6-.6*front(a),.6) for a in ang]
    for i in range(12):
        for u,v,t,o in ((foot,inn,.6,-1),(inn,top,1.,2),(top,out,1.1,1),(out,und,.6,-2)):
            q=[u[i],u[i+1],v[i+1],v[i]]; m=sum(q)/4; d=V3(m[0],0,m[2]+2); F.add('trim',q,{-1:-d,1:d+V3(0,3,0),2:V3(0,1,0),-2:V3(0,-1,0)}[o],w_chest,t)
    for k,s in ((0,1),(12,-1)): F.both('trim',[foot[k],inn[k],top[k],out[k],und[k]],V3(-s*.6,0,1),w_chest,1.)
    neckline(F,R,'top',.6,.8)
    return F
def hoodie(her):
    F=Fig(); rng.seed(22); rows=grow(HERS if her else TEE,1.0); f,R=trunk(F,rows,'top',[79,80.5]+YS[2:],fold=.6,dip=4.4)
    sleeves(F,R,further(1.2)+LONG,'top',.92 if her else 1.,.7,'trim')
    band(F,f,78,83.6,.3,'trim')
    # the pouch: narrower above, open at the slanting sides
    q=[f(a,y,.15) for a,y in ((40,85),(0,84.6),(-40,85),(-40,91),(-24,99),(0,99.4),(24,99),(40,91))]; F.slab(q,1.2,V3(0,0,1),'top',w_trunk,1.05,.5,.72)
    # the hood lies on the back: a fat roll from the throat over the shoulders, hanging behind; the hollow in it is dark
    #   (angle from the front, the roll's inner foot, its crest, its outer edge)
    S=[((1.0,133.0,9.4),(1.6,136.4,9.4),(3.6,135.2,12.2),(3.0,130.6,12.6)),((5.6,135.8,6.6),(6.2,140.4,6.4),(9.8,139.4,8.6),(10.2,133.6,10.2)),((7.4,138.0,1.0),(8.4,143.4,.4),(12.4,142.2,.6),(13.8,135.6,1.4)),
       ((7.6,139.0,-5.0),(9.0,144.8,-6.4),(12.6,142.8,-9.4),(13.6,134.8,-10.6)),((4.8,139.0,-8.6),(6.2,144.2,-12.0),(8.4,140.0,-16.8),(8.6,130.2,-18.2)),((0,139.0,-9.6),(0,143.2,-13.4),(0,138.2,-19.0),(0,126.4,-19.4))]
    n=len(S); P=[[V3(*p) for p in r] for r in S]
    for s in (1,-1):
        m=V3(s,1,1)
        for i in range(n-1):
            a,b=P[i],P[i+1]
            for k,t,mat in ((0,.55,'top'),(1,1.1,'top'),(2,1.,'top')):
                q=[a[k]*m,b[k]*m,b[k+1]*m,a[k+1]*m]; g=sum(q)/4; d=V3(g[0],0,g[2]+2)
                F.add(mat,q,{0:-d,1:V3(0,1,0)+d*.02,2:d+V3(0,1.,0)}[k],w_chest,t+.03*((i+k)%2))
            q=[a[3]*m,b[3]*m,b[3]*m*V3(.75,1,.75)+V3(0,1,0),a[3]*m*V3(.75,1,.75)+V3(0,1,0)]; F.add('top',q,V3(0,-1,0),w_chest,.55)
        F.add('top',[p*m for p in P[0]],V3(-s,.2,.6),w_chest,.8)
        # its cords (weighted to BackSwing for secondary sway)
        for i,(u,v) in enumerate((((3.2,133.2,12.9),(3.7,126.0,12.2)),((3.7,126.0,12.2),(3.5,118.5,12.6)))):
            u,v=V3(*u)*m,V3(*v)*m; x=V3(.45,0,0); F.both('strap',[u-x,u+x,v+x,v-x],V3(0,0,1),B.w_back_swing,1.3)
    return F
def bare(her):
    """an undershirt that leaves the shoulders and the arms free"""
    F=Fig(); rng.seed(23); rows=grow(HERS if her else TEE,-.5); f=shell(rows)
    skinny=lambda a,c:'under' if a<6 or (a<8 and c not in (2,11)) or (a==8 and c in (1,12,5,8)) or (a==9 and c in (1,2,3,4,5,8,9,10,11,12)) else 'skin'
    f,R=trunk(F,rows,skinny,fold=.35)
    sleeves(F,R,[(x,oy+.2,oz,rz*k,ry*k,0) for (x,oy,oz,rz,ry,fo),k in zip(SHOULDER,(.93,.87,.8))]+[(33,-.4,.2,5.3,4.9,0),(38,-.1,0,4.7,4.4,0),(42,0,-.3,4.3,4.4,.05),(45,0,-.5,4.5,4.6,.05),(50,0,.1,4.7,4.5,0),(56,0,0,4.1,3.8,0),(62,0,0,3.2,2.8,0),(66.4,0,0,3.0,2.2,0)],'skin',.84 if her else 1.)
    return F
def vest(her):
    """worn over any top: a hunter's vest with four pouches, open in front over the zip"""
    F=Fig(); rng.seed(24); rows=grow(HERS if her else TEE,2.5); f=shell(rows)
    ang=[7,22,42,64,90,116,146,180]; ys=[82,92,103,113,120,126,131.5,135.5,138.2]
    wide=lambda i:max(0,(i-3))*3.2      # the armhole: it bites in from the side as it goes up
    for s in (1,-1):
        G=[[f(s*a,y,rng.uniform(-.25,.25) if 0<i<6 else 0) for a in ang] for i,y in enumerate(ys)]
        gone=lambda i,c:(i>=3 and c in (3,4)) or (i>=8)
        for i in range(8):
            for c in range(7):
                if gone(i,c): continue
                q=[G[i][c],G[i][c+1],G[i+1][c+1],G[i+1][c]]; m=sum(q)/4; F.add('vest',q,V3(m[0],0,m[2]+2),w_trunk,1.)
        inn=lambda p:p*V3(.93,1,.0)+V3(0,0,(p[2]+2)*.9-2)
        def lip(p,q,o,mat='vesttrim',t=1.): F.add(mat,[p,q,inn(q),inn(p)],o,w_trunk,t)
        for i in range(8): lip(G[i][0],G[i+1][0],V3(-s,0,.4))
        for c in range(7): lip(G[0][c],G[0][c+1],V3(0,-1,0),t=.7)
        for c in (0,1,2,5,6): lip(G[8][c],G[8][c+1],V3(0,1,0))
        for i in range(3,8): lip(G[i][3],G[i+1][3],V3(s,.3,-.3)); lip(G[i][5],G[i+1][5],V3(s,.3,.3))
        for c in (3,4): lip(G[3][c],G[3][c+1],V3(0,1,0))
        for a0,a1,y0,y1 in ((22,58,86.5,99),(23,55,107,118)):
            plate(F,f,s*a0,s*a1,y0,y1,2.0,'vest',tone=1.04); plate(F,f,s*(a0-1.5),s*(a1+1.5),y1-4,y1+.8,2.7,'vesttrim',tone=1.1)
            plate(F,f,s*((a0+a1)/2-3),s*((a0+a1)/2+3),y1-4.6,y1-2.8,3.1,'metal')
        for y in (103,121): # the buckles across the zip
            if s>0: 
                q=[f(-9,y,.5),f(9,y,.5),f(9,y+2.2,.5),f(-9,y+2.2,.5)]; F.slab(q,.6,V3(0,0,1),'strap',w_trunk,1.1,.1); q=[f(-4,y-.4,1.),f(4,y-.4,1.),f(4,y+2.6,1.),f(-4,y+2.6,1.)]; F.slab(q,.6,V3(0,0,1),'dark',w_trunk,1.5,.2)
    return F
def flannel(her):
    """open button-up flannel overshirt over an undershirt, rolled forearm cuffs and chest pockets"""
    F=Fig(); rng.seed(27); rows=grow(HERS if her else TEE,.2); f0,R0=trunk(F,rows,'under',dip=3.2)
    neckline(F,R0,'under',1.2,.86)
    n0=len(F.f); rows2=grow(HERS if her else TEE,1.7); f,R=trunk(F,rows2,'top',[78.5,80.5]+YS[2:],fold=.4,dip=2.8)
    # leave the front placket cleanly open down the chest (columns 0 & 13) to show the undershirt beneath
    mid=lambda g:sum(g[2])/len(g[2])
    gone=lambda g:abs(mid(g)[0])<5.8 and mid(g)[2]>0 and mid(g)[1]<138.5 and all(abs(p[0])<9.2 for p in g[2])
    F.f=F.f[:n0]+[g for g in F.f[n0:] if not gone(g)]; F.t=['base']*len(F.f)
    # rolled forearm sleeves + bare lower forearms
    sleeves(F,R,further(1.2)+LONG[:4]+[(48.0,-.1,-.1,6.0,5.5,.25)],'top',.9 if her else 1.,.55)
    for s in (1,-1):
        tube(F,[(47.8,132.8, -6.2,5.6*(.9 if her else 1.)+.5,5.3*(.9 if her else 1.)+.5,0),(51.0,132.8,-6.2,5.4*(.9 if her else 1.)+.5,5.1*(.9 if her else 1.)+.5,0)],8,'x','trim',w_arm,s,tone=1.08)
        tube(F,[(50.6,132.8,-6.2,4.4*(.9 if her else 1.),4.1*(.9 if her else 1.),0),(57.5,132.8,-6.2,3.8*(.9 if her else 1.),3.5*(.9 if her else 1.),0),(63.5,132.8,-6.2,3.1*(.9 if her else 1.),2.6*(.9 if her else 1.),0),(66.4,132.8,-6.2,2.9*(.9 if her else 1.),2.2*(.9 if her else 1.),0)],8,'x','skin',w_arm,s)
        # front placket edges and rolled shirt collar flaps
        for i in range(9):
            c=1 if s>0 else 13; a,b=R[i][c],R[i+1][c]; o=lambda p:p-V3(p[0]*.12,0,1.2)
            F.both('trim',[a,b,o(b),o(a)],V3(-s,0,.4),w_trunk,.9)
        plate(F,f,s*26,s*54,113,122,.9,'trim',tone=1.06)
        plate(F,f,s*24.5,s*55.5,119,122.8,1.3,'top',tone=1.10)
    # folded shirt collar
    ang=[18,46,80,118,156,180]; ang=ang+[360-a for a in ang[:-1]][::-1]
    e=shell([(136,9.2,6.8,-10.2),(144,8.6,6.2,-9.8)]); y0=lambda a:139.0-3.2*front(a)
    foot=[e(a,y0(a)-1.0,.4) for a in ang]; top=[e(a,y0(a)+2.6,.9) for a in ang]; out=[e(a,y0(a)-.5,2.4) for a in ang]
    for i in range(len(ang)-1):
        F.both('trim',[foot[i],foot[i+1],top[i+1],top[i]],V3(0,.3,1 if ang[i]<90 or ang[i]>270 else -1),w_chest,1.02)
        F.both('top',[top[i],top[i+1],out[i+1],out[i]],V3(0,1,0),w_chest,1.08)
    return F
def coat(her):
    """open long field coat / parka extending past the hips with belt, pockets, and dynamic coat-tail sway"""
    F=Fig(); rng.seed(28)
    # Lower coat-tail hem tagged with bone 34 (BackSwing) at tiny weight so cloth.rs uniquely drives XPBD cloth vertices
    w_coat=lambda p:('Hips','BackSwing',.01) if p[1]<84 else w_trunk(p)
    rows0=grow(HERS if her else TEE,.25); f0,R0=trunk(F,rows0,'under',dip=3.0); neckline(F,R0,'under',1.0,.84)
    n0=len(F.f)
    base_rows=grow(HERS if her else TEE,1.7)
    # flare slightly past the hips down to mid-thigh
    hem_rows=[(58.0,19.4 if not her else 18.8,13.6,-15.8),(69.0,18.8 if not her else 18.2,13.0,-15.2)]+base_rows
    ys_coat=[58,68,78,88,97,104,111,118.5,125.5,131.5,136,140]
    f,R=trunk(F,hem_rows,'top',ys_coat,fold=.55,dip=2.8,low=3,w=w_coat)
    # open front panel showing undershirt & waist belt
    mid=lambda g:sum(g[2])/len(g[2])
    gone=lambda g:abs(mid(g)[0])<6.2 and mid(g)[2]>0 and mid(g)[1]<137.0 and all(abs(p[0])<9.5 for p in g[2])
    F.f=F.f[:n0]+[g for g in F.f[n0:] if not gone(g)]; F.t=['base']*len(F.f)
    sleeves(F,R,further(1.0 if her else 1.4)+LONG,'top',.90 if her else 1.,.55 if her else .75,'trim')
    for s,c in ((1,1),(-1,13)):
        for i in range(len(ys_coat)-2):
            a,b=R[i][c],R[i+1][c]; o=lambda p:p-V3(p[0]*.10,0,1.8)
            F.both('top',[a,b,o(b),o(a)],V3(-s,0,.3),w_coat,.74)
        for i in range(6,10):
            a,b=R[i][c],R[i+1][c]; u=lambda k:f(s*(18+[0,8,15,20,16][k]),[111,118.5,125.5,131.5,136][k],1.3)
            F.both('trim',[a+V3(0,0,.6),b+V3(0,0,.6),u(i-5),u(i-6)],V3(s*.3,0,1),w_trunk,1.08)
        plate(F,f,s*30,s*62,78,91,1.1,'trim',tone=.96,w=w_coat)
        plate(F,f,s*28.5,s*63.5,87.5,91.8,1.7,'top',tone=1.10,w=w_coat)
    # waist belt tied around the open sides & back
    band(F,f,94.0,98.6,.85,'strap',skip=22,w=w_trunk)
    # high weather collar (seated neatly down on the shoulders with no throat gap)
    ang=[16,38,66,96,126,154,180]; ang=ang+[360-a for a in ang[:-1]][::-1]
    e=shell([(134,10.0,7.2,-11.0),(147,9.2,6.6,-10.6)]); y0=lambda a:138.8-3.2*front(a)
    foot=[e(a,y0(a)-1.4,.7) for a in ang]; top=[e(a,y0(a)+4.8,.7) for a in ang]; out=[e(a,y0(a)-.8,2.8) for a in ang]
    for i in range(len(ang)-1):
        F.both('trim',[foot[i],foot[i+1],top[i+1],top[i]],V3(0,.2,1 if ang[i]<90 or ang[i]>270 else -1),w_chest,.98)
        F.both('top',[top[i],top[i+1],out[i+1],out[i]],V3(0,1,0),w_chest,1.08)
    neckline(F,R,'top',.8,.8)
    return F
# ---- legs
SHAPE=lambda her:[(y,o,p,u*k,v*k,fo) for (y,o,p,u,v,fo) in LEG for k in [np.interp(y,[12,30,60,78,84,92],[.9,.92,.96,.96,.92,.84]) if her else np.interp(y,[72,78,84,92],[1.,.97,.9,.82])]]
def shorts(her):
    F=Fig(); rng.seed(25); B.seat(F,'jeans'); L=SHAPE(her); k=.9 if her else 1.
    for s in (1,-1):
        r=[(y,o,p,u+g,v+g,fo) for (y,o,p,u,v,fo) in L if y>50 for g in [.0 if y>70 else .5]]+[(50.5,8.2,.5,7.4*k,8.1*k,.2)]; rings=B.trousers(F,s,'jeans',r)
        tube(F,[(60,8.3,.3,5.6*k,6.0*k,0),(53,8.2,.9,5.0*k,5.6*k,0),(49,8.2,1.1,5.1*k,5.7*k,0),(44,8.2,.2,4.6*k,5.2*k,0),(36,8.2,-1.4,4.9*k,5.7*k,0),(29,8.2,-1.9,4.4*k,5.2*k,0),(22,8.2,-2.2,3.6*k,4.2*k,0),(17,8.2,-2.4,3.4*k,4.0*k,0)],8,'y','skin',w_leg,s)
        tube(F,[(24.5,8.2,-2.1,4.0*k,4.6*k,0),(24.4,8.2,-2.1,4.5*k,5.1*k,0),(20,8.2,-2.3,4.4*k,5.0*k,.2),(13,8.2,-2.8,4.5,5.4,0)],8,'y','sock',w_leg,s)
    return F
def cargo(her):
    """the pockets that cargo trousers have on the same legs"""
    F=Fig(); rng.seed(26); L=np.array(SHAPE(her)); at=lambda y,i:np.interp(-y,-L[:,0],L[:,i])
    def g(s,a,y,off=0):
        a=np.radians(a); return V3(s*(at(y,1)+(at(y,3)+off)*np.cos(a)),y,at(y,2)+(at(y,4)+off)*np.sin(a))
    for s in (1,-1):
        for a0,a1,y0,y1,l in ((-38,38,55,69,1.7),(-43,43,66,71.4,2.5)):
            q=[g(s,a,y,-.2) for a,y in ((a0,y0),(0,y0-.2),(a1,y0),(a1,y1),(0,y1),(a0,y1))]; F.slab(q,l,V3(s,0,0),'jeans',w_leg,1.06 if l<2 else 1.13,.4)
        for y in (15.6,): # the hem is gathered over the boots
            tube(F,[(17.5,8.2,-2.4,6.4,7.1,0),(17.4,8.2,-2.4,6.9,7.6,0),(14.8,8.2,-2.6,6.9,7.6,0),(14.7,8.2,-2.6,6.2,6.9,0)],8,'y','strap',w_leg,s)
        q=[g(s,a,y,-.1) for a,y in ((60,43),(120,43),(120,56),(60,56))]; F.slab(q,.7,V3(0,0,1),'jeans',w_leg,1.08,.5)
    return F
