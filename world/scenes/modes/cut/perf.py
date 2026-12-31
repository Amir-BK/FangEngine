# The film's shot of how it runs: measured frame times (tools/bench.sh, build/bench/NAME.txt: a frame's ms a line) drawn over the game.   python perf.py BENCHDIR CLIP FROM SIZELABEL
import sys,subprocess,numpy as np
from PIL import Image,ImageDraw,ImageFont
D,clip,ss,label=sys.argv[1:5]; W,H,FPS,N=1920,1080,50,190
F="C:/Windows/Fonts/bahnschrift.ttf"
def font(px,n):
    f=ImageFont.truetype(F,px); f.set_variation_by_name(n); return f
names=[("onslaught","Onslaught"),("royale","Battle Royale"),("airlift","Airlift"),("squad","Squad")]
def times(n):
    v=[float(l.split()[-1]) for l in open(f"{D}/{n}.txt") if l.strip() and l.split()[-1].replace('.','',1).isdigit()]; return np.array(v)
data=[(t,times(n)) for n,t in names]
# 5 s of frames of each, the last ones
fps=[1000/np.median(v) for _,v in data]; low=[1000/np.percentile(v,99) for _,v in data]
print([(t,round(f),round(l)) for (t,_),f,l in zip(data,fps,low)])
big,mid,sm=font(120,"Bold SemiCondensed"),font(44,"Bold SemiCondensed"),font(30,"SemiBold")
p=subprocess.Popen(["ffmpeg","-y","-loglevel","error","-ss",ss,"-i",clip,"-f","rawvideo","-pix_fmt","rgba","-s",f"{W}x{H}","-r",str(FPS),"-i","-","-filter_complex","[0:v]eq=brightness=-0.25:saturation=0.7,gblur=6[b];[b][1:v]overlay=shortest=1","-frames:v",str(N),"-c:v","libx264","-crf","12","-pix_fmt","yuv420p","clips/perf.mp4"],stdin=subprocess.PIPE)
x0,x1=430,1840
for i in range(N):
    im=Image.new("RGBA",(W,H),(0,0,0,0)); d=ImageDraw.Draw(im)
    k=min(1,(i+1)/40); k=1-(1-k)**2
    d.text((86,70),"Fast and steady",font=big,fill=(244,245,246,255))
    d.text((90,212),label,font=font(36,"SemiBold"),fill=(244,245,246,230))
    for r,((t,v),f,l) in enumerate(zip(data,fps,low)):
        y=300+r*185; h=150
        d.rectangle([x0,y,x1,y+h],fill=(12,14,17,165))
        for ms,name in((16.67,"60 a second"),(8.33,"120")):
            yy=y+h-h*ms/20.0; d.line([x0,yy,x1,yy],fill=(244,245,246,70),width=1); d.text((x0+8,yy-34 if ms>10 else yy+2),name,font=font(22,"SemiBold"),fill=(244,245,246,110))
        s=v[-1400:]; n=int(len(s)*k); q=s[:n]; pts=[(x0+(x1-x0)*j/len(s),y+h-min(h,h*q[j]/20.0)) for j in range(0,n)]
        if len(pts)>1: d.line(pts,fill=(255,255,255,255),width=3)
        d.text((86,y+28),t,font=mid,fill=(244,245,246,255)); d.text((86,y+84),f"{f*min(1,(i+6)/22):.0f} frames a second",font=font(30,"SemiBold"),fill=(244,245,246,220))
    p.stdin.write(im.tobytes())
p.stdin.close(); p.wait()
