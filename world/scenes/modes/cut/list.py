B=dict(vol=0.9,punch=0.07)
LIST=[
# four bars of build: flashes, faster and faster
("O3",1.2,4,"One engine","","bc",dict(punch=0.07,px=110,up=170,out=1)),
("A3",1.9,3,"","","",B),("D2",0.8,3,"","","",B),("R1",0.3,2,"","","",B),("O4",2.0,2,"","","",B),
("S2",3.0,1,"","","",B),("D1",3.45,1,"","","",B),
# the drop
("open",2.0,8,"Many games","gameplay prototypes made with it","bc",dict(flash=1,late=1.875,px=84,up=120)),
# airlift 7 bars
("A-title",1.5,4,"","","",{}),
("A1",0.2,8,"Ferry supplies between colonies","by helicopter, on a hook","tl",dict(down=170)),
("A2h",0.6,8,"The dead follow the noise","and you are the noise","bl",{}),
("A3",0.0,8,"Realistic flight dynamics","including this part","bl",{}),
# weathering
("W0",0,2,"0 %","one number for the age of every building","tl",{}),("W20",0,1,"20 %","one number for the age of every building","tl",dict(late=-1)),("W40",0,1,"40 %","one number for the age of every building","tl",dict(late=-1)),
("W60",0,1,"60 %","one number for the age of every building","tl",dict(late=-1)),("W80",0,1,"80 %","one number for the age of every building","tl",dict(late=-1)),("W100",0,2,"100 %","one number for the age of every building","tl",dict(late=-1)),
("Wstreet",0.1,6,"Whole towns","as run down as the story needs","bl",{}),
# destruction, and the break: the head has turned when the music stops
("D1",0.0,9,"Destructible environment","and vehicles","bl",{}),
("D2",0.5,9,"Houses come down","wall by wall","bl",dict(speed=0.5)),
("D3",0.0,5,"Fire spreads","","bl",dict(up=130)),
("D4",0.0,7,"","","",dict(punch=0,vol=0.4,push=(0.30,0.95,0.34,1.3))),
# royale 8 bars
("R-title",0.15,4,"","","",dict(flash=1)),
("R1",0.0,4,"19 bots, and you","one walks away","bl",{}),("R2",0.2,2,"","","",{}),
("R3",0.1,7,"Weapon attachments","scope, suppressor, grip","bl",{}),
("R4",0.2,5,"Bots that loot, hide and hunt","","bl",{}),
("R5",0.3,10,"Zombie Royale","the circle closes in, so do they","bl",{}),
# squad 8 bars
("S-title",0.3,6,"","","",{}),
("S1",0.2,8,"Equip your squad","","bl",dict(up=120)),
("S2",1.6,10,"Turn-based tactics","action points, cover, line of fire","tl",dict(down=200)),
("S3",1.6,8,"The quicker one shoots first","","tl",dict(down=200)),
# the editor 3 bars
("E",0.5,12,"A film and level editor","drag the time back, and the house un-burns","tl",dict(down=60)),
# onslaught 8 bars
("O-title",1.0,4,"","","",{}),
("O1",0.2,7,"Onslaught","one gun, fifteen minutes, all of them","tl",dict(down=130)),
("O2",0.04,5,"Pick a card, get stronger","","bl",dict(hold=0.95)),
("O3",2.4,6,"They keep coming","","tl",dict(down=130)),
("O4",0.6,7,"The house is on fire","fight in it anyway","tl",dict(down=130,grade="eq=gamma=0.84:contrast=1.06:saturation=1.08")),
# how it runs, and the end
("perf",0.0,7,"","","",{}),
("end",0.0,16,"Play it in your browser","amir-bk.github.io/FangEngine","bc",dict(flash=1,late=0.9375,up=110,black=0.8)),
]
# whole bars of the piece: the build, the groove and the break, the chorus twice, the last hit
MUSIC=[(12,48),(36,58)]
# who says what: segment, over which clip (its first place in the list), seconds after its start, how loud, over a radio
VOICE=[("tower","A1",0.35,1.0,1),("noise","A2h",0.9,1.1,1),("mayday","A3",0.0,1.2,1),
("last","R1",0.15,1.1,1),("go","S-title",0.4,1.0,0),
("house","O4",0.5,1.2,0),("cut","E",3.4,0.9,0)]
