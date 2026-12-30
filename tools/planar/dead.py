# The dead: the planar man's and woman's bones and cuts, gone hollow, each a finished figure in torn clothes of its own (FIGURES). Every one
# seeds the random stream itself, so that a change to one leaves the others as they are. thin.py makes the lighter meshes from them.
import numpy as np, head as H, body as B, clothes as C, gear as G
from body import Fig,shell,tube,hand,neck,hair,lock,boot,seat,trousers,noise,ss,side,w_trunk,w_arm,w_leg,w_head,w_chest,w_boot,HEAD,TEE,HERS,LEG,SLEEVE
from clothes import V3,grow,trunk,holes,neckline,band,plate,SHOULDER,LONG,further,front
rng=B.rng; unit=lambda v:v/max(np.linalg.norm(v),1e-9)
def put(F,X):
    F.f+=X.f; F.t+=X.t
def retag(X,mapping,start=0):
    """renames material tags on faces from `start` onwards for GPU modular part-masking"""
    for i in range(start,len(X.f)):
        f=X.f[i]
        if f[0] in mapping: X.f[i]=(mapping[f[0]],)+f[1:]
# ---- compact modular zombie accessories (toggled per-instance in people.vert)
OPT_HAT={'hat':'opt_hat','hattrim':'opt_hattrim','strap':'opt_hattrim'}
OPT_VEST={'vest':'opt_vest','vesttrim':'opt_vesttrim','metal':'opt_metal'}
OPT_HAIR={'hair':'opt_hair'}
def glasses(F):
    """sleek dark sunglasses angled cleanly around the brow/cheek contour (opt_glass)"""
    at=lambda p:p*F.hs+HEAD
    for s in (1,-1):
        q=[at(V3(s*x,y,z)) for x,y,z in ((1.0,10.1,10.7),(5.9,9.9,9.1),(5.7,11.9,9.3),(1.0,12.0,10.9))]
        F.add('opt_glass',q,V3(s*.32,0,1),w_head,.95)
        F.both('opt_glass',[at(V3(s*5.8,11.5,9.2)),at(V3(s*8.1,11.9,3.8)),at(V3(s*8.1,11.4,3.8)),at(V3(s*5.8,11.0,9.2))],V3(s,0,0),w_head,.9)
    F.both('opt_glass',[at(V3(-1.1,11.7,10.8)),at(V3(1.1,11.7,10.8)),at(V3(1.1,11.2,10.8)),at(V3(-1.1,11.2,10.8))],V3(0,0,1),w_head,.9)
def bandana_mask(F):
    """folded lower-face bandana with crisp V-point at the chin (opt_face)"""
    at=lambda p:p*F.hs+HEAD
    rows=[[(0,7.4,11.8),(3.8,7.2,10.8),(6.8,7.4,6.9),(8.2,8.4,1.2)],
          [(0,3.4,11.6),(3.4,3.9,10.6),(6.2,4.8,6.6),(7.6,6.6,1.2)],
          [(0,-1.8,10.4),(2.8,-0.5,9.6),(5.0,1.4,6.2),(6.4,4.8,1.6)]]
    for s in (1,-1):
        m=V3(s,1,1)
        for i in range(2):
            for k in range(3):
                q=[at(V3(*rows[i][k])*m),at(V3(*rows[i][k+1])*m),at(V3(*rows[i+1][k+1])*m),at(V3(*rows[i+1][k])*m)]
                F.both('opt_face',q,V3(s*(.2+.3*k),-.15,1.-.25*k),w_head,1.02-.06*i)
def satchel(F,her=False):
    """compact weathered daypack & cross-strap (opt_pack / opt_strap)"""
    X=Fig(); rows=[(97,11.2,-11.0,-23.0),(101,12.6,-11.0,-25.6),(113,13.0,-11.0,-26.6),(124,11.6,-11.0,-24.6),(131,8.6,-11.5,-20.0)]
    G.box(X,rows,'opt_pack',ch=.28)
    G.box(X,[(99,8.4,-24.0,-28.2),(102,9.0,-24.0,-29.6),(111,8.8,-24.0,-29.2),(113,7.2,-24.5,-26.6)],'opt_pack',tone=.92)
    f=shell(grow(HERS if her else TEE,1.8))
    for s in (1,-1):
        pts=[f(s*38,104,.7),f(s*32,120,.8),V3(s*10.2,135.2,-2.2),f(s*148,125,.8)]
        G.strip(X,pts,3.6,.7,'opt_strap',lambda p:V3(p[0]*.25,.4,p[2]+2),w=lambda p,a=pts[-1],b=pts[-2]: B.w_pack(p) if np.linalg.norm(p-a)<np.linalg.norm(p-b) else w_trunk(p))
    put(F,X)
def opt_cap(F,her=False):
    X=G.cap(her); retag(X,OPT_HAT); put(F,X)
def opt_beanie(F,her=False):
    X=G.beanie(her); retag(X,OPT_HAT); put(F,X)
def opt_open_vest(F,her=False):
    X=C.vest(her); X.f=[g for g in X.f if g[0] not in ('metal','dark')]; X.t=['base']*len(X.f)
    retag(X,{'vest':'opt_vest','vesttrim':'opt_vesttrim','strap':'opt_vesttrim'}); put(F,X)
# ---- paint: how bloody and how dirty a spot is
def soil(F,seed,start=0,wounds=(),bib=0.,hands=0.,patch=.0,mud=1.,where=None):
    """from face `start` on: blood from the mouth down the front (bib), on the hands, round the wounds (point, radius), a few patches; dust and mud"""
    q_=np.random.RandomState(seed); run=(q_.uniform(5.5,10),q_.uniform(96,122),q_.uniform(-7,7))   # how wide it is at the throat, how far down it runs, where to
    def blood(p):
        x,y,z=p; v=0.
        if bib and y<140: v=bib*(1-ss(.4,run[0]*0.72*ss(run[1]-14,136,y)+1.2,abs(x-run[2]*(140-y)/40+9*(noise(p,.11,seed)-.5)*(140-y)/30)))*ss(-1,4,z)*ss(run[1]-6,run[1]+8,y)*(1.25-.75*noise(p,.45,seed+4))
        if abs(x)>56 and y>120: v=max(v,hands*ss(58,80,abs(x))*(.45+.8*noise(p,.5,seed+1)))
        for c,r in wounds: v=max(v,1.0*(1-ss(r*.30,r,np.linalg.norm(p-c)+2.6*(noise(p,.5,seed+2)-.5))))
        return min(1,max(v,patch*0.45*ss(.74,.92,noise(p,.24,seed+3))))
    dirt=lambda p:min(1,.08+.7*ss(.5,.85,noise(p,.2,seed+5))+mud*.75*(1-ss(10,48,p[1])))
    for i in range(start,len(F.f)):
        m,t,q,w,bl,di=F.f[i]
        if where and not where(m): continue
        F.f[i]=(m,t,q,w,[max(b,blood(p)) for b,p in zip(bl,q)],[max(d,dirt(p)) for d,p in zip(di,q)])
# ---- cloth that has given way
key=lambda q:tuple(np.round(q,2))
def tear(F,holes_,mats,seed=0):
    """takes the faces of `mats` round each hole (centre, half width, half height) out and leaves rags round its edge"""
    r=np.random.RandomState(900+seed)
    for c,rw,rh in holes_:
        gone=[i for i,f in enumerate(F.f) if f[0] in mats and (lambda d:np.hypot(np.hypot(d[0],d[2])/rw,d[1]/rh)<1)(sum(f[2])/len(f[2])-c)]
        if not gone: continue
        edges={}
        for i in gone:
            q,w=F.f[i][2],F.f[i][3]
            for a in range(len(q)):
                b=(a+1)%len(q); e=frozenset((key(q[a]),key(q[b])))
                edges.setdefault(e,[]).append((q[a],q[b],w[a],w[b],i))
        n0=B.normal(F.f[gone[0]][2]); new=[]
        for e,l in edges.items():
            if len(l)!=1 or len(e)<2: continue
            u,v,wu,wv,i=l[0]; f=F.f[i]; m=(u+v)/2; n=B.normal(f[2]); tip=m+(c-m)*r.uniform(.12,.6)+n*r.uniform(.1,.9)-V3(0,r.uniform(0,.8),0)
            for q,ws in (([u,v,tip],[wu,wv,wu]),([v,u,tip],[wv,wu,wv])):
                back=len(new)%2; new.append((f[0],f[1]*(.62 if back else 1.),q,ws,[.75,.75,.95],[.3]*3))
        F.f=[f for i,f in enumerate(F.f) if i not in set(gone)]+new; F.t=['base']*len(F.f)
def flesh(F,rows,spots,seed=0,ribs=True,off=-1.1):
    """what the holes show: skin a little under the cloth, with ribs, only round `spots` (centre, reach)"""
    f=shell(rows); A=list(range(-180,180,18)); ys=np.arange(82,134,2.6); st=len(F.f)
    P=[[f(a,y,off+((.4 if i%2 else -.45) if ribs and 94<y<126 and abs(a)<120 else 0)) for a in A] for i,y in enumerate(ys)]
    for i in range(len(ys)-1):
        for k in range(len(A)):
            q=[P[i][k],P[i][(k+1)%len(A)],P[i+1][(k+1)%len(A)],P[i+1][k]]; m=sum(q)/4
            if any(np.linalg.norm(m-c)<r for c,r in spots): F.add('skin',q,V3(m[0],0,m[2]+2),w_trunk,.96,lambda p:.36+.4*noise(p,.6,71+seed),.45)
def fray(F,ring,d,mat,w,long=3.,seed=0,every=1.):
    """rags that hang on from the end of a ring of points, towards d"""
    r=np.random.RandomState(700+seed); n=len(ring); mid=sum(ring)/n; d=V3(*d)
    tips=[p+d*long*(r.uniform(.7,1.5) if i%2 else r.uniform(.05,.3)) for i,p in enumerate(ring)]
    for i in range(n):
        if r.uniform()<every: F.both(mat,[ring[i],ring[(i+1)%n],tips[(i+1)%n],tips[i]],(ring[i]+ring[(i+1)%n])/2-mid,w,.97,.62)
def rows_to(rows,x):
    """the rows of a sleeve up to x, the last one cut there"""
    R=[r for r in rows if r[0]<x]; a=np.array(rows,float); return R+[tuple([x]+[np.interp(x,a[:,0],a[:,i]) for i in range(1,6)])]
def sleeve(F,R,s,rows,mat,thin=1.,wide=0.,cuff=None,ragged=0.,seed=0):
    """clothes.py's sleeve, one of them, out of the armhole"""
    hole=holes(R,s); k3=lambda q:tuple(np.round(q,3)); edge={k3(q) for q in hole}; w=lambda q:w_trunk(q) if k3(q) in edge else w_arm(q); rings=[hole]
    def ring(x,oy,oz,rz,ry,fo):
        g=lambda:rng.uniform(-fo,fo)*1.5
        return [V3(s*(x+g()),132.8+oy+(ry*thin+wide)*np.sin(a)+g(),-6.2+oz+(rz*thin+wide)*np.cos(a)+g()) for a in np.radians(90-36*np.arange(10))]
    for r in rows: rings.append(ring(*r))
    F.loft(rings,mat,w); end=rings[-1]
    if cuff: X=[ring(*c) for c in ((61.9,0,0,4.6,4.3,0),(62.2,0,0,5.2,4.9,0),(66.8,0,0,4.7,4.3,0))]; F.loft(X,cuff,w_arm); end=X[-1]
    if ragged: fray(F,end,(s,-.12,0),mat,w_arm,ragged,seed)
    else:
        m=sum(end)/10
        for i in range(10): u,v=end[i],end[(i+1)%10]; F.add('dark',[u,v,m+(v-m)*.7-V3(s*2.5,0,0),m+(u-m)*.7-V3(s*2.5,0,0)],V3(s,0,0),w_arm)
# ---- the body
SINK={'q1 q2 q3':.35,'cko q3 q4':.6,'ck q3 cko':.5,'q3 q2 jm':.5,'q3 jm q4':.65,'el1 l1 l2 el2':.8,'el2 l2 l3 eo':.8,'ei ns l1 el1':.75,'u1 eu1 eu2 u2':.7,'brm u1 u2':.75,'bri u0 u1 brm':.8,'brm u2 u3 bro':.7,'u2 eu2 eo u3':.75,'u0 ei eu1 u1':.75,'nr ns ei':.6,'u0 nr ei':.6,'tem bro temb':.35,'temb zyg earf':.2}
GORE={'phil lipt lp':.55,'phil lp mc q1':.35,'q1 mc q2':.4,'lipb dent lb':1.,'lb dent cs':1.,'lb cs q2 mc':.8,'dent chin cs':1.,'chin chinb cb cs':.9,'chinb throat cb':.6,'q2 cs jm':.3}
def skull(base,jaw,hollow=1.):
    """a head gone hollow, the jaw hanging (1: wide open)"""
    V=dict(base)
    def mv(n,x=0,h=0,z=0): a=V[n]; V[n]=(a[0]+x,a[1]+h,a[2]+z)
    k=hollow
    for n in 'q3 q4'.split(): mv(n,-.95*k,.1,-.9*k)          # hollow cheeks under the bone
    mv('ck',.1,.1,.35*k); mv('cko',.25*k,.2,.3*k); mv('zyg',.2*k)
    for n in 'tem temb'.split(): mv(n,-.55*k)
    for n in 'l1 l2 l3 el1 el2 ei'.split(): mv(n,0,-.15,-.45)
    for n in 'eu1 eu2 eo'.split(): mv(n,0,-.2,-.5)
    for n in 'u0 u1 u2 u3'.split(): mv(n,0,.1,-.55)
    for n in 'nb nt nw nc'.split(): mv(n,-.2,0,-.35)
    mv('tip',0,.2,-.8*k); mv('sept',0,.4,-.6*k)
    for n,d in dict(lipb=3.0,lb=2.9,dent=3.0,chin=3.0,chinb=3.0,cs=2.9,cb=2.8,q2=1.8,jm=1.8,jmb=1.7,jawc=.5,jawb=.4).items(): mv(n,0,-d*jaw*0.62,-d*.33*jaw*0.62)
    return V,[f for f in H.F if f[2] not in ('seam lipb lb lm','lm lb mc')]
def face(F,base=H.V,jaw=1.,hollow=1.,gore=1.,blind=0):
    """the head; blind: the side whose eye is gone"""
    V,FF=skull(base,jaw,hollow); at=lambda p:p*F.hs+HEAD
    for (r,t,p,out),n in zip(H.polys(V,FF),[f[2] for f in FF]+['']*999):
        if r=='eyelid': continue
        for s in (1,-1):
            m=V3(s,1,1); g=GORE.get(n,0)*gore*(1 if s>0 else .75); d=SINK.get(n,0)*.8
            mat={'white':'white','iris':'white','pupil':'iris','lash':'dark','lip':'lip','brow':'hair'}.get(r,'skin')
            if r=='brow':
                # furrowed scowl: lower inner brow ridge slightly
                pp=[a*m+V3(0,-0.45 if a[0]<3.2 else -0.1,0) for a in p]
                F.add(mat,[at(a) for a in pp],out*m,w_head,0.72,0.,d); continue
            if s==blind and mat in ('white','iris'): mat='dark'
            if s==blind and n in ('el1 l1 l2 el2','ei ns l1 el1','el2 l2 l3 eo','l1 ck l2','ck q1 q3','nc q1 ck l1'): g=.95
            F.add(mat,[at(a*m) for a in p],out*m,w_head,1,g,d)
    P=lambda n,s=1:np.array(V[n],float)*V3(s,1,1)
    ring=[P('seam'),P('lm'),P('mc'),P('lb'),P('lipb'),P('lb',-1),P('mc',-1),P('lm',-1)]; back=V3(0,3.7-1.1*jaw,5.2)
    for i in range(8): F.add('dark',[at(ring[i]),at(ring[(i+1)%8]),at(back)],V3(0,0,1.),w_head,1,.35)
    z=base['seam'][2]-10.2-0.35; up=[(-2.1,3.75,8.9+z),(-1.3,3.75,9.65+z),(0,3.8,9.9+z),(1.3,3.75,9.65+z),(2.1,3.75,8.9+z)]
    for i in range(4):
        for y,h,zz in ((0,-.65-.08*(i%2),0),(-2.2*jaw-(1-jaw)*.5,.50+.10*((i+1)%2),-0.6*jaw)):
            if y<0 and (i==1 or jaw<.5): continue
            a,b=[V3(*up[k])+V3(0,y+(.18 if y<0 else .06),zz) for k in (i,i+1)]; g=(b-a)*.07
            F.add('white',[at(a+g),at(b-g),at(b-g+V3(0,h,-.1)),at(a+g+V3(0,h,-.1))],V3(0,0,1.),w_head,.72,.0,.68)
    return V
ENDS=[((6.6,18.6,1.0),(8.9,10.4,4.6),1.5),((7.8,16.4,-1.6),(9.6,7.0,-1.0),1.7),((7.8,13.0,-4.6),(9.2,3.0,-4.6),1.8),((6.0,11.0,-8.0),(6.8,.6,-8.6),2.2),((2.2,11.0,-9.6),(2.6,-.6,-10.0),2.4),((-2.4,11.4,-9.6),(-3.0,.8,-10.2),2.4),((-6.0,11.0,-7.6),(-7.4,2.4,-7.8),2.2),((-7.8,14.6,-3.6),(-9.4,5.6,-3.4),1.8),((-7.2,17.6,.2),(-9.2,9.4,2.6),1.6),((-2.4,21.8,3.0),(-4.6,15.4,9.6),1.3),((2.0,22.6,2.2),(4.2,17.6,8.6),1.1),((-4.0,21.0,-5.0),(-5.6,16.4,-10.0),2.2),((3.4,21.4,-5.6),(3.6,15.6,-11.0),2.3)]
LANK=[((5.0,20.6,4.8),(8.6,2.0,7.2),1.7),((7.4,17.0,3.4),(9.6,-8.0,5.4),1.9),((8.2,15.0,.2),(10.2,-12.5,2.2),2.3),((8.4,14.6,-3.4),(9.8,-9.5,-3.2),2.5),((7.2,14.6,-6.6),(8.4,-14.5,-7.4),2.7),((3.8,14.8,-9.4),(4.2,-12.0,-11.0),2.9),((-3.8,14.8,-9.4),(-3.6,-15.0,-10.6),2.9),((-7.2,14.6,-6.6),(-8.8,-10.0,-7.8),2.7),
      ((-8.4,14.6,-3.4),(-9.6,-13.5,-2.6),2.5),((-8.2,15.0,.2),(-10.4,-8.5,2.0),2.3),((-7.4,17.0,3.4),(-9.2,-4.0,6.2),1.8),((-3.0,21.4,6.2),(-5.4,4.5,10.6),1.5),((-1.0,21.8,6.0),(-2.6,9.0,11.6),1.1),((0,15,-10.2),(.4,-9.0,-11.8),3.0)]
def scalp(F,V,kind):
    mid=V3(0,11,-1.)
    if kind=='thin':     # a cap set back from the brow, and lank ends hanging from it
        hair(F,V,'hair',.55,False,recede=1.)
        for a,b,w in ENDS: lock(F,a,b,w,(np.array(a)+np.array(b))/2-mid,'hair',1.,.55)
    elif kind=='lank':   # long and wet, half over the face
        hair(F,V,'hair',.9,False,parted=1); a0=len(F.f)
        for i,(a,b,w) in enumerate(LANK): m=(np.array(a)+np.array(b))/2; lock(F,a,b,w,V3(m[0],0,m[2]+1.),'hair',.94+.03*(i%4),.6,B.w_dead_long)
        F.locks=(a0,len(F.f))   # thin.py hangs a curtain in their place
    elif kind=='short': hair(F,V,grow=.9)
    elif kind=='bun':    # a knot that has come half undone
        put(F,B.cut('bun',V,F.hs))
        for a,b,w in LANK[1:4]+LANK[8:9]: m=(np.array(a)+np.array(b))/2; lock(F,a,V3(*b)+V3(0,4,0),w*.7,V3(m[0],0,m[2]+1.),'hair',1.,.5,B.w_dead_long)
ARM=[(20,-.8,0,4.6,4.8,0),(28,-.6,0,4.5,4.3,.1),(36,-.2,0,3.9,3.7,.1),(42,0,-.3,3.7,3.9,.15),(45,0,-.6,4.1,4.0,.15),(50,0,0,4.2,3.8,.1),(58,0,0,3.4,3.0,.1),(65,0,0,2.7,2.3,0),(66.4,0,0,2.8,2.1,0)]
def arm(F,s,x0=20,k=1.,thin=.86,claw=1.2):
    R=[(x,a+132.8,c-6.2,d*k,e*k,f) for x,a,c,d,e,f in ARM if x>=x0]; tube(F,R,7,'x','skin',w_arm,s); hand(F,s,'hand',thin,claw)
SHANK=[(66,8.3,.2,4.9,5.2,0),(52,8.2,1.0,5.2,5.6,.1),(47,8.2,.8,5.1,5.4,.15),(40,8.2,-.8,4.6,5.4,.1),(28,8.2,-1.6,4.2,5.2,.1),(16,8.2,-2.4,3.2,3.8,0),(9,8.2,-2.8,3.4,4.0,0)]
def leg(F,s,top=66,k=1.,her=False):
    k*=.9 if her else 1.; R=[(y,o,p,u*k,v*k,0) for y,o,p,u,v,_ in SHANK if y<=top]
    if top>66: R=[(top,8.4,-.2,6.3*k,7.0*k,0)]+R
    tube(F,R,7,'y','skin',w_leg,s)
def foot(F,s):
    """a bare foot"""
    x=8.4; sec=[(-9.0,2.2,6.0),(-6.4,3.2,9.6),(-1.0,3.3,10.4),(4.0,3.4,7.2),(9.0,4.3,4.4),(13.0,4.6,3.2),(16.0,3.4,2.0)]
    r=[[V3(s*(x+a*hw),y,z) for a,y in ((-1.,.2),(-.95,t*.45),(-.45,t),(.45,t*.94),(.95,t*.4),(1.,.2))] for z,hw,t in sec]
    F.loft(r,'skin',w_boot,axis=lambda a:V3(s*x,2.,(sec[a][0]+sec[a+1][0])/2)); F.add('skin',r[0],V3(0,0,-1),w_boot); F.add('skin',r[-1],V3(0,.2,1),w_boot)
def legs(F,her=False,k=.9,cut=(13,0),knee=(0,),mat='jeans',shoes='boot',seed=0,wide=1.):
    """trousers on thin legs. cut: for his left and his right leg the height where it ends in rags, 0 for whole; knee: the sides whose knee is out"""
    seat(F,mat); G_=[(y,o,p,u*k*wide*(np.interp(y,[12,30,60,78,84,92],[.95,.95,.98,1.,.98,.92]) if her else np.interp(y,[72,78,84,92],[1.,1.,.96,.9])),v*k*wide*np.interp(y,[72,78,84,92],[1.,1.,.96,.88]),fo*1.2) for y,o,p,u,v,fo in LEG]
    for s,c in ((1,cut[0]),(-1,cut[1])):
        out=s in knee; low=c or 40; gone=(lambda a,c0:(a,c0) in ((4,1),(5,1),(5,2),(6,1))) if out else None
        if c or out: leg(F,s,min(66,low+(18 if c else 26)) if c<48 else 74,.92,her)
        if c: a=np.array(G_)[::-1]; R=[r for r in G_ if r[0]>c+1]+[tuple([c]+[np.interp(c,a[:,0],a[:,i]) for i in range(1,5)]+[0])]; Q=tube(F,R,8,'y',mat,w_leg,s,skip=gone); fray(F,Q[-1],(0,-1,0),mat,w_leg,3.6,seed+s)
        else: trousers(F,s,mat,G_,skip=gone)
        if out:      # rags at the open knee
            z=V3(s*8.2,56,8.2); F.both(mat,[z+V3(-3.4,2,0),z+V3(3.2,1.6,0),z+V3(.6,-3.0,.8)],V3(0,0,1),w_leg)
        (boot if shoes=='boot' else foot)(F,s)
def hang(F,R,mat,long=3.4,seed=0,every=.8): fray(F,R[0],(0,-1,0),mat,w_trunk,long,seed,every)
def start(her=False,seed=0,**k):
    F=Fig(.955 if her else 1.); rng.seed(seed); n=dict(hair='thin'); n.update(k); h=n.pop('hair'); V=face(F,H.WOMAN if her else n.pop('base',H.V),**n); scalp(F,V,h); neck(F,'skin',.8 if her else .88); return F
LEAN=[(y,hw*.97,zf*.97,zb*.98) for y,hw,zf,zb in TEE]; LEANHER=[(y,hw*.97,zf*.96,zb*.98) for y,hw,zf,zb in HERS]
YS=C.YS; Z=lambda F,v=.45: soil(F,9,0,where=lambda m:m in ('boot','sole','lace'),mud=v)
def top(F,rows,mat,seed,sl,thin=1.,wide=.0,cuff=None,ys=YS,rags=3.,hem=3.4,dip=3.6,fold=.5,collar=True):
    """a top with armholes. sl: where its left and right sleeves end (0: whole, with the cuff)"""
    f,R=trunk(F,rows,mat,ys,fold=fold,dip=dip)
    for s,x in ((1,sl[0]),(-1,sl[1])):
        L=further(wide*1.6)+LONG; sleeve(F,R,s,rows_to(L,x) if x else L,mat,thin,wide,None if x else cuff,rags if x else 0.,seed+s)
        arm(F,s,max(20,x-14) if x else 56,1.,.86 if thin>.9 else .78)
    if hem: hang(F,R,mat,hem,seed)
    if collar: neckline(F,R,mat)
    return f,R
# ---- who they are
def shirt():
    """a long shirt torn open over the ribs; one knee out"""
    F=start(seed=7); retag(F,OPT_HAIR); st=len(F.f); f,R=top(F,grow(LEAN,.4),'top',1,(27,42)); H_=[(f(34,107),6.5,6.),(f(-46,95),6.5,5.)]
    tear(F,[(f(-150,120),5,5)]+H_,('top',),1); flesh(F,LEAN,[(c,11) for c,_,_ in H_]+[(f(-150,120),10)],1); legs(F,cut=(20,0),knee=(-1,),seed=1)
    soil(F,5,st,[(c,10) for c,_,_ in H_]+[(V3(-8.2,50,8),9)],1.,1.,.8)
    opt_cap(F,False); satchel(F,False); opt_open_vest(F,False); glasses(F); return F
def jacket():
    """a zipped jacket with its collar up, one sleeve torn off at the shoulder"""
    F=start(seed=61,hair='short',jaw=.45,gore=.6,base=H.MAN); retag(F,OPT_HAIR); st=len(F.f); J=C.jacket(False); cut=32
    # the right sleeve ends in rags; what is left of it is taken from the garment
    J.f=[g for g in J.f if not all(p[0]<-cut-1 for p in g[2])]; J.t=['base']*len(J.f); E=[g for g in J.f if g[0]=='top' and any(p[0]<-33 for p in g[2])]; J.f=[g for g in J.f if not any(g is e for e in E)]
    ring=[V3(-30.,132.2+6.6*np.sin(a),-6.2+7.2*np.cos(a)) for a in np.radians(90-36*np.arange(10))]; put(F,J); fray(F,ring,(-1,-.1,0),'top',w_arm,5.,62)
    f=shell(grow(TEE,1.2)); hs=[(f(-30,104),6,6.5),(f(140,112),5.5,6)]; tear(F,hs,('top',),2); flesh(F,TEE,[(c,11) for c,_,_ in hs],2)
    arm(F,1,56); arm(F,-1,20); legs(F,k=.94,cut=(0,30),knee=(1,),seed=2)
    soil(F,15,st,[(hs[0][0],11),(V3(-24,133,-3),9)],.9,.9,.7)
    opt_beanie(F,False); satchel(F,False); bandana_mask(F); return F
def tee():
    """a woman in a torn T-shirt, long wet hair"""
    F=start(True,63,hair='lank',jaw=1.1); retag(F,OPT_HAIR); st=len(F.f); f,R=top(F,LEANHER,'top',3,(30,24),.86,hem=3.,rags=2.4); hs=[(f(52,99),6.5,6.),(f(-20,90),4.5,4.5)]
    tear(F,hs,('top',),3); flesh(F,LEANHER,[(c,10) for c,_,_ in hs],3); legs(F,True,.92,(34,0),(-1,),seed=3)
    soil(F,25,st,[(hs[0][0],10),(V3(15,134,-3),8)],1.,.9,.6)
    opt_cap(F,True); satchel(F,True); glasses(F); return F
def hooded(F,mat='top'):
    """a hood drawn over the head: arches from the opening to the back"""
    A=[(10.6,8.6,24.6,-3.6),(8.6,9.9,26.4,-5.),(2.,10.9,27.6,-6.6),(-5.5,11.0,27.2,-7.6),(-11.5,9.2,23.6,-8.),(-15.,5.4,16.8,-7.6)]; P=[]
    for i,(z,hw,yt,yb) in enumerate(A):
        P.append([V3(x*hw,yb+(yt-yb)*h,z+dz*(1 if i<2 else .4)+rng.uniform(-.3,.3)) for x,h,dz in ((.62,0,2.2),(.96,.2,1.),(1.,.45,-.6),(.9,.7,-.8),(.55,.92,.4),(0,1.,1.2),(-.55,.92,.4),(-.9,.7,-.8),(-1.,.45,-.6),(-.96,.2,1.),(-.62,0,2.2))])
    w=lambda p:('Head','Spine2',.7*(1-ss(134,152,p[1]))); at=lambda p:p*F.hs+HEAD; c=V3(0,11,-2)
    for i in range(len(A)-1):
        for k in range(10):
            q=[P[i][k],P[i][k+1],P[i+1][k+1],P[i+1][k]]; m=sum(q)/4-c; q=[at(p) for p in q]; F.add(mat,q,m,w,1.+.04*((i+k)%2))
            if i<2: F.add(mat,q,-m,w,.4)
    F.add(mat,[at(p) for p in P[-1]],V3(0,.2,-1),w,.95)
def hoodie():
    """a hoodie, the hood up"""
    F=start(seed=64,hair='bald',jaw=1.15,base=H.MAN,blind=-1); st=len(F.f); hooded(F); rows=grow(LEAN,1.4); f,R=top(F,rows,'top',4,(0,47),1.,.8,'trim',dip=4.2,fold=.6,hem=0,rags=3.6); band(F,f,78,83.6,.3,'trim')
    q=[f(a,y,.15) for a,y in ((40,85),(0,84.6),(-40,85),(-40,91),(-24,99),(0,99.4),(24,99),(40,91))]; F.slab(q,1.2,V3(0,0,1),'top',w_trunk,1.05,.5,.72)
    hs=[(f(-26,113),6.5,6.)]; tear(F,hs,('top',),4); flesh(F,LEAN,[(hs[0][0],11)],4); legs(F,k=.96,cut=(0,0),knee=(1,),seed=4)
    soil(F,35,st,[(hs[0][0],11),(V3(8.2,50,8),9)],1.1,1.,.6)
    satchel(F,False); bandana_mask(F); return F
def vestman():
    """an undershirt, bald, the belly open"""
    F=start(seed=65,hair='bald',jaw=.6,gore=.8,hollow=.7); st=len(F.f); rows=grow(LEAN,-.2); f=shell(rows)
    mat=lambda a,c:'under' if a<6 or (a<8 and c not in (2,11)) or (a==8 and c in (1,12,5,8)) or (a==9 and c in (1,2,3,4,5,8,9,10,11,12)) else 'skin'
    f,R=trunk(F,rows,mat,fold=.4)
    for s in (1,-1): sleeve(F,R,s,[(x,oy+.2,oz,rz*k,ry*k,0) for (x,oy,oz,rz,ry,fo),k in zip(SHOULDER,(.92,.84,.76))]+[(33,-.4,.2,4.9,4.5,0),(38,-.1,0,4.2,4.0,0),(42,0,-.3,4.0,4.1,.05),(45,0,-.5,4.2,4.2,.05),(50,0,.1,4.3,4.0,0),(58,0,0,3.4,3.1,0),(66.4,0,0,2.9,2.2,0)],'skin'); hand(F,s,'hand',.88,1.2)
    hs=[(f(14,96),7.5,6.5),(f(-70,108),5,5)]; tear(F,hs,('under',),5); flesh(F,LEAN,[(c,11) for c,_,_ in hs],5); hang(F,R,'under',3.,5,.6); neckline(F,R,'skin',1.2,.8,.96)
    # what hangs out of the belly
    for i,(x,l) in enumerate(((-1.5,13),(2.2,17),(5.,10))): c0=f(14,95,-.2); P=[c0+V3(x,0,0),c0+V3(x*1.3,-l*.35,2.2),c0+V3(x*1.1,-l*.75,1.6),c0+V3(x*1.2,-l,.8)]; rr=[[p+V3(np.cos(a),0,np.sin(a))*r for a in np.radians(np.arange(5)*72)] for p,r in zip(P,(1.,1.25,1.1,.5))]; F.loft(rr,'lip',w_trunk); 
    for i in range(len(F.f)):
        if F.f[i][0]=='lip' and F.f[i][2][0][1]<110: g=F.f[i]; F.f[i]=g[:4]+([.62]*len(g[2]),[.2]*len(g[2]))
    legs(F,k=.95,cut=(0,16),knee=(),seed=5); soil(F,45,st,[(hs[0][0],13)],.8,1.,.8)
    opt_beanie(F,False); satchel(F,False); opt_open_vest(F,False); bandana_mask(F); return F
def worker():
    """a work vest over a torn T-shirt, a cap"""
    F=start(seed=66,hair='none',jaw=.9,base=H.MAN); n_cap=len(F.f); put(F,G.cap(False)); retag(F,OPT_HAT,n_cap)
    n_hr=len(F.f); put(F,G.tucked('short',H.MAN,1.)); n_full=len(F.f); scalp(F,H.MAN,'short'); retag(F,OPT_HAIR,n_full)
    st=len(F.f); f,R=top(F,TEE,'tee',6,(33,26),1.,rags=2.2,hem=2.6)
    X=C.vest(False); X.f=[g for g in X.f if g[0]!='metal' and not (g[0] in ('strap','dark') )]; X.t=['base']*len(X.f); n_v=len(F.f); put(F,X); fv=shell(grow(TEE,2.7)); hs=[(fv(-40,96),7,6),(fv(160,118),6,6)]; tear(F,hs,('vest',),6)
    for y0,y1 in ((101,105),(121,125)):   # what is left of its bright bands
        for s in (1,-1):
            for a0,a1 in ((12,40),(118,150),(150,179)): plate(F,fv,s*a0,s*a1,y0,y1,.35,'metal',off=.25)
    retag(F,OPT_VEST,n_v)
    legs(F,k=1.,cut=(0,0),knee=(-1,),seed=6); soil(F,55,st,[(hs[0][0],9),(V3(-8.2,50,8),8)],1.,.8,.6)
    satchel(F,False); bandana_mask(F); return F
def w_skirt(p): return ('Hips',side(p[0])+'UpLeg',.86*ss(1,9,abs(p[0]))*(1-ss(70,92,p[1])))
def skirt():
    """a blouse and what is left of a skirt, bare legs, one shoe"""
    F=start(True,67,hair='bun',jaw=.4,gore=.5,blind=1); retag(F,OPT_HAIR); st=len(F.f); f,R=top(F,LEANHER,'top',7,(0,48),.84,cuff='trim',hem=0,rags=3.); hs=[(f(-34,112),6,6),(f(10,92),5,4.5)]; tear(F,hs,('top',),7); flesh(F,LEANHER,[(c,10) for c,_,_ in hs],7)
    g=shell([(46,19.6,13.4,-13.8),(60,18.0,12.2,-13.0),(76,15.4,9.6,-11.4),(84,13.9,8.2,-10.0),(91,12.0,7.0,-8.8)]); A=[a*360/14 for a in range(14)]; S=[[g(a,y+(rng.uniform(-1,1) if 0<i<4 else 0),(.55 if k%2 else -.55)*(1-i*.2)) for k,a in enumerate(A)] for i,y in enumerate((50,62,74,83,91))]
    F.loft(S,'jeans',w_skirt,skip=lambda a,c:(a==0 and c in (2,3,9)) or (a==1 and c==2)); F.loft(S[:3],'dark',w_skirt,flip=-1,skip=lambda a,c:(a==0 and c in (2,3,9)) or (a==1 and c==2)); fray(F,S[0],(0,-1,0),'jeans',w_skirt,5.,7)
    for s in (1,-1): leg(F,s,80,.96,True)
    boot(F,1); foot(F,-1); soil(F,65,st,[(hs[0][0],10),(V3(9,40,3),8)],.9,1.,.7)
    opt_beanie(F,True); satchel(F,True); glasses(F); return F
def suit():
    """an open jacket over a shirt, a loose tie"""
    F=start(seed=68,hair='thin',jaw=.35,hollow=.8,gore=.7); retag(F,OPT_HAIR); st=len(F.f); f0,R0=trunk(F,grow(TEE,-.3),'under',dip=3.2); neckline(F,R0,'under',1.8,.86)
    n0=len(F.f); rows=grow(TEE,1.5); ys=[73,79,88,97,104,111,118.5,125.5,131.5,136,140]; f,R=top(F,rows,'top',8,(0,41),1.,.7,'trim',ys=ys,hem=0,rags=3.2,collar=False)
    # it stands open: the two columns in front are gone, wider towards the hem, and the lapels lie on what is beside them
    mid=lambda g:sum(g[2])/len(g[2]); gone=lambda g:abs(mid(g)[0])<6.4 and mid(g)[2]>0 and mid(g)[1]<141 and all(abs(p[0])<9 for p in g[2]); F.f=F.f[:n0]+[g for g in F.f[n0:] if not gone(g)]; F.t=['base']*len(F.f)
    for s,c in ((1,1),(-1,13)):
        for i in range(10): a,b=R[i][c],R[i+1][c]; o=lambda p:p-V3(p[0]*.12,0,1.6); F.both('top',[a,b,o(b),o(a)],V3(-s,0,.3),w_trunk,.7,.7)
        for i in range(4,9):
            a,b=R[i][c],R[i+1][c]; u=lambda k:f(s*(20+[0,9,17,24,20,8][k]),[104,111,118.5,125.5,131.5,136][k],1.2); F.both('trim',[a+V3(0,0,.7),b+V3(0,0,.7),u(i-3),u(i-4)],V3(s*.3,0,1),w_trunk,1.08)
    fray(F,R[0][1:14],(0,-1,0),'top',w_trunk,3.,8,.85)
    n_tie=len(F.f); T=[(0,133.6),(1.2,126),(.4,116),(1.6,106),(.8,98)]; W=[1.1,1.4,1.8,2.3,2.7]
    for i in range(4): a,b=[f0(x*3,y,.8) for x,y in T[i:i+2]]; F.add('vesttrim',[a-V3(W[i],0,0),a+V3(W[i],0,0),b+V3(W[i+1],0,0),b-V3(W[i+1],0,0)],V3(0,0,1),w_trunk,1.)
    b=f0(2.4,98,.8); F.add('vesttrim',[b-V3(2.7,0,0),b+V3(2.7,0,0),b-V3(0,3,0)],V3(0,0,1),w_trunk,1.)
    retag(F,OPT_VEST,n_tie)
    hang(F,R0,'under',2.6,8,.6); legs(F,k=.98,cut=(0,24),knee=(),seed=8); soil(F,75,st,[(f(-16,104),9),(f(150,118),9)],1.1,.8,.5)
    glasses(F); satchel(F,False); return F
def brute():
    """a huge one that has burst his shirt"""
    F=Fig(1.04); rng.seed(69); V=face(F,H.MAN,.8,.35); neck(F,'skin',1.34); st=len(F.f)
    BIG=[(78,19.5,14.5,-15.0),(86,21.6,18.0,-15.2),(95,22.4,19.6,-15.0),(104,21.6,17.8,-15.4),(114,21.4,15.0,-16.4),(124,21.4,13.0,-17.0),(131.5,19.6,10.6,-16.2),(137,14.2,7.4,-14.4),(142,8.2,5.4,-10.4)]
    ys=[78,83,90,97.5,105,112,119,126,132,137,141.4]; f,R=trunk(F,BIG,lambda a,c:'skin' if a<4 and (c<=3 or c>=10) or (a<3) else 'top',ys,fold=.5,dip=2.6)
    row=R[3]; 
    for i in (0,1,2,3,10,11,12,13): a,b=row[i],row[(i+1)%14]; F.both('top',[R[4][i]*V3(1.01,1,1.01),R[4][(i+1)%14]*V3(1.01,1,1.01),(a+b)/2*V3(1.03,1,1.03)-V3(0,rng.uniform(-3,2),0)],V3(a[0],0,a[2]+2),w_trunk,1.,.6)
    fat=lambda k:[(17.5,-3.7,1.6,8.6*k,9.0*k,0),(22.5,-1.3,.6,8.9*k,8.8*k,.1),(28,-.8,0,8.6*k,8.2*k,.2)]
    for s,x in ((1,30),(-1,24)):
        A=fat(1.)+[(34,-.5,0,7.8,7.4,.2),(39,-.3,-.2,7.0,6.8,.2),(43,-.1,-.6,6.8,6.8,.2),(47,-.1,-.4,7.4,7.2,.2),(53,-.1,0,7.2,6.6,.1),(59,0,0,5.8,5.2,.1),(64,0,0,4.4,3.8,0),(66.4,0,0,4.0,3.2,0)]
        sleeve(F,R,s,A,'skin'); hand(F,s,'hand',1.35,1.6)
        Q=[V3(s*x,132.+9.4*np.sin(a),-6.+9.6*np.cos(a)) for a in np.radians(90-36*np.arange(10))]; P=[V3(s*19,130.6+9.8*np.sin(a),-5.2+9.6*np.cos(a)) for a in np.radians(90-36*np.arange(10))]; F.loft([P,Q],'top',w_arm); fray(F,Q,(s,-.1,0),'top',w_arm,3.6,69+s)
    hs=[(f(30,117),7,6.5),(f(-140,112),7,7)]; tear(F,hs,('top',),9); flesh(F,BIG,[(c,12) for c,_,_ in hs],9,False,-.8); neckline(F,R,'top')
    n_br=len(F.f)
    for s in (1,-1):    # braces, one of them down
        a=[f(s*30,y,1.) for y in ((84,96,108,120,130) if s>0 else (84,88))]; G.strip(F,a,2.6,.4,'vesttrim',lambda p:V3(p[0]*.4,0,8.))
    band(F,shell([(78,20.2,15.2,-15.6),(86,22.2,18.6,-15.8)]),80.5,84.5,.6,'strap')
    f2=shell([(70,6,7,-9),(76,19.0,13.6,-14.6),(84,20.6,15.6,-14.8)]); r=[[f2(a,y) for a in range(0,360,30)] for y in (70.5,76,82.5)]; F.loft(r,'jeans',w_trunk); F.cap(r[0],V3(0,-1.,0),'jeans',w_trunk,.8)
    for s,c in ((1,0),(-1,26)):
        L=[(y,o+.9*ss(20,60,y),p,u*np.interp(y,[14,50,84],[1.12,1.24,1.3]),v*np.interp(y,[14,50,84],[1.12,1.2,1.24]),fo*1.2) for y,o,p,u,v,fo in LEG if y<90]
        if c: leg(F,s,46,1.25); Q=tube(F,[r for r in L if r[0]>c],8,'y','jeans',w_leg,s); fray(F,Q[-1],(0,-1,0),'jeans',w_leg,4.2,71)
        else: trousers(F,s,'jeans',L)
        boot(F,s)
    soil(F,85,st,[(hs[0][0],11),(f(-20,92),12)],1.2,1.1,.8); satchel(F,False); return F
def gaunt():
    """hardly more than bones: ribs, no shirt, bare feet, long fingers"""
    F=start(seed=70,hair='bald',jaw=1.15,hollow=1.5); st=len(F.f); THIN=[(78,13.6,8.6,-9.8),(86,12.6,6.8,-9.0),(94,11.4,5.6,-8.6),(102,12.4,7.4,-10.2),(112,14.6,9.4,-12.4),(122,16.2,9.6,-13.6),(131.5,15.8,8.2,-12.8),(136,12.2,5.8,-11.4),(140,6.8,4.6,-9.4)]
    ys=[80,86,92,97.5,100.5,103.5,106.5,109.5,112.5,115.5,118.5]; f=shell(THIN); A=C.A
    f,R=trunk(F,THIN,'skin',[80,86,92,99,105,111,118.5,125.5,131.5,136,140],fold=.15,dip=1.5)
    for y in (100.5,104.5,108.5,112.5,116.5):       # the ribs stand out
        for s in (1,-1):
            a=[f(s*x,y+abs(x-60)*-.03+(2.2 if x<30 else 0),.0) for x in (14,38,66,94,122)]; G.strip(F,a,1.9,.45,'skin',lambda p:V3(p[0],0,p[2]+2),tone=1.05)
    for y in range(92,130,6): b=f(180,y,0); F.slab([b+V3(-1.2,-1.6,.2),b+V3(1.2,-1.6,.2),b+V3(1.2,1.6,.2),b+V3(-1.2,1.6,.2)],1.1,V3(0,0,-1),'skin',w_trunk,1.05,.5)
    for s in (1,-1): sleeve(F,R,s,[(17.5,-3.7,2.0,5.0,5.8,0),(22.5,-1.6,.6,4.9,4.9,0),(28,-.9,0,4.2,4.0,0),(35,-.3,0,3.3,3.2,0),(41,0,-.3,3.2,3.4,0),(45,0,-.5,3.7,3.7,0),(50,0,0,3.4,3.2,0),(58,0,0,2.7,2.5,0),(66.4,0,0,2.6,2.0,0)],'skin'); hand(F,s,'hand',.8,2.6)
    legs(F,k=.84,cut=(52,38),knee=(),shoes='foot',seed=9); band(F,f,82,86,1.,'strap')
    c=f(-28,95); soil(F,95,st,[(c,9)],1.2,1.2,.9)
    n_hr=len(F.f); scalp(F,H.V,'thin'); retag(F,OPT_HAIR,n_hr); bandana_mask(F); return F
def helmet(F):
    g=G.on_head(F,G.CROWN,1.5,tilt=.06,lift=.3); A=np.arange(12)*30.; low=lambda a:13.4+3.4*max(np.cos(np.radians(a)),0)-1.2*max(-np.cos(np.radians(a)),0)
    G.hload(F,[[g(a,max(y,low(a)) if i else low(a),.0) for a in A] for i,y in enumerate((13,17.4,20.4,23.2,25.2,26.1))],'hat',lambda i,k:1.+.03*((k%2)*2-1)); F.add('hat',[g(a,26.1)*F.hs+HEAD for a in A],V3(0,1,0),w_head,1.04)
    G.hload(F,[[g(a,low(a),-1.6) for a in A],[g(a,low(a)-.3,.9) for a in A],[g(a,low(a)+.7,.9) for a in A],[g(a,low(a)+.9,.0) for a in A]],'hattrim',c=V3(0,15,-1))
    for s in (1,-1): P=[V3(s*9.4,13.4,1.6),V3(s*8.6,6.,1.4),V3(s*6.4,-1.,4.4),V3(s*1.,-4.0,8.6)]; G.strip(F,[p*F.hs+HEAD for p in P],1.,.25,'strap',lambda p:V3(p[0],(p[1]-150)*.3,3),w=w_head)
def plates(F,rows,pouches,mat='vest'):
    """a carrier with a plate before and behind, a strap over each shoulder"""
    f=shell(grow(rows,1.6)); ys=(95,101,113,123,128)
    for m in (0,180):
        A=[m+a for a in (-52,-34,-12,12,34,52)]; wd=lambda i:1. if i<3 else .82 if i==3 else .62
        P=[[f(m+(a-m)*wd(i),y,1.7 if 0<i<4 else .9) for a in A] for i,y in enumerate(ys)]; o=V3(0,0,1 if m==0 else -1)
        for i in range(4):
            for k in range(5): q=[P[i][k],P[i][k+1],P[i+1][k+1],P[i+1][k]]; F.add(mat,q,V3(sum(q)[0]/12,0,o[2]*8),w_trunk,1.+.03*((i+k)%2))
        ring=[P[0][k] for k in range(6)]+[P[i][5] for i in range(1,5)]+[P[4][k] for k in range(4,-1,-1)]+[P[i][0] for i in range(3,0,-1)]; c=sum(ring)/len(ring); n=len(ring)
        for k in range(n): a,b=ring[k],ring[(k+1)%n]; F.add(mat,[a,b,b-o*2.4,a-o*2.4],(a+b)/2-c,w_trunk,.72)
    for s in (1,-1):
        G.strip(F,[f(s*22,126,1.),f(s*34,133,.5),V3(s*10.9,137.7,-3.2),f(s*146,133,.5),f(s*158,126,1.)],4.2,.6,mat,lambda p:V3(p[0]*.2,(p[1]-122)*.7,(p[2]+3)*.7))
        G.strip(F,[f(s*a,104,.6) for a in (50,72,94,118,130)],6.,.6,mat,lambda p:V3(p[0],0,p[2]+2),tone=.9)
    for a0,a1,y0,y1,l in pouches: plate(F,f,a0,a1,y0,y1,l,mat,off=1.5,tone=1.05); plate(F,f,a0-1,a1+1,y1-3,y1+.6,l+.6,'vesttrim',off=1.5,tone=1.05)
    return f
def police():
    """a police officer: uniform shirt, vest, belt and cap"""
    F=start(seed=71,hair='none',jaw=1.05,base=H.MAN); n_cap=len(F.f); put(F,G.cap(False)); retag(F,OPT_HAT,n_cap)
    put(F,G.tucked('short',H.MAN,1.)); n_hr=len(F.f); scalp(F,H.MAN,'short'); retag(F,OPT_HAIR,n_hr)
    st=len(F.f); rows=grow(TEE,.5); f,R=top(F,rows,'top',10,(0,36),1.,.2,'trim',hem=0,rags=3.); n_v=len(F.f); g=plates(F,rows,[(-40,-16,98,106,2.),(14,36,98,108,2.4)])
    plate(F,g,14,30,118,123,.6,'metal',off=1.9); band(F,f,80.5,85.5,.9,'strap')
    for a0,a1,y0,y1,l in ((58,78,76,87,2.6),(-84,-60,70,88,3.2),(-52,-34,79,87,2.),(140,160,79,87,2.2)): plate(F,f,a0,a1,y0,y1,l,'vesttrim',off=.9)
    G.strip(F,[f(38,121,3.),f(38,129,3.)],3.,2.2,'vesttrim',lambda p:V3(4,0,8.),tone=1.1); retag(F,OPT_VEST,n_v)   # the radio; all of it can be taken off
    legs(F,k=1.,cut=(0,0),knee=(1,),seed=10); c=V3(-22,133,-2); soil(F,105,st,[(c,10),(V3(8.2,50,8),8)],1.1,.9,.5)
    glasses(F); return F
def soldier():
    """a soldier: field jacket, plates with magazine pouches, helmet, cargo trousers"""
    F=start(seed=72,hair='none',jaw=.5,gore=.8,base=H.MAN,blind=1); n_h=len(F.f); helmet(F); retag(F,{'hat':'opt_hat','hattrim':'opt_hattrim','strap':'opt_hattrim'},n_h)
    n_hr=len(F.f); scalp(F,H.MAN,'short'); retag(F,OPT_HAIR,n_hr)
    st=len(F.f); rows=grow(TEE,1.); f,R=top(F,rows,'top',11,(49,0),1.,.6,'trim',ys=[76,80]+YS[2:],hem=0,rags=3.6); band(F,f,76,79.5,.3,'trim'); n_v=len(F.f)
    plates(F,rows,[(-46,-20,97,107,2.8),(-13,13,97,107,2.8),(20,46,97,107,2.8),(-34,-10,115,122,1.8),(126,150,100,110,3.),(-160,-120,99,113,3.4)]); retag(F,OPT_VEST,n_v)
    legs(F,k=1.02,cut=(0,0),knee=(-1,),seed=11); put(F,C.cargo(False)); c=f(-62,92); hs=[(c,5.5,5)]; tear(F,hs,('top',),11); flesh(F,TEE,[(c,9)],11); soil(F,115,st,[(c,10),(V3(-8.2,50,8),8)],1.,.8,.5,mud=1.2)
    satchel(F,False); bandana_mask(F); return F
FIGURES=[shirt,jacket,tee,hoodie,vestman,worker,skirt,suit,brute,gaunt,police,soldier]
