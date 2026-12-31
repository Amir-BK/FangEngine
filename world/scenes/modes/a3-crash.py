import math
pts=[]
for i in range(0,19):
    a=i*math.pi/4
    r=9-i*0.15
    cx=i*0.6-4
    h=17-i*1.05 if i<=16 else 0.2-(i-16)*0.3
    pts.append(f"{cx+r*math.cos(a):.1f} {r*math.sin(a):.1f} up {h:.1f}")
s=f"""# The trailer's A3 (film 5.9 to 10.2 s): the helicopter has lost it. It spins down out of the evening sky onto the apron, goes up and burns. Seen from outside, low.
island dead-signal km 10
origin airfield
time 19:00
weather clear
length 13
path spin {", ".join(pts)}
vehicle heli helicopter at {pts[0]}
person pilot in heli seat 0
at 0 heli drive spin speed 60
at 7.8 do boom fuel {{6 5}}
at 7.9 do boom gas {{5 4}}
at 8.0 do burn {{6 5}} wide 250
at 8.5 do boom grenade {{4 3}}
at 8.6 do burn {{3 3}} wide 250
shot 0 to 13 at 27 -11 up 1.3 look 4 2 up 5 lens 30 shake 1.6
"""
open('world/scenes/modes/a3-crash.scene','w').write(s)
