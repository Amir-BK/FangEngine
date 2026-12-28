# Puts the planar figures together: body.py (bodies, hair, beards, the zombie), clothes.py and gear.py. Run by tools/planar-figures.sh.
import os,sys,numpy as np, head as H, body as B, clothes as C, gear as G
from body import only,join,shaven,show,table,COL
here=os.path.dirname(os.path.abspath(__file__)); out=os.path.join(here,'..','..','build','shape'); os.makedirs(out,exist_ok=True)
def everything():
    B.rng.seed(7); m,w,z,T=B.man(),B.woman(),B.zombie(),{}
    T['ZOMBIE']=z
    for who,F,V,hs in (('MAN',m,H.MAN,1.),('WOMAN',w,H.WOMAN,.955)):
        her=who=='WOMAN'
        for tag,n in (('base',''),('tee','_TEE'),('jeans','_JEANS')): T[who+n]=only(F,tag)
        for n,f in (('JACKET',C.jacket),('HOODIE',C.hoodie),('BARE',C.bare),('VEST',C.vest),('SHORTS',C.shorts),('CARGO',C.cargo)): T[who+'_'+n]=f(her)
        for i,n in enumerate(('SHIRT','JACKET','VEST')): T['%s_STRAPS_%s'%(who,n)]=G.straps(her,i)
        T[who+'_BELT']=G.belt(her)
        for n in B.CUTS:
            B.rng.seed(11); T['%s_HAIR_%s'%(who,n.upper())]=B.cut(n,V,hs); B.rng.seed(11); T['%s_TUCKED_%s'%(who,n.upper())]=G.tucked(n,V,hs)
        for n in B.BEARDS: T['%s_BEARD_%s'%(who,n.upper())]=B.beard(n,V,hs)
        for n,f in G.HATS.items(): T['%s_%s'%(who,n)]=f(her)
    for n,f in G.PACKS.items(): T['PACK_'+n]=f()
    return T
def export(T,path):
    o="// Made by tools/planar-figures.sh; do not edit. The planar figures and what they wear (planar.rs builds the meshes from it).\n// A point: x, y, z in 0.01 cm (rest pose, from the feet), bone, second bone, the second one's share of 255, blood, dirt.\n// A face: its corners (the last is the first again for a triangle), material (planar.rs), tone in hundredths.\n"
    open(path,'w',newline='\n').write(o+''.join(table(f,n) for n,f in T.items()))
LOOKS={ # for --picture: which tables make a figure
 'man':'MAN MAN_TEE MAN_JEANS MAN_HAIR_SHORT','woman':'WOMAN WOMAN_TEE WOMAN_JEANS WOMAN_HAIR_BUN',
 'jacket':'MAN MAN_JACKET MAN_JEANS MAN_HAIR_SHORT','hoodie':'WOMAN WOMAN_HOODIE WOMAN_JEANS WOMAN_HAIR_LONG','bare':'MAN MAN_BARE MAN_SHORTS MAN_HAIR_SHORT',
 'ponytail':'WOMAN WOMAN_TEE WOMAN_JEANS WOMAN_HAIR_PONYTAIL','bob':'WOMAN WOMAN_JACKET WOMAN_JEANS WOMAN_HAIR_BOB',
 'vest':'MAN MAN_TEE MAN_VEST MAN_JEANS MAN_CARGO MAN_HAIR_SHORT','bare-her':'WOMAN WOMAN_BARE WOMAN_SHORTS WOMAN_HAIR_BUN','vest-her':'WOMAN WOMAN_HOODIE WOMAN_VEST WOMAN_JEANS WOMAN_CARGO WOMAN_HAIR_BUN',
 'daypack':'WOMAN WOMAN_TEE WOMAN_JEANS WOMAN_STRAPS_SHIRT PACK_DAYPACK WOMAN_CAP WOMAN_TUCKED_LONG','field':'MAN MAN_JACKET MAN_JEANS MAN_CARGO MAN_STRAPS_JACKET PACK_FIELD MAN_BOONIE MAN_TUCKED_SHORT',
 'hiking':'MAN MAN_HOODIE MAN_JEANS MAN_STRAPS_JACKET MAN_BELT PACK_HIKING MAN_BEANIE MAN_TUCKED_SHORT','tactical':'WOMAN WOMAN_JACKET WOMAN_VEST WOMAN_JEANS WOMAN_STRAPS_VEST PACK_TACTICAL WOMAN_BEANIE WOMAN_TUCKED_BUN'}
def draw(name,faces):
    os.chdir(here); F=B.Fig(); F.f=faces
    if name=='zombie': COL.update(skin=(142,152,132),hand=(142,152,132),lip=(120,66,62),white=(206,204,172),iris=(70,52,40),dark=(46,30,28),hair=(82,66,52),top=(134,132,126),jeans=(82,92,108),boot=(90,68,50),sole=(54,42,34),lace=(60,48,40))
    show(F,name,name!='zombie')
if __name__=='__main__':
    T=everything(); export(T,os.path.join(here,'..','..','world','worldlib','src','planardata.rs'))
    for n,f in T.items(): print('%-22s %5d faces'%(n,len(f.f)))
    if '--picture' in sys.argv:
        k=sys.argv.index('--picture'); names=sys.argv[k+1:] or list(LOOKS)+['zombie']
        jobs=[(n,None if n=='zombie' else shaven(join(*(T[p] for p in LOOKS[n].split())))) for n in names]
        from concurrent.futures import ProcessPoolExecutor
        with ProcessPoolExecutor(4) as pool: list(pool.map(draw,[n for n,_ in jobs],[(T['ZOMBIE'] if f is None else f).f for _,f in jobs]))
