import re,numpy as np
s=open(__file__.replace(chr(92),'/').rsplit('/',1)[0]+'/../../world/worldlib/src/rigdata.rs').read()
def arr(n): 
    b=re.search(r'pub const '+n+r'\b[^=]*=\s*\[(.*?)\];',s,re.S).group(1); return b
NAMES=re.findall(r'"(\w+)"',arr('BONE_NAMES'))
nums=lambda n:[float(x) for x in re.findall(r'-?\d+\.?\d*(?:e-?\d+)?',re.sub('//.*','',arr(n)))]
PAR=[int(x) for x in nums('PARENTS')]; POS=np.array(nums('REST_POS')).reshape(-1,3); ROT=np.array(nums('REST_ROT')).reshape(-1,4)
def mat(q):
    x,y,z,w=q/np.linalg.norm(q); return np.array([[1-2*(y*y+z*z),2*(x*y-z*w),2*(x*z+y*w)],[2*(x*y+z*w),1-2*(x*x+z*z),2*(y*z-x*w)],[2*(x*z-y*w),2*(y*z+x*w),1-2*(x*x+y*y)]])
W=[]
for i,p in enumerate(PAR):
    R=mat(ROT[i]);t=POS[i]
    if p>=0: R,t=W[p][0]@R,W[p][0]@t+W[p][1]
    W.append((R,t))
J={n:W[i][1] for i,n in enumerate(NAMES)}
EXTRA_BONES=['HairBack0','HairBack1','HairBack2','HairLeft0','HairLeft1','HairRight0','HairRight1','HairFrontL','HairFrontR','Eyelid','Brow','BrimSwing','BackSwing']
EXTRA_PARENT={n:('Spine2' if n=='BackSwing' else 'Head') for n in EXTRA_BONES}
NAMES=NAMES+EXTRA_BONES
K=np.linalg.norm(J['Head']-J['Hips'])/60.3
if __name__=='__main__':
    print('k',K)
    for n in NAMES: print(n,np.round(J[n]/K,1))
