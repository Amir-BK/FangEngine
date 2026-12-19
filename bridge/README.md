# FANG bridge

Shows a FANG v1 game's frames in a browser. Setup: `npm install` (dep: `ws`).

Server (open http://localhost:8787, or set PORT):

    PORT=8787 node server.mjs -- node fake-game.mjs
    PORT=8787 node server.mjs    # default: wsl -d rattle -u root -- /mnt/d/Rattlesnake/build/asteroids

Headless snapshot (PNG, fps, mean RGB):

    node snapshot.mjs --frames 60 --keys 0x02 --out test.png -- node fake-game.mjs
    node snapshot.mjs --frames 120 --every 30 --out shot.png -- node fake-game.mjs
    node snapshot.mjs --script plan.json --out end.png -- node fake-game.mjs   # [[frames, mask], ...]

Keys: arrows/WASD move, Shift thrust, Space fire, Enter restart, X brake.
