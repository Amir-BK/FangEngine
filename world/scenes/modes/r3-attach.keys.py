import json
I=1<<33
rows=[[20,0,0,0,0,0],[4,I,0,0,0,0],[40,0,0,0,0,0]]   # open the bag; the clip begins at picture 64
pos=[770,677]; t=[0]
def ease(a): return a*a*(3-2*a)
def go(to,n,b=0,keys=0):
    s=pos[:]
    for i in range(1,n+1):
        a=ease(i/n); x=round(s[0]+(to[0]-s[0])*a); y=round(s[1]+(to[1]-s[1])*a)
        rows.append([1,keys,x-pos[0],y-pos[1],b,0]); pos[0]=x; pos[1]=y
    t[0]+=n
def hold(n,b=0,keys=0):
    rows.append([n,keys,0,0,b,0]); t[0]+=n
scope=(1282,150); sup=(1166,150); grip=(1372,150)
go(scope,15); hold(4,1); go((727,800),24,1); hold(4,1)          # 47
hold(2); go(sup,14); hold(4,1); go((643,800),23,1); hold(3,1)   # 93
hold(2); go(grip,15); hold(4,1); go((811,800),23,1); hold(3,1)  # 140
hold(20)
hold(4,0,I)           # close at 164
hold(10)
hold(60,2)            # aim
json.dump(rows,open('world/scenes/modes/r3-attach.keys.json','w'))
