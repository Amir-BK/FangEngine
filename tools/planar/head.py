import numpy as np
# x: to the side (half a head), h: cm over the head joint, z: before the skull's middle
V=dict(
 crown=(0,23.4,-1.5), top=(0,21.6,5.2), hl=(0,18.4,8.3), fore=(0,15.4,9.5), glab=(0,13.0,9.9), root=(0,11.5,9.2), bridge=(0,9.3,11.0), tip=(0,7.3,12.6), sept=(0,6.35,11.3),
 phil=(0,5.7,10.3), lipt=(0,4.45,10.65), seam=(0,3.75,10.2), lipb=(0,2.8,10.4), dent=(0,1.7,9.7), chin=(0,.3,10.2), chinb=(0,-1.0,9.0), throat=(0,.2,3.6),
 topa=(4.0,21.2,4.4), hla=(4.0,18.2,7.7), forea=(4.0,15.4,8.9), temh=(6.6,17.6,4.6), tem=(7.5,14.3,4.6), temb=(7.6,11.8,4.0), sidt=(7.0,20.0,-1.0), sid=(8.1,14.5,-1.0), 
 bri=(1.2,12.7,10.0), brm=(3.7,13.4,9.6), bro=(6.2,12.8,7.5),
 nr=(1.05,11.2,8.9), nb=(.8,9.3,10.7), nt=(.85,7.5,12.1), nw=(1.75,6.95,10.4), nc=(2.05,8.0,9.3), nn=(1.2,6.3,10.8), ns=(1.75,9.6,9.1),
 ei=(1.7,10.75,8.75), eu1=(2.65,11.32,9.1), eu2=(4.1,11.36,8.75), eo=(5.1,10.8,7.7), el2=(4.1,10.2,8.45), el1=(2.7,10.15,8.8),
 u0=(1.7,11.7,9.1), u1=(2.7,12.25,9.5), u2=(4.4,12.35,9.1), u3=(5.8,11.6,7.5),
 l1=(2.6,9.2,9.2), l2=(4.4,9.3,8.8), l3=(5.8,10.1,7.4),
 ck=(4.3,8.1,9.0), cko=(6.7,9.0,6.6), zyg=(7.8,10.2,3.6),
 earf=(8.1,11.8,.2), earm=(8.0,8.0,.3), jawc=(7.2,3.6,.4), jawb=(6.4,2.4,-.2),
 q1=(2.9,6.0,9.4), q2=(3.5,3.6,8.8), q3=(5.7,5.8,7.2), q4=(7.4,6.2,3.6),
 mc=(2.75,3.6,9.1), lp=(.95,4.55,10.45), lm=(1.3,3.7,9.95), lb=(1.35,2.9,10.05),
 cs=(2.5,1.0,9.2), cb=(2.4,-.8,7.9), jm=(5.3,1.6,5.4), jmb=(4.5,.6,4.4), thr=(3.6,1.4,.4), thrb=(0,2.5,-1),
 bs=(8.0,13.5,-5.2), bb=(5.6,13.5,-9.0), bm=(0,13.5,-10.3), ts=(5.2,20.6,-6.6), tb=(0,21.0,-7.4), ns1=(7.0,6.4,-3.6), nb1=(4.7,5.6,-7.2), nm=(0,5.4,-8.3), 
 nk1=(5.6,1.5,-3.8), nk2=(3.8,1.0,-6.4), nk3=(0,1.0,-7.2))
S='skin';B='beard';L='lip'
F=[ # region, tone, corners
 (S,1.02,'hl fore forea hla'),(S,1.0,'top hl hla topa'),(S,1,'crown top topa'),(S,1,'crown topa sidt'),(S,1,'topa hla temh sidt'),
 (S,1.03,'fore glab bri'),(S,1.03,'fore bri brm forea'),(S,.98,'hla forea tem temh'),(S,.98,'forea brm bro'),(S,.97,'forea bro tem'),(S,.96,'tem bro temb'),
 (S,.97,'temh tem sid sidt'),(S,.97,'tem temb earf sid'),
 (S,1.0,'glab root nr bri'),(S,1.04,'root bridge nb nr'),(S,1.06,'bridge tip nt nb'),(S,.99,'nr nb ns'),(S,.98,'nb nt nw nc'),(S,.98,'nb nc ns'),
 (S,.86,'tip sept nn nt'),(S,.84,'nt nn nw'),(S,.80,'sept phil nn'),(S,.82,'nn phil q1'),(S,.86,'nw nn q1'),(S,.97,'nc nw q1'),
 # round the eye
 (S,.93,'bri nr u0'),(S,.86,'bri u0 u1 brm'),(S,.86,'brm u1 u2'),(S,.88,'brm u2 u3 bro'),(S,.93,'bro u3 temb'),
 (S,.97,'u0 nr ei'),(S,.99,'u0 ei eu1 u1'),(S,1.0,'u1 eu1 eu2 u2'),(S,.97,'u2 eu2 eo u3'),
 (S,.95,'nr ns ei'),(S,.93,'ei ns l1 el1'),(S,.94,'el1 l1 l2 el2'),(S,.94,'el2 l2 l3 eo'),(S,.96,'eo l3 u3'),
 (S,.97,'u3 l3 zyg temb'),
 # cheeks
 (S,1.02,'ns nc l1'),(S,1.03,'nc q1 ck l1'),(S,1.05,'l1 ck l2'),(S,1.05,'l2 ck cko l3'),(S,1.0,'l3 cko zyg'),
 (S,.99,'temb zyg earf'),(S,.97,'zyg earm earf'),(S,.98,'cko q4 zyg'),(B,.95,'zyg q4 earm'),
 (S,1.0,'ck q1 q3'),(S,.99,'ck q3 cko'),(S,.97,'cko q3 q4'),
 (S,1.0,'q1 q2 q3'),(B,.98,'q3 q2 jm'),(B,.96,'q3 jm q4'),(B,.95,'q4 jm jawc'),(B,.95,'q4 jawc earm'),
 # mouth
 (B,1.0,'phil lipt lp'),(B,1.0,'phil lp mc q1'),(B,1.0,'q1 mc q2'),
 (L,.90,'lipt seam lm lp'),(L,.90,'lp lm mc'),(L,1.05,'seam lipb lb lm'),(L,1.05,'lm lb mc'),
 (B,.92,'lipb dent lb'),(B,.95,'lb dent cs'),(B,.97,'lb cs q2 mc'),(B,1.02,'dent chin cs'),
 (B,.98,'q2 cs jm'),(B,.92,'chin chinb cb cs'),(B,.92,'cs cb jmb jm'),(B,.90,'jm jmb jawb jawc'),
 (S,.82,'chinb throat cb'),(S,.82,'cb throat jmb'),(S,.84,'jmb throat thr jawb'),(S,.86,'throat thrb thr'),
 # behind
 (S,.96,'earf earm bs sid'),(S,.94,'earm ns1 bs'),(S,.94,'earm jawc jawb ns1'),(S,.94,'sid bs ts sidt'),(S,.94,'crown sidt ts tb'),(S,.94,'bs bb ts'),(S,.94,'ts bb bm tb'),
 (S,.94,'bs ns1 nb1 bb'),(S,.94,'bb nb1 nm bm'),(S,.92,'ns1 jawb nk1'),(S,.92,'jawb thr nk1'),(S,.92,'ns1 nk1 nk2 nb1'),(S,.92,'nb1 nk2 nk3 nm'),
]
EAR=dict(a=(8.0,12.4,-.2),b=(7.8,7.6,.2),r1=(8.9,13.3,-1.2),r2=(9.7,12.6,-3.0),r3=(9.6,10.0,-3.5),r4=(8.7,7.3,-1.4),c=(8.25,10.4,-1.5),k=(7.9,11.6,-3.0),k2=(7.7,8.6,-2.2))
EF=[('ear',1.0,'a r1 c'),('ear',1.0,'r1 r2 c'),('ear',.92,'r2 r3 c'),('ear',1.02,'r3 r4 c'),('ear',.98,'r4 b c'),('ear',.72,'b a c'),
    ('back',.9,'a k r1'),('back',.9,'r1 k r2'),('back',.9,'r2 k k2 r3'),('back',.9,'r3 k2 r4'),('back',.9,'r4 k2 b')]
def changed(**k):
    """the head with some of its corners moved by (x, h, z)"""
    v=dict(V)
    for n,d in k.items(): v[n]=tuple(a+b for a,b in zip(v[n],d))
    return v
# The man: the plain head with a longer, squarer jaw, and the hollow of the cheek one plane from the bone down to it.
MAN=changed(chin=(0,-.55,.15),chinb=(0,-.6,0),cs=(.45,-.5,.1),cb=(.5,-.6,0),jm=(.45,-.55,.25),jmb=(.6,-.6,.1),jawc=(.15,-.7,.2),jawb=(.3,-.8,0),
 q3=(-.15,-.1,-.25),q4=(-.1,-.1,-.1),q2=(.2,-.2,-.1),q1=(.15,-.1,-.15),ck=(.25,.35,-.1),cko=(-.05,.1,.1),dent=(0,-.2,0),
 brm=(0,-.3,.25),bri=(0,-.2,.15),bro=(0,-.25,.2),lp=(0,-.05,0),lb=(0,.1,0),lipb=(0,.12,-.05),tip=(0,-.1,0),bridge=(0,.1,.25),nb=(0,.1,.2),eu1=(0,-.08,0),eu2=(0,-.1,0),l1=(0,-.1,-.1),l2=(0,-.1,-.05))
# The woman: smaller below the eyes, no ridge over them, a finer nose, fuller lips.
WOMAN=changed(chin=(0,.55,-.25),chinb=(0,.6,-.3),cs=(-.75,.5,-.3),cb=(-.8,.55,-.3),jm=(-.75,.6,-.2),jmb=(-.6,.5,-.1),jawc=(-.65,.5,0),jawb=(-.7,.5,0),earm=(-.35,0,0),earf=(-.3,0,0),
 q4=(-.6,0,-.05),q3=(-.45,.1,.1),q2=(-.35,.2,-.05),q1=(-.15,0,0),zyg=(-.4,0,0),cko=(-.35,.15,.1),ck=(-.1,.35,.1),thr=(-.4,0,0),
 brm=(0,.15,-.45),bri=(0,.1,-.4),bro=(-.3,.15,-.25),glab=(0,0,-.35),tem=(-.35,0,-.1),temb=(-.35,0,0),temh=(-.2,0,0),sid=(-.3,0,0),sidt=(-.2,0,0),forea=(0,0,.1),fore=(0,0,.15),
 tip=(0,.35,-.75),nt=(-.15,.3,-.65),nw=(-.3,.15,-.4),nc=(-.35,0,-.1),nn=(-.15,.2,-.4),sept=(0,.3,-.4),bridge=(0,.1,-.5),nb=(-.12,.1,-.4),root=(0,0,-.2),nr=(-.05,0,-.1),ns=(-.2,0,-.05),
 eu1=(0,.18,0),eu2=(.1,.22,0),eo=(.2,.25,0),el1=(0,-.1,0),el2=(.05,-.05,0),u1=(0,.25,-.2),u2=(0,.3,-.2),u0=(0,.1,-.15),u3=(0,.25,-.1),
 lipt=(0,.05,.15),lp=(-.05,.1,.15),mc=(-.25,.05,0),lipb=(0,-.3,.15),lb=(0,-.3,.15),dent=(0,.1,-.15),phil=(0,.1,-.15),bs=(-.3,0,0),ns1=(-.6,0,0),nb1=(-.4,0,0),nk1=(-.5,0,0))
WBROW=[((1.45,12.75,10.0),.5),((4.0,13.3,9.4),.5),((6.1,12.5,7.5),.2)]
PAL=dict(skin=(190,146,118),beard=(142,108,88),lip=(168,112,96),ear=(192,138,112),back=(180,134,108),hair=(70,54,44),white=(196,190,178),iris=(78,60,46),pupil=(26,22,22),lash=(60,42,36),brow=(66,50,42))
def clip(poly,opening):
    # convex opening (x,h)
    out=[np.array(p,float) for p in poly]; n=len(opening); c=np.mean(opening,axis=0)
    for i in range(n):
        a,b=np.array(opening[i][:2],float),np.array(opening[(i+1)%n][:2],float); nn=np.array([-(b-a)[1],(b-a)[0]])
        if nn@(c[:2]-a)<0: nn=-nn
        new=[]
        for j in range(len(out)):
            p,q=out[j],out[(j+1)%len(out)]; dp,dq=nn@(p-a),nn@(q-a)
            if dp>=0: new.append(p)
            if (dp>=0)!=(dq>=0): new.append(p+(q-p)*dp/(dp-dq))
        out=new
        if not out: return []
    return out
def half(poly,a,b,keep):
    a,b=np.array(a,float),np.array(b,float); nn=np.array([-(b-a)[1],(b-a)[0]])*keep; new=[]
    for j in range(len(poly)):
        p,q=np.array(poly[j],float),np.array(poly[(j+1)%len(poly)],float); dp,dq=nn@(p-a),nn@(q-a)
        if dp>=0: new.append(p)
        if (dp>=0)!=(dq>=0): new.append(p+(q-p)*dp/(dp-dq))
    return new
def minus(poly,hole):
    """what is left of a convex polygon round a convex hole (counter-clockwise), in convex pieces"""
    left=list(poly); out=[]
    for i in range(len(hole)):
        a,b=hole[i],hole[(i+1)%len(hole)]
        piece=half(left,a,b,-1)
        if len(piece)>2: out.append(piece)
        left=half(left,a,b,1)
        if len(left)<3: break
    return out
EYE=(3.4,10.9)
BROW=[((1.25,12.15,10.4),.95),((3.8,12.8,10.05),.95),((6.3,12.15,7.8),.4)]
def polys(V=V,F=F,line=BROW):
    """every polygon of half a head: (region,tone,[points],outward)"""
    c=np.array((0,9.5,1.0)); P=[]
    for r,t,names in F:
        p=[np.array(V[n],float) for n in names.split()]; P.append((r,t,p,np.mean(p,axis=0)-c))
    for r,t,names in EF:
        p=[np.array(EAR[n],float) for n in names.split()]; m=np.mean(p,axis=0)
        P.append((r,t,p,np.array((.4,0,1.0)) if r=='ear' else np.array((.5,0,-1.0)) if names!='a k r1' else np.array((0,1,0))))
    # the eye
    op=[V[n] for n in 'ei eu1 eu2 eo el2 el1'.split()]
    A=np.array([[x,h,1] for x,h,z in op],float); sol=np.linalg.lstsq(A,np.array([o[2] for o in op]),rcond=None)[0]
    at=lambda x,h,o: np.array((x,h,sol@np.array((x,h,1))+o))
    out=np.array((.2,0,1.))
    out=np.array((.2,0,1.))
    cx,ch=EYE
    ring=lambda rad,n,o:[(cx+rad*np.cos(a),ch+rad*np.sin(a)) for a in np.radians(np.arange(n)*360/n+o)]
    op2=[(x,h) for x,h,z in op]
    for reg,outer,hole in (('white',op2,ring(.74,6,30)),('iris',clip(ring(.74,6,30),op2),ring(.34,4,45)),('pupil',clip(ring(.34,4,45),op2),None)):
        for q in (minus(outer,hole) if hole else [outer]):
            if len(q)>2: P.append((reg,1,[at(x,h,-.05) for x,h in q],out))
    up=[np.array(V[n],float) for n in 'ei eu1 eu2 eo'.split()]
    w=[.03,.2,.22,.1]
    for i in range(3):
        d=lambda j,s: up[j]+np.array((0,s*w[j],.10))
        P.append(('lash',1,[d(i,-.35),d(i+1,-.35),d(i+1,.75),d(i,.75)],out))
    # retractable upper eyelid shutter tucked inside the upper eye ridge when open; moves down with Eyelid bone on blink
    for i in range(3):
        lo0=up[i]+np.array((0,-.06,.02)); lo1=up[i+1]+np.array((0,-.06,.02))
        hi0=up[i]+np.array((0,1.22,-.18)); hi1=up[i+1]+np.array((0,1.22,-.18))
        P.append(('eyelid',.96,[lo0,lo1,hi1,hi0],out))
    # the brow: a bar with an upper and a front plane
    for i in range(2):
        (p,a),(q,b)=line[i],line[i+1]; p,q=np.array(p),np.array(q)
        up=lambda s:np.array((0,s,-.12*s)); back=np.array((-.12,.25,-.7))
        P.append(('brow',1.0,[p,q,q+up(b),p+up(a)],out)); P.append(('brow',1.12,[p+up(a),q+up(b),q+up(b)+back,p+up(a)+back],np.array((0,1,.2)))); P.append(('brow',.8,[p,q,q+back*np.array((1,0,1)),p+back*np.array((1,0,1))],np.array((0,-1,.2))))
    P.append(('brow',.9,[np.array(line[0][0]),np.array(line[0][0])+np.array((0,.95,-.1)),np.array(line[0][0])+np.array((0,.9,-.8)),np.array(line[0][0])+np.array((0,0,-.8))],np.array((-1,0,0))))
    return P
def tris(P,both=True):
    T=[];C=[]
    for r,t,p,out in P:
        for s in ((1,-1) if both else (1,)):
            q=[a*np.array((s,1,1)) for a in p]; o=out*np.array((s,1,1))
            for i in range(1,len(q)-1):
                a,b,c=q[0],q[i],q[i+1]; n=np.cross(b-a,c-a)
                if np.linalg.norm(n)<1e-9: continue
                if n@o<0: b,c=c,b
                T.append((a,b,c)); C.append(np.array(PAL[r],float)*t)
    return np.array(T),np.array(C)
def holes():
    from collections import Counter
    e=Counter()
    for r,t,n in F:
        n=n.split()
        for i in range(len(n)): e[frozenset((n[i],n[(i+1)%len(n)]))]+=1
    mid={k for k,v in V.items() if v[0]==0}
    return [tuple(k) for k,v in e.items() if (v!=2 and not k<=mid) or v>2]
if __name__=='__main__':
    print('open edges',holes())
    from view import sheet
    T,C=tris(polys()); print(len(T))
    sheet(T,C,[0,-35,35,-80],'../../build/shape/head.png')
