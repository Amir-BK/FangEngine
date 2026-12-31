# Copy this folder's files beside clips/ (made by ../trailer.sh, ../onslaught-take.mjs and tools/film.sh with the scenes here), music/ and voice/ (not in the repository).
# Cuts the film "FangEngine: gameplay prototypes" from clips/ to the beat of music/M1_21.wav (128 BPM), with captions, voices and the games' own sound.
#   python cut.py [draft]     writes film.mp4 (draft: small and fast) and film.png, a sheet
import os,subprocess,sys,json
from concurrent.futures import ThreadPoolExecutor
from PIL import Image,ImageDraw,ImageFont,ImageFilter
HERE=os.path.dirname(os.path.abspath(__file__)); os.chdir(HERE)
DRAFT="draft" in sys.argv; W,H=1920,1080; FPS=50; BEAT=60/128; T0=0.452
# (clip, from second, beats, caption, small line, where, options)   where: bl bottom left, tl top left, bc middle below, "" none
exec(open("list.py",encoding="utf8").read())
F="C:/Windows/Fonts/bahnschrift.ttf"
def font(px,name):
    f=ImageFont.truetype(F,px); f.set_variation_by_name(name); return f
def caption(i,big,small,where,o):
    im=Image.new("RGBA",(W,H),(0,0,0,0)); d=ImageDraw.Draw(im)
    fb,fs=font(o.get("px",74),"Bold SemiCondensed"),font(42,"SemiBold")
    wb=d.textbbox((0,0),big,font=fb); ws=d.textbbox((0,0),small,font=fs) if small else (0,0,0,0)
    bw,bh=wb[2]-wb[0],wb[3]-wb[1]; sw=ws[2]-ws[0]; px,py=26,18
    tall=bh+2*py+(68 if small else 0)
    x={"l":86,"c":(W-bw-2*px)//2}[where[1]]; y={"b":H-tall-(o.get("up",190)),"t":o.get("down",150)}[where[0]]
    d.rectangle([x,y,x+bw+2*px,y+bh+2*py],fill=(244,245,246,255)); d.text((x+px-wb[0],y+py-wb[1]),big,font=fb,fill=(12,14,17,255))
    if small:
        sx=x if where[1]=="l" else (W-sw-2*20)//2; sy=y+bh+2*py+8
        d.rectangle([sx,sy,sx+sw+40,sy+60],fill=(12,14,17,225)); d.text((sx+20-ws[0],sy+(60-(ws[3]-ws[1]))//2-ws[1]),small,font=fs,fill=(244,245,246,255))
    p=f"cut/c{i}.png"; im.save(p); return p
def length(b0,b1): return round(b1*BEAT*FPS)-round(b0*BEAT*FPS)
at=0; jobs=[]; marks=[]
for i,(clip,ss,beats,big,small,where,o) in enumerate(LIST):
    jobs.append((i,clip,ss,at,length(at,at+beats),big,small,where,o)); marks.append((clip,at)); at+=beats
TOTAL=round(at*BEAT*FPS)
def src(clip):
    p=f"clips/{clip}.mp4"; return p if os.path.exists(p) else None
def one(j):
    i,clip,ss,b,n,big,small,where,o=j; out=f"cut/{i:02d}.mp4"; dur=n/FPS; sp=o.get("speed",1.0)
    if src(clip): inp=["-ss",str(ss),"-i",src(clip)]
    else: inp=["-f","lavfi","-i",f"color=c=0x303840:s={W}x{H}:r={FPS}"]; print("missing",clip)
    punch=o.get("punch",0.045)
    v=f"[0:v]setpts=(PTS-STARTPTS)/{sp},fps={FPS},scale={W}:{H},setsar=1"
    if o.get("hold"): v=v+f",tpad=start_mode=clone:start_duration={o['hold']}"
    if punch: v+=f",scale=w='2*trunc({W}/2*(1+{punch}*exp(-t*11)))':h='2*trunc({H}/2*(1+{punch}*exp(-t*11)))':eval=frame:flags=bicubic,crop={W}:{H}"
    if o.get("push"): # slowly nearer to a place of the picture, from second `from` on
        z0,(px,py,f0)=o["push"][0],o["push"][1:]
        z=f"(1+{z0}*(1-cos(min(1,max(0,(t-{f0})/({dur}-{f0})))*PI))/2)"
        v+=f",scale=w='2*trunc({W}/2*{z})':h='2*trunc({H}/2*{z})':eval=frame:flags=bicubic,crop={W}:{H}:x='(iw-{W})*{px}':y='(ih-{H})*{py}'"
    if o.get("grade"): v+=","+o["grade"]
    if o.get("flash"): v+=f",fade=t=in:st=0:d=0.12:color=white"
    if o.get("black"): v+=f",fade=t=out:st={dur-o['black']}:d={o['black']}"
    v+=f",tpad=stop_mode=clone:stop_duration=5"
    args=["ffmpeg","-y","-loglevel","error"]+inp
    if big:
        p=caption(i,big,small,where,o); args+=["-loop","1","-r",str(FPS),"-i",p]; t0=o.get("late",0.0)
        ease=f"if(lt(t,{t0}),-W,-W*pow(max(0,1-(t-({t0}))/0.16),3))" if where[1]=="l" else "0"
        v+=f"[v];[1:v]format=rgba,fade=t=in:st={max(0,t0)}:d={0.08 if t0>=0 else 0.001}:alpha=1,fade=t=out:st={max(t0+0.2,dur-0.10) if o.get('out') else 99}:d=0.1:alpha=1[c];[v][c]overlay=x='{ease}':y=0:eval=frame"
    subprocess.run(args+["-filter_complex",v,"-frames:v",str(n),"-an","-c:v","libx264","-preset","ultrafast" if DRAFT else "fast","-crf","18" if DRAFT else "12","-pix_fmt","yuv420p","-r",str(FPS),out],check=True)
    a=f"cut/{i:02d}.wav"; g=o.get("vol",1.0)
    if os.path.exists(f"clips/{clip}.wav") and g>0:
        subprocess.run(["ffmpeg","-y","-loglevel","error","-ss",str(ss),"-i",f"clips/{clip}.wav","-af",f"atempo={sp},adelay={int(1000*o.get('hold',0))}:all=1,aresample=48000,aformat=channel_layouts=stereo,volume={g},afade=t=in:d=0.02,apad,atrim=0:{dur},afade=t=out:st={max(0,dur-0.06)}:d=0.06",a],check=True)
    else: subprocess.run(["ffmpeg","-y","-loglevel","error","-f","lavfi","-i",f"anullsrc=r=48000:cl=stereo","-t",str(dur),a],check=True)
with ThreadPoolExecutor(4) as ex: list(ex.map(one,jobs))
open("cut/v.txt","w").write("".join(f"file '{j[0]:02d}.mp4'\n" for j in jobs)); open("cut/a.txt","w").write("".join(f"file '{j[0]:02d}.wav'\n" for j in jobs))
subprocess.run("ffmpeg -y -loglevel error -f concat -safe 0 -i cut/v.txt -c copy cut/v.mp4".split(),check=True)
subprocess.run("ffmpeg -y -loglevel error -f concat -safe 0 -i cut/a.txt -c:a pcm_s16le cut/sfx.wav".split(),check=True)
# the music: whole bars of the piece, joined on the beat
parts=[]; f=""
for k,(a,b) in enumerate(MUSIC):
    s,e=T0+a*4*BEAT,T0+b*4*BEAT
    f+=f"[0:a]atrim={max(0,s-0.012)}:{e},asetpts=PTS-STARTPTS,aresample=48000,afade=t=in:d=0.012[m{k}];"; parts.append(f"[m{k}]")
g=parts[0]
for k in range(1,len(parts)): f+=f"{g}{parts[k]}acrossfade=d=0.012:c1=qsin:c2=qsin[x{k}];"; g=f"[x{k}]"
end=TOTAL/FPS
f+=f"{g}atrim=0:{end},afade=t=out:st={end-1.6}:d=1.6[mus];"
start=dict(); 
for c,b in marks: start.setdefault(c,b)
vin=[]; vf=""
for k,(name,clip,dt,vol,radio) in enumerate(VOICE):
    vin+=["-i",f"voice/raw/segments/{name}.wav"]; t=int(1000*(start[clip]*BEAT+dt))
    rf="highpass=f=420,lowpass=f=2900,acompressor=threshold=0.08:ratio=8:attack=2:release=60:makeup=4,acrusher=bits=9:mix=0.25:mode=log:aa=1," if radio else "highpass=f=110,acompressor=threshold=0.1:ratio=4:makeup=2,"
    vf+=f"[{k+2}:a]aresample=48000,{rf}aformat=channel_layouts=stereo,volume={vol},adelay={t}|{t}[v{k}];"
vf+="".join(f"[v{k}]" for k in range(len(VOICE)))+f"amix=inputs={len(VOICE)}:normalize=0,apad,atrim=0:{end}[vo];"
f+=vf+"[1:a]acompressor=threshold=0.25:ratio=4:attack=3:release=120,volume=0.62[sf];[vo]asplit=3[vo1][vo2][vo3];[sf][vo1]sidechaincompress=threshold=0.02:ratio=4:attack=10:release=250[sf1];[sf1]asplit[sfa][sfb];[mus]volume=0.60[mu];[mu][vo2]sidechaincompress=threshold=0.03:ratio=2.6:attack=15:release=260[mu1];[mu1][sfb]sidechaincompress=threshold=0.16:ratio=2.2:attack=4:release=160[mu2];[mu2][sfa][vo3]amix=inputs=3:normalize=0,aresample=48000[out]"
subprocess.run(["ffmpeg","-y","-loglevel","error","-i","music/M1_21.wav","-i","cut/sfx.wav"]+vin+["-filter_complex",f,"-map","[out]","-t",str(end),"-c:a","pcm_f32le","cut/raw.wav"],check=True)
import re
m=subprocess.run(["ffmpeg","-hide_banner","-i","cut/raw.wav","-af","ebur128","-f","null","-"],capture_output=True,text=True).stderr
lufs=float(re.findall(r"I:\s+(-?[0-9.]+) LUFS",m)[-1]); print("loudness",lufs)
subprocess.run(["ffmpeg","-y","-loglevel","error","-i","cut/raw.wav","-af",f"volume={-14-lufs}dB,aresample=192000,alimiter=limit=0.63:attack=2:release=80:level=0,aresample=48000","-c:a","pcm_s16le","cut/mix.wav"],check=True)
vc=["-c:v","copy"] if not DRAFT else ["-vf","scale=960:-2","-c:v","libx264","-preset","veryfast","-crf","24"]
if not DRAFT: vc=["-c:v","libx264","-preset","slow","-crf","21","-pix_fmt","yuv420p","-movflags","+faststart"]
out="draft.mp4" if DRAFT else "film.mp4"
subprocess.run(["ffmpeg","-y","-loglevel","error","-i","cut/v.mp4","-i","cut/mix.wav"]+vc+["-c:a","aac","-b:a","320k","-shortest",out],check=True)
print(out,round(end,2),"s",at/4,"bars")
