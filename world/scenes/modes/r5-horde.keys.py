import json,math
R=1<<18
r=[[680,0,0,0,0,0],[4,32,0,0,0,0],[1666,4,0,0,0,0],[20,0,0,0,0,0],[4,R,0,0,0,0],[126,0,0,0,0,0],[20,0,0,0,2,0]]
# firing from picture 2520 on, the aim sweeping gently across the front
last=0
for i in range(600):
    x=round(70*math.sin(i/110*2*math.pi)); r.append([1,0,x-last,0,3,0]); last=x
json.dump(r,open('world/scenes/modes/r5-horde.keys.json','w'))
