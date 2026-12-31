# Warehouse

One hall, 16 by 24 metres, as good as Fang can draw it: 52 different textured models in about 130 places, 15 million triangles, and light followed by rays
([`fangray`](../../fangray/README.md)). Sun through the windows and roof lights, lamps, bounces, mirrors, film, and the dust in the air. Nothing is baked.

| | |
|---|---|
| Get the models (1.3 GB, once) | `node tools/fetch-models.mjs examples/warehouse/models.txt` |
| Get the four surfaces | the ZIPs named below from [ambientCG](https://ambientcg.com), into `surfaces/` beside `simready/` |
| Bake them | `python -I tools/bake-model.py --out DIR/baked DIR/simready/*.glb DIR/surfaces/*.zip` |
| Build | `bash tools/wsl.sh tools/build-ray-win.sh` |
| Open it | `tools\warehouse.cmd` (`FANG_ASSETS`: the folder with `baked/`; default `D:\FangAssets`) |
| A picture, without a window | `build/warehouse.exe --picture OUT.png --view hall --size 2560 1440 --frames 600`; views `hall` `truck` `bench` `drums` `racks` `above`; `--hour 0` to `2` |
| The window's program, tried without showing it | `build/warehouse.exe --hidden 900` |

The box in the corner (F takes it away) says how fast it goes: the time of a frame, how much of it the card worked on this picture, and how much it waited, for
another program that uses the card or for the screen.

It needs Windows and a graphics card with ray cores, with about 3 GB free by estimate, not measured (the textures alone are nearly 1.5 GB; with `--small` a quarter of that).

## Whose the models are

They are not in this repository. Whoever passes them on, or a program with them, must keep these credits:

- The 52 models in [`models.txt`](models.txt): **NVIDIA, SimReady assets**, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), from
  [huggingface.co/datasets/nvidia/simready-assets](https://huggingface.co/datasets/nvidia/simready-assets), in the glTF edition by [Horrd](https://horrd.com/nvidia/).
  Changed here: textures over 2048 pixels halved, all of them compressed, the format turned into `.fmdl`. The fetched `NAME.credits.txt` has each one's own notice; keep
  those files with the models. NVIDIA does not endorse this.
- `Concrete034` (2K), `Concrete036` (4K), `CorrugatedSteel005` (2K), `PaintedBricks004` (2K), all PNG: **ambientCG.com**, CC0.
