# Fewer triangles for the same figure: collapses the edge that changes the shape least, again and again (quadric errors, Garland and Heckbert), always
# onto one of its two points, so that a point keeps its bones, its blood and its dirt. Edges between two materials and open edges are held in place.
import heapq,numpy as np, body as B
def bones(w):
    a,b,k=w; d={a:1-k}; d[b]=d.get(b,0)+k; return d
def apart(u,v): return sum(abs(u.get(n,0)-v.get(n,0)) for n in set(u)|set(v))
def thin(F,want,care=lambda p,mat:1.,joint=.5,keep=lambda p:False,stain=.5):
    """F with about `want` triangles; care(point, material): how much a plane there counts; joint: what it costs to give a point other bones,
    stain: to change how bloody it is; keep(point): one that stays"""
    ids,P,W=({},[],[]); T=[]
    for mat,tone,q,w,bl,di in F.f:
        k=[]
        for p,x in zip(q,w):
            n=tuple(np.round(p,1))
            if n not in ids: ids[n]=len(P); P.append(np.array(p,float)); W.append(x)
            k.append(ids[n])
        for i in range(1,len(k)-1):
            c=(0,i,i+1)
            if len({k[j] for j in c})==3: T.append([[k[j] for j in c],mat,tone,[(bl[j],di[j]) for j in c]])
    D=[bones(w) for w in W]; hold=[keep(p) for p in P]; red=[0.]*len(P)
    for k,_,_,x in T:
        for j,c in zip(k,x): red[j]=max(red[j],B.ss(.3,.7,c[0]))
    at=[set() for _ in P]; Q=np.zeros((len(P),4,4)); edge={}
    def cross(k): a,b,c=(P[i] for i in k); return np.cross(b-a,c-a)
    for i,(k,mat,_,_) in enumerate(T):
        n=cross(k); l=np.linalg.norm(n)
        for j in range(3): at[k[j]].add(i); edge.setdefault((min(k[j],k[(j+1)%3]),max(k[j],k[(j+1)%3])),[]).append(i)
        if l<1e-9: continue
        n=n/l; q=np.append(n,-n@P[k[0]]); q=np.outer(q,q)*l*.5*care(sum(P[j] for j in k)/3,mat)
        for j in k: Q[j]+=q
    for (a,b),f in edge.items():
        if len(f)==1 or len({T[i][1] for i in f})>1:
            e=P[b]-P[a]; n=np.cross(e,cross(T[f[0]][0])); l=np.linalg.norm(n)
            if l>1e-9: n/=l; q=np.append(n,-n@P[a]); q=np.outer(q,q)*(e@e)*(.5 if len(f)==1 else .8)*care((P[a]+P[b])/2,T[f[0]][1]); Q[a]+=q; Q[b]+=q
    ver=[0]*len(P); heap=[]; alive=len(T); dead=[False]*len(T)
    def push(u,v):
        for a,b in ((u,v),(v,u)):
            if hold[a]: continue
            h=np.append(P[b],1.); d=P[a]-P[b]; heapq.heappush(heap,(float(h@(Q[a]+Q[b])@h)+(joint*apart(D[a],D[b])+stain*abs(red[a]-red[b]))*float(d@d)+1e-4*float(d@d),a,b,ver[a],ver[b]))
    for a,b in edge: push(a,b)
    while alive>want and heap:
        c,a,b,x,y=heapq.heappop(heap)
        if ver[a]!=x or ver[b]!=y or not at[a]: continue
        ok=True
        for i in at[a]-at[b]:
            k=T[i][0]; n=cross(k); m=cross([b if j==a else j for j in k]); l=np.linalg.norm(n)*np.linalg.norm(m)
            if l<1e-9 or n@m<.25*l: ok=False; break
        if not ok: continue
        have={T[i][1]:T[i][3][T[i][0].index(b)] for i in at[b]}
        for i in list(at[a]):
            t=T[i]
            if b in t[0]:
                for j in t[0]: at[j].discard(i)
                dead[i]=True; alive-=1; continue
            j=t[0].index(a); t[0][j]=b; t[3][j]=have.get(t[1],t[3][j]); at[b].add(i)
        at[a]=set(); Q[b]+=Q[a]; ver[a]+=1; ver[b]+=1
        for v in {j for i in at[b] for j in T[i][0]}-{b}: push(b,v)
    G=B.Fig(F.hs)
    for t,d in zip(T,dead):
        if not d: G.f.append((t[1],t[2],[P[j] for j in t[0]],[W[j] for j in t[0]],[x[0] for x in t[3]],[x[1] for x in t[3]]))
    G.t=['base']*len(G.f); return G
def near(F,want=2650):
    # the face stays as it is cut; boots, undersides and what lies behind other cloth give first
    return thin(F,want,lambda p,m:4. if p[1]>144 else 1.8 if m.startswith('opt_') else .35 if p[1]<14 else .6 if m in ('dark','lace','sole') else 1.,.5,lambda p:139<p[1]<160 and p[2]>7.4 and abs(p[0])<7,.3)
def far(F,want=850):
    a,b=getattr(F,'locks',(0,0)); lmat=F.f[a][0] if b and a<len(F.f) else 'hair'
    G=B.Fig(F.hs); G.f=[f for i,f in enumerate(F.f) if not a<=i<b and f[0] not in ('lace','opt_glass','opt_face') and not (f[0]=='white' and f[2][0][1]<150)]   # no laces, no teeth, no tiny face accessories
    X=B.Fig(F.hs)
    if b:   # long hair: thin locks would go first, so a curtain hangs in their place
        R=[[np.array((s*x,y,z))*F.hs+B.HEAD for s,x,z in ((1,x1,z1),(1,x1+.6,-1.),(1,6.4,-9.),(-1,6.4,-9.),(-1,x1+.6,-1.),(-1,x1,z1))] for y,x1,z1 in ((15.,8.2,3.6),(2.,9.4,4.6),(-9.,9.8,3.4))]
        for i in range(2):
            for k in range(5): q=[R[i][k],R[i][k+1],R[i+1][k+1]-np.array((0,(k%2)*3.5*i,0)),R[i+1][k]-np.array((0,((k+1)%2)*3.5*i,0))]; X.both(lmat,q,sum(q)/4-np.array((0,sum(q)[1]/4,-1.)),B.w_dead_long,1.,.7)
    n=sum(len(f[2])-2 for f in X.f); G=thin(G,want-n,lambda p,m:7. if m in ('hair','opt_hair') else 3. if m in ('opt_hat','opt_pack','opt_vest') else 3. if m in ('dark','white') and p[1]>144 else 2.2 if p[1]>140 else .8 if p[1]<14 else 3. if abs(p[0])>66 else .3 if m in ('dark','metal') else 1.,.25,stain=.35); G.f+=X.f; G.t=['base']*len(G.f); return G
