#!/usr/bin/env python3
"""Bakes textured GLB models and PBR surfaces into .fmdl files, which fangray loads as they are (fangray/src/model.rs has the reader).
Usage: python -I tools/bake-model.py [--jobs N] [--out DIR] FILE.glb ... FILE.zip ...     (needs numpy and Pillow; default DIR: baked/ beside the files' folder)
  FILE.glb: triangles, metallic-roughness materials, PNG or JPEG pictures. FILE.zip: an ambientCG surface (Color, NormalGL, Roughness, Metalness, AmbientOcclusion).
Colours become BC7 (sRGB), occlusion-roughness-metalness BC7, normals BC5, each with all its mipmaps; pictures over 2048 are halved (surfaces are not).
The file, little endian: "FMDL", version 1, then u32 counts of vertices, indices, groups, materials, textures, 0; f32 low[3], high[3];
groups (first index, index count, material); materials (16 words: base rgba, emission rgb, metallic, roughness, transmission, ior, normal scale, textures base,
normal, orm or -1, flags); textures (8 words: format 1 BC7 sRGB / 2 BC7 / 3 BC5, width, height, mips, u64 offset, u64 size); vertices (32 bytes: place f32[3],
uv f32[2], normal and tangent octahedral snorm16[2] each, handedness f32); indices u32; the pictures.
"""
import io, json, struct, sys, zipfile
from multiprocessing import Pool
from pathlib import Path
import numpy as np
from PIL import Image

W4 = np.array([0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64], np.float32) / 64


def blocks(a):
    h, w, c = a.shape
    if h % 4 or w % 4:
        a = np.pad(a, ((0, -h % 4), (0, -w % 4), (0, 0)), mode="edge")
        h, w, c = a.shape
    return a.reshape(h // 4, 4, w // 4, 4, c).transpose(0, 2, 1, 3, 4).reshape(-1, 16, c).astype(np.float32)


def bc7(a):
    """Mode 6: one line of 16 colours per block, ends of 7 bits and a shared low bit."""
    p = blocks(a)
    if p.shape[2] == 3:
        p = np.concatenate([p, np.full(p.shape[:2] + (1,), 255, np.float32)], 2)
    mean = p.mean(1, keepdims=True)
    d = p - mean
    cov = np.einsum("nij,nik->njk", d, d)
    axis = np.ones((len(p), 4), np.float32) + cov.sum(2) * 1e-3
    for _ in range(6):
        axis = np.einsum("njk,nk->nj", cov, axis)
        axis /= np.linalg.norm(axis, axis=1, keepdims=True) + 1e-12
    t = np.einsum("nij,nj->ni", d, axis)
    def ends(x):
        x = np.clip(x, 0, 255)
        best, err = None, None
        for bit in (0, 1):
            q = np.clip(np.round((x - bit) / 2), 0, 127)
            e = ((q * 2 + bit - x) ** 2).sum(1)
            if best is None:
                best, err = [q, np.full(len(x), bit)], e
            else:
                m = e < err
                best = [np.where(m[:, None], q, best[0]), np.where(m, bit, best[1])]
        return best[0].astype(np.uint64), best[1].astype(np.uint64)
    def pick(q0, b0, q1, b1):
        e0 = (q0 * 2 + b0[:, None]).astype(np.float32)
        e1 = (q1 * 2 + b1[:, None]).astype(np.float32)
        v = e1 - e0
        s = np.einsum("nij,nj->ni", p - e0[:, None], v) / ((v * v).sum(1)[:, None] + 1e-9)
        return np.abs(s[:, :, None] - W4).argmin(2)
    lo, hi = t.min(1, keepdims=True), t.max(1, keepdims=True)
    q0, b0 = ends(mean[:, 0] + axis * lo)
    q1, b1 = ends(mean[:, 0] + axis * hi)
    i = pick(q0, b0, q1, b1)
    # once more with the ends that fit these places on the line best (least squares)
    w = W4[i]
    aa, bb, ab = ((1 - w) ** 2).sum(1), (w ** 2).sum(1), (w * (1 - w)).sum(1)
    det = aa * bb - ab * ab
    ok = det > 1e-3
    x0 = np.einsum("ni,nij->nj", 1 - w, p)
    x1 = np.einsum("ni,nij->nj", w, p)
    s = np.where(ok, det, 1)[:, None]
    f0, f1 = (x0 * bb[:, None] - x1 * ab[:, None]) / s, (x1 * aa[:, None] - x0 * ab[:, None]) / s
    r0, c0 = ends(f0)
    r1, c1 = ends(f1)
    q0, q1 = np.where(ok[:, None], r0, q0), np.where(ok[:, None], r1, q1)
    b0, b1 = np.where(ok, c0, b0), np.where(ok, c1, b1)
    i = pick(q0, b0, q1, b1)
    flip = i[:, 0] >= 8  # the first index has only three bits
    q0, q1 = np.where(flip[:, None], q1, q0), np.where(flip[:, None], q0, q1)
    b0, b1 = np.where(flip, b1, b0), np.where(flip, b0, b1)
    i = np.where(flip[:, None], 15 - i, i).astype(np.uint64)
    low = np.full(len(p), 64, np.uint64)
    at = 7
    for c in range(4):
        low |= q0[:, c] << np.uint64(at)
        low |= q1[:, c] << np.uint64(at + 7)
        at += 14
    low |= b0 << np.uint64(63)
    high = b1 | (i[:, 0] << np.uint64(1))
    for k in range(1, 16):
        high |= i[:, k] << np.uint64(4 * k)
    return np.stack([low, high], 1).astype("<u8").tobytes()


def bc4(x):
    lo, hi = x.min(1), x.max(1)
    lo = np.floor(lo)
    hi = np.ceil(hi)
    span = np.where(hi > lo, hi - lo, 1)
    s = np.round((hi[:, None] - x) / span[:, None] * 7).astype(int)  # 0 at the high end, 7 at the low end
    code = np.array([0, 2, 3, 4, 5, 6, 7, 1], np.uint64)[np.clip(s, 0, 7)]
    code = np.where((hi > lo)[:, None], code, 0).astype(np.uint64)
    out = hi.astype(np.uint64) | (lo.astype(np.uint64) << np.uint64(8))
    for k in range(16):
        out |= code[:, k] << np.uint64(16 + 3 * k)
    return out


def bc5(a):
    p = blocks(a[:, :, :2])
    return np.stack([bc4(p[:, :, 0]), bc4(p[:, :, 1])], 1).astype("<u8").tobytes()


def mips(img, kind, cap):
    """kind 1: colour, 2: data, 3: normals. All levels of the compressed picture."""
    a = np.asarray(img.convert("RGB"), np.float32) / 255
    if kind == 1:
        a = np.where(a <= 0.04045, a / 12.92, ((a + 0.055) / 1.055) ** 2.4)
    if kind == 3:
        a = a * 2 - 1
    out, size, n = [], None, 0
    while True:
        h, w = a.shape[:2]
        if max(h, w) <= cap:
            if size is None:
                size = (w, h)
            if kind == 1:
                b = np.where(a <= 0.0031308, a * 12.92, 1.055 * np.maximum(a, 1e-9) ** (1 / 2.4) - 0.055)
            elif kind == 3:
                b = a / np.maximum(np.linalg.norm(a, axis=2, keepdims=True), 1e-6) * 0.5 + 0.5
            else:
                b = a
            b = np.clip(b * 255 + (0 if kind == 1 else 0), 0, 255)
            out.append(bc5(b) if kind == 3 else bc7(b))
            n += 1
        if h == 1 and w == 1:
            break
        a = a[: max(h // 2 * 2, 1), : max(w // 2 * 2, 1)]
        if h > 1:
            a = (a[0::2] + a[1::2]) / 2
        if w > 1:
            a = (a[:, 0::2] + a[:, 1::2]) / 2
    return size, n, b"".join(out)


def octa(v):
    v = v / np.maximum(np.abs(v).sum(1, keepdims=True), 1e-20)
    s = np.where(v[:, :2] >= 0, 1, -1)
    e = np.where(v[:, 2:3] >= 0, v[:, :2], (1 - np.abs(v[:, 1::-1])) * s)
    return np.round(np.clip(e, -1, 1) * 32767).astype("<i2")


def tangents(pos, nor, uv, idx):
    t = idx.reshape(-1, 3)
    e1, e2 = pos[t[:, 1]] - pos[t[:, 0]], pos[t[:, 2]] - pos[t[:, 0]]
    d1, d2 = uv[t[:, 1]] - uv[t[:, 0]], uv[t[:, 2]] - uv[t[:, 0]]
    det = d1[:, 0] * d2[:, 1] - d2[:, 0] * d1[:, 1]
    r = np.where(np.abs(det) > 1e-14, 1 / np.where(det == 0, 1, det), 0)[:, None]
    # by direction, weighted by the triangle's own size, so that a stretched corner of the unwrapping does not win
    area = np.linalg.norm(np.cross(e1, e2), axis=1, keepdims=True)
    tan, bit = (e1 * d2[:, 1:2] - e2 * d1[:, 1:2]) * r, (e2 * d1[:, 0:1] - e1 * d2[:, 0:1]) * r
    tan = tan / np.maximum(np.linalg.norm(tan, axis=1, keepdims=True), 1e-20) * area
    bit = bit / np.maximum(np.linalg.norm(bit, axis=1, keepdims=True), 1e-20) * area
    T, B = np.zeros_like(pos), np.zeros_like(pos)
    for k in range(3):
        for c in range(3):
            T[:, c] += np.bincount(t[:, k], tan[:, c], len(pos))
            B[:, c] += np.bincount(t[:, k], bit[:, c], len(pos))
    T = T - nor * (T * nor).sum(1, keepdims=True)
    l = np.linalg.norm(T, axis=1, keepdims=True)
    other = np.where(np.abs(nor[:, :1]) < 0.9, [[1.0, 0, 0]], [[0, 1.0, 0]])
    T = np.where(l > 1e-12, T / np.maximum(l, 1e-20), np.cross(nor, other))
    # glTF: v runs down the picture and a normal map's green is up, so the bitangent of the texture is the way v falls
    sign = np.where((np.cross(nor, T) * -B).sum(1) < 0, -1.0, 1.0)
    return T, sign


def write(path, verts, idx, groups, mats, texs):
    lo = verts["p"].min(0) if len(verts) else np.zeros(3)
    hi = verts["p"].max(0) if len(verts) else np.zeros(3)
    head = b"FMDL" + struct.pack("<7I", 1, len(verts), len(idx), len(groups), len(mats), len(texs), 0) + struct.pack("<6f", *lo, *hi)
    head += b"".join(struct.pack("<3I", *g) for g in groups) + b"".join(struct.pack("<12f3iI", *m) for m in mats)
    at = len(head) + 32 * len(texs) + 32 * len(verts) + 4 * len(idx)
    pad = -at % 16
    at += pad
    for fmt, (w, h), n, data in texs:
        head += struct.pack("<4IQQ", fmt, w, h, n, at, len(data))
        at += len(data)
    tmp = path.with_suffix(".part")
    with open(tmp, "wb") as f:
        f.write(head + verts.tobytes() + np.asarray(idx, "<u4").tobytes() + b"\0" * pad)
        for t in texs:
            f.write(t[3])
    tmp.replace(path)


VERT = np.dtype([("p", "<f4", 3), ("uv", "<f4", 2), ("n", "<i2", 2), ("t", "<i2", 2), ("s", "<f4")])


def glb(path):
    b = path.read_bytes()
    n = struct.unpack_from("<I", b, 12)[0]
    j = json.loads(b[20 : 20 + n])
    base = 20 + n + 8
    def acc(i):
        a = j["accessors"][i]
        v = j["bufferViews"][a["bufferView"]]
        typ = {5120: "i1", 5121: "u1", 5122: "<i2", 5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]]
        c = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        at = base + v.get("byteOffset", 0) + a.get("byteOffset", 0)
        size = np.dtype(typ).itemsize * c
        step = v.get("byteStride", size)
        if step != size:
            raw = np.frombuffer(b, "u1", step * (a["count"] - 1) + size, at)
            x = np.lib.stride_tricks.as_strided(raw, (a["count"], size), (step, 1)).copy().view(typ)
        else:
            x = np.frombuffer(b, typ, a["count"] * c, at)
        x = x.reshape(a["count"], c)
        if a.get("normalized"):
            x = x.astype("f4") / np.iinfo(np.dtype(typ)).max
        return x
    texs, have = [], {}
    def tex(ref, kind):
        if ref is None:
            return -1
        img = j["textures"][ref["index"]]["source"]
        if (img, kind) not in have:
            v = j["bufferViews"][j["images"][img]["bufferView"]]
            at = base + v.get("byteOffset", 0)
            have[img, kind] = len(texs)
            texs.append((kind,) + mips(Image.open(io.BytesIO(b[at : at + v["byteLength"]])), kind, 2048))
        return have[img, kind]
    mats = []
    for m in j.get("materials", [{}]):
        p, x = m.get("pbrMetallicRoughness", {}), m.get("extensions", {})
        see = x.get("KHR_materials_transmission", {}).get("transmissionFactor", 0.0)
        mats.append((*p.get("baseColorFactor", [1, 1, 1, 1]), *m.get("emissiveFactor", [0, 0, 0]), p.get("metallicFactor", 1.0), p.get("roughnessFactor", 1.0), see, x.get("KHR_materials_ior", {}).get("ior", 1.5),
                     m.get("normalTexture", {}).get("scale", 1.0), tex(p.get("baseColorTexture"), 1), tex(m.get("normalTexture"), 3), tex(p.get("metallicRoughnessTexture"), 2), 0))
    by = {}
    count = 0
    verts = []
    def walk(i, M):
        nonlocal count
        nd = j["nodes"][i]
        L = np.eye(4)
        if "matrix" in nd:
            L = np.array(nd["matrix"], float).reshape(4, 4).T
        else:
            x, y, z, w = nd.get("rotation", [0, 0, 0, 1])
            R = np.array([[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)], [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)], [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]])
            L[:3, :3] = R * np.array(nd.get("scale", [1, 1, 1]))
            L[:3, 3] = nd.get("translation", [0, 0, 0])
        M = M @ L
        if "mesh" in nd:
            for p in j["meshes"][nd["mesh"]]["primitives"]:
                a = p["attributes"]
                pos = acc(a["POSITION"]) @ M[:3, :3].T + M[:3, 3]
                idx = acc(p["indices"]).reshape(-1).astype(np.int64) if "indices" in p else np.arange(len(pos))
                nor = acc(a["NORMAL"]) @ np.linalg.inv(M[:3, :3])
                nor = nor / np.maximum(np.linalg.norm(nor, axis=1, keepdims=True), 1e-20)
                uv = acc(a["TEXCOORD_0"]).astype(float) if "TEXCOORD_0" in a else np.zeros((len(pos), 2))
                T, s = tangents(pos, nor, uv, idx)
                v = np.zeros(len(pos), VERT)
                v["p"], v["uv"], v["n"], v["t"], v["s"] = pos, uv, octa(nor), octa(T), s
                verts.append(v)
                by.setdefault(p.get("material", 0), []).append(idx + count)
                count += len(pos)
        for c in nd.get("children", []):
            walk(c, M)
    for r in j["scenes"][j.get("scene", 0)]["nodes"]:
        walk(r, np.eye(4))
    groups, idx, at = [], [], 0
    for m, parts in sorted(by.items()):
        x = np.concatenate(parts)
        groups.append((at, len(x), m))
        idx.append(x)
        at += len(x)
    return np.concatenate(verts), np.concatenate(idx), groups, mats, texs


def surface(path):
    z = zipfile.ZipFile(path)
    names = {n.rsplit("_", 1)[-1].split(".")[0]: n for n in z.namelist() if n.endswith((".png", ".jpg")) and "_" in n}
    get = lambda k: Image.open(io.BytesIO(z.read(names[k]))) if k in names else None
    rough = get("Roughness").convert("L")
    one, none = Image.new("L", rough.size, 255), Image.new("L", rough.size, 0)
    ao, metal = get("AmbientOcclusion"), get("Metalness")
    orm = Image.merge("RGB", (ao.convert("L") if ao else one, rough, metal.convert("L") if metal else none))
    texs = [(1,) + mips(get("Color"), 1, 4096), (3,) + mips(get("NormalGL"), 3, 4096), (2,) + mips(orm, 2, 4096)]
    return np.zeros(0, VERT), np.zeros(0, int), [], [(1, 1, 1, 1, 0, 0, 0, 1, 1, 0, 1.5, 1, 0, 1, 2, 0)], texs


def one(job):
    src, dst = job
    try:
        write(dst, *(glb(src) if src.suffix == ".glb" else surface(src)))
        return f"{src.stem}: {dst.stat().st_size / 1e6:.1f} MB"
    except Exception as e:
        return f"{src.name}: FAILED {type(e).__name__}: {e}"


if __name__ == "__main__":
    args, jobs, out, files = sys.argv[1:], 12, None, []
    if not args or args[0] == "--help":
        sys.exit(print(__doc__))
    while args:
        a = args.pop(0)
        if a == "--jobs":
            jobs = int(args.pop(0))
        elif a == "--out":
            out = Path(args.pop(0))
        else:
            files.append(Path(a))
    work = []
    for f in files:
        d = out or f.parent.parent / "baked"
        d.mkdir(parents=True, exist_ok=True)
        to = d / (f.stem.split("_")[0].lower() + ".fmdl" if f.suffix == ".zip" else f.stem + ".fmdl")
        if not to.exists() or to.stat().st_mtime < f.stat().st_mtime:
            work.append((f, to))
    work.sort(key=lambda w: -w[0].stat().st_size)
    with Pool(max(1, min(jobs, len(work) or 1))) as p:
        for line in p.imap_unordered(one, work):
            print(line, flush=True)
