import numpy as np
from PIL import Image
def render(tris, cols, yaw, pitch=0, center=(0,8,0), span=34, size=480, light=(-.45,.62,.64), ss=2, normals=None):
    """tris n,3,3 (x to the figure's left, y up, z front); cols n,3"""
    S=size*ss
    a=np.radians(yaw); b=np.radians(pitch)
    R=np.array([[np.cos(a),0,np.sin(a)],[0,1,0],[-np.sin(a),0,np.cos(a)]])
    P=np.array([[1,0,0],[0,np.cos(b),-np.sin(b)],[0,np.sin(b),np.cos(b)]])
    T=(tris-np.array(center))@(P@R).T
    img=np.zeros((S,S,3))+np.array([98,106,100]); zb=np.full((S,S),-1e9)
    L=np.array(light)/np.linalg.norm(light)
    d=60/(60-T[...,2]*1.0)*1.0 if span<60 else 400/(400-T[...,2])
    X=T[...,0]*d/span*S+S/2; Y=S/2-T[...,1]*d/span*S
    VN=None if normals is None else normals@(P@R).T
    N=np.cross(T[:,1]-T[:,0],T[:,2]-T[:,0]); ln=np.linalg.norm(N,axis=1); 
    for i in range(len(T)):
        if ln[i]<1e-9: continue
        n=N[i]/ln[i]
        x,y,z=X[i],Y[i],T[i,:,2]
        ar=(x[1]-x[0])*(y[2]-y[0])-(y[1]-y[0])*(x[2]-x[0])
        if ar>=0: continue   # back
        x0,x1=max(int(x.min()),0),min(int(x.max())+1,S-1); y0,y1=max(int(y.min()),0),min(int(y.max())+1,S-1)
        if x1<x0 or y1<y0: continue
        gx,gy=np.meshgrid(np.arange(x0,x1+1)+.5,np.arange(y0,y1+1)+.5)
        B=((gx-x[0])*(y[2]-y[0])-(gy-y[0])*(x[2]-x[0]))/ar; C=((x[1]-x[0])*(gy-y[0])-(y[1]-y[0])*(gx-x[0]))/ar
        m=(B>=0)&(C>=0)&(B+C<=1); zz=z[0]+(z[1]-z[0])*B+(z[2]-z[0])*C
        sub=zb[y0:y1+1,x0:x1+1]; m&=zz>sub
        sub[m]=zz[m]
        if VN is None: l=max(n@L,0); sky=.5+.5*n[1]
        else:
            w=np.stack((1-B-C,B,C),-1)[m]; q=w@VN[i]; q/=np.linalg.norm(q,axis=1)[:,None]; l=np.maximum(q@L,0)[:,None]; sky=(.5+.5*q[:,1])[:,None]
        img[y0:y1+1,x0:x1+1][m]=np.clip(cols[i]*(np.array([1.0,.95,.86])*.78*l+np.array([.34,.37,.41])*(.55+.55*sky)),0,255)
    return Image.fromarray(img.astype(np.uint8)).resize((size,size),Image.LANCZOS)
def sheet(tris,cols,yaws,path,**k):
    ims=[render(tris,cols,y,**k) for y in yaws]; W=sum(i.width for i in ims); o=Image.new('RGB',(W,ims[0].height)); x=0
    for i in ims: o.paste(i,(x,0)); x+=i.width
    o.save(path)
