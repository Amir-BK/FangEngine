# A quick look at the dead: bash tools/planar-figures.sh --dead [NAME ...]. One picture, build/shape/dead.png: each from the front, half turned and from behind, and the head.
import os,sys,time,numpy as np,body as B
COLS=[dict(top=a,jeans=b,hair=c,skin=d,shirt=e) for a,b,c,d,e in (((122,112,92),(78,86,100),(82,66,52),(142,152,132),(168,160,144)),((84,92,76),(84,80,72),(58,50,46),(150,156,140),(150,146,136)),((128,92,84),(72,82,98),(66,52,44),(148,158,146),(150,146,136)),((78,84,96),(92,86,74),(60,52,46),(134,146,130),(150,146,136)))]
FIX={'worker':dict(vest=(176,104,48),vesttrim=(150,92,46),hat=(150,120,62),metal=(176,174,150)),'police':dict(top=(70,80,100),jeans=(52,58,72),vest=(46,48,54),vesttrim=(40,42,48),hat=(48,54,70),hattrim=(36,38,46),strap=(40,38,38)),'soldier':dict(top=(104,106,80),jeans=(98,100,78),vest=(84,84,62),vesttrim=(70,70,52),hat=(90,92,68),hattrim=(74,76,58)),'suit':dict(top=(74,74,80),jeans=(68,68,74),vesttrim=(116,50,46))}
def one(a):
    name,F,i=a; import dead as D; import thin as X; h=getattr(D,name)(); lod=os.environ.get('LOD','full'); F=(X.near(h) if lod=='near' else X.far(h) if lod=='far' else h).f; from view import render; from PIL import Image
    c=COLS[i%4]; k=dict(c); sh=k.pop('shirt'); k.update(tee=c['top'],hand=c['skin'],lip=(120,66,62),white=(206,204,172),iris=(70,52,40),dark=(46,30,28),under=sh,shirt_=sh); k.update(trim=tuple(int(v*.8) for v in c['top'])); k.update(FIX.get(name,{})); 
    if name in FIX and 'top' in FIX[name]: k['trim']=tuple(int(v*.8) for v in FIX[name]['top'])
    B.COL.update(k); G=B.Fig(); G.f=F; T,C,N=B.pose(G)
    im=[render(T,C,y,normals=N,center=(0,86,0),span=190,size=420,ss=1).crop((90,0,330,420)) for y in (0,-40,150)]+[render(T,C,-32,normals=N,center=(0,150,0),span=46,size=420,ss=1).crop((60,0,360,420))]
    o=Image.new('RGB',(1020,420)); x=0
    for m in im: o.paste(m,(x,0)); x+=m.width
    return name,len(T),o
def sheet(figs,path,only=None):
    from concurrent.futures import ProcessPoolExecutor; from PIL import Image,ImageDraw
    jobs=[(n,F,i) for i,(n,F) in enumerate(figs) if not only or n in only]
    with ProcessPoolExecutor(8) as p: R=list(p.map(one,jobs))
    c=2; W=Image.new('RGB',(1020*c,420*((len(R)+c-1)//c)))
    for i,(n,t,o) in enumerate(R): ImageDraw.Draw(o).text((8,8),'%s %d'%(n,t),(255,255,255)); W.paste(o,(1020*(i%c),420*(i//c)))
    path=path.replace('.png','-%s.png'%os.environ.get('LOD','full')); W.save(path); print(' '.join('%s %d'%(n,t) for n,t,_ in R))
if __name__=='__main__':
    import dead as D
    t=time.time(); os.makedirs('../../build/shape',exist_ok=True); names=sys.argv[1:]
    F=[(f.__name__,None) for f in D.FIGURES]; sheet(F,'../../build/shape/dead.png',names); print('%.0f s'%(time.time()-t))
