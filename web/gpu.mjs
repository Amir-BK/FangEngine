// The WebGPU half of the browser build's Vulkan. fangvk/src/vkweb.rs, the other half, says how the two fit together and what the lists
// of words hold: MAKE and OP below have its numbers, and a change to one side needs the same change to the other.
import { SHADERS } from './shaders.mjs';

const NONE = 0xffffffff;
const MAKE = { BUFFER: 1, IMAGE: 2, VIEW: 3, SAMPLER: 4, MODULE: 5, LAYOUT: 6, PASS: 7, FRAMEBUFFER: 8, PIPELINE: 9, COMPUTE: 10, SET: 11, WRITE_SET: 12, CANVAS_IMAGE: 13 };
const OP = { BEGIN_PASS: 1, NEXT_SUBPASS: 2, END_PASS: 3, PIPELINE: 4, VIEWPORT: 5, SCISSOR: 6, BLEND: 7, VERTEX_BUFFERS: 8, PUSH: 9, DRAW: 10, COPY_BUFFER: 11, COPY_TO_IMAGE: 12, BLIT: 13, CLEAR: 14, DISPATCH: 15, SETS: 16, READ: 17, INDEX_BUFFER: 18, DRAW_INDEXED: 19 };

// Vulkan's numbers, as far as the renderer uses them
const TEXTURE_FORMAT = { 9: 'r8unorm', 37: 'rgba8unorm', 44: 'bgra8unorm', 97: 'rgba16float', 100: 'r32float', 126: 'depth32float' };
const TEXEL_BYTES = { r8unorm: 1, rgba8unorm: 4, bgra8unorm: 4, rgba16float: 8, r32float: 4 };
const VERTEX_FORMAT = { 37: 'unorm8x4', 38: 'snorm8x4', 91: 'unorm16x4', 100: 'float32', 103: 'float32x2', 106: 'float32x3', 109: 'float32x4' };
const COMPARE = ['never', 'less', 'equal', 'less-equal', 'greater', 'not-equal', 'greater-equal', 'always'];
const FACTOR = { 0: 'zero', 1: 'one', 2: 'src', 3: 'one-minus-src', 4: 'dst', 5: 'one-minus-dst', 6: 'src-alpha', 7: 'one-minus-src-alpha', 8: 'dst-alpha', 9: 'one-minus-dst-alpha', 12: 'constant', 13: 'one-minus-constant' };
const BLEND_OP = ['add', 'subtract', 'reverse-subtract', 'min', 'max'];
const ADDRESS = ['repeat', 'mirror-repeat', 'clamp-to-edge'];
const TOPOLOGY = { 0: 'point-list', 1: 'line-list', 3: 'triangle-list', 4: 'triangle-strip' };
const LOAD = ['load', 'clear', 'clear'];
const USAGE_ATTACHMENT = 16 | 32;

const PUSH_GROUP = 2; // where tools/shaders-web.sh puts the push constants
const PUSH_BYTES = 128;
const PUSH_STRIDE = 256; // the least step of a uniform block's offset that every device takes
const GAP = 4096; // pieces of a mapped buffer nearer than this are copied as one

// `wait`: make every pipeline at once and in turn, for a program that draws many frames without returning to the browser. Without it they
// are made side by side: draw nothing until `ready` resolves. `plain`: without what only some devices have, to try that path.
export async function createGpu(canvas, { wait = false, plain = false } = {}) {
  if (!navigator.gpu) throw new Error('This browser has no WebGPU.');
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
  if (!adapter) throw new Error('This browser has WebGPU, but no graphics device for it.');
  const wanted = ['float32-filterable'].filter((f) => !plain && adapter.features.has(f));
  const device = await adapter.requestDevice({
    requiredFeatures: wanted,
    requiredLimits: { maxTextureDimension2D: adapter.limits.maxTextureDimension2D, maxBufferSize: adapter.limits.maxBufferSize },
  });
  return new WebGpu(canvas, adapter, device, wait);
}

class WebGpu {
  constructor(canvas, adapter, device, wait) {
    this.wait = wait;
    this.making = new Set(); // pipelines on their way, as promises
    this.madeCount = 0;
    this.canvas = canvas;
    this.device = device;
    this.queue = device.queue;
    this.errors = []; // what WebGPU found wrong, the first few (checks read it)
    this.onerror = null;
    device.addEventListener('uncapturederror', (e) => this.fail(e.error.message));
    device.lost.then((info) => this.fail(`the graphics device was lost: ${info.message || info.reason}`));
    const info = adapter.info || {};
    this.name = new TextEncoder().encode(`WebGPU, ${info.description || [info.vendor, info.architecture].filter(Boolean).join(' ') || 'unnamed device'}`);
    this.format = navigator.gpu.getPreferredCanvasFormat();
    this.context = canvas.getContext('webgpu');
    this.context.configure({ device, format: this.format, alphaMode: 'opaque' });
    this.objects = new Map(); // by the program's number
    this.shaders = SHADERS.map(() => null);
    this.layouts = new Map(); // bind group layouts by what is in them
    this.frame = { draws: 0, bytes: 0, submits: 0 }; // since the last read by the page
    this.pushLayout = device.createBindGroupLayout({ entries: [{ binding: 0, visibility: 7, buffer: { type: 'uniform', hasDynamicOffset: true, minBindingSize: PUSH_BYTES } }] });
    this.emptyLayout = device.createBindGroupLayout({ entries: [] });
    this.emptyGroup = device.createBindGroup({ layout: this.emptyLayout, entries: [] });
    this.roomForPushes(4096);
    this.blits = new Map();
    if (!this.wait) this.ensureBlitter(false);
    this.imports = {
      caps: (out) => {
        this.words().set([device.features.has('float32-filterable') ? 1 : 0, device.limits.maxTextureDimension2D], out >>> 2);
      },
      name: (out, room) => {
        const n = Math.min(this.name.length, room);
        new Uint8Array(this.memory.buffer).set(this.name.subarray(0, n), out >>> 0);
        return n;
      },
      canvas: (out) => this.words().set([canvas.width, canvas.height], out >>> 2),
      make: (kind, id, at, count) => {
        const w = this.words().slice(at >>> 2, (at >>> 2) + count);
        this.make(kind, id, w, new Float32Array(w.buffer));
      },
      drop: (kind, id) => this.drop(id),
      submit: (at, count, pushes) => this.submit(at >>> 2, count, pushes),
    };
  }

  attach(instance) {
    this.memory = instance.exports.memory;
  }

  fail(message) {
    if (this.errors.length < 20) {
      this.errors.push(message);
      console.error('WebGPU:', message);
      if (this.onerror) this.onerror(message);
    }
  }

  // The program's memory as words. The view is made again when the memory has grown.
  words() {
    if (!this.u32 || this.u32.buffer !== this.memory.buffer) {
      this.u32 = new Uint32Array(this.memory.buffer);
      this.f32 = new Float32Array(this.memory.buffer);
    }
    return this.u32;
  }

  // ---- objects -------------------------------------------------------------------------------------------------------

  make(kind, id, w, f) {
    const { device } = this;
    switch (kind) {
      case MAKE.BUFFER: {
        const [size, usage, host] = w;
        const b = { size: (size + 3) & ~3, host, dirty: [], uniform: (usage & 16) !== 0, gpu: null };
        // a staging buffer is only copied from, and one that is only copied to is for reading back: neither needs to be on the GPU
        if (!host || (usage & ~3) !== 0) {
          b.gpu = device.createBuffer({ size: b.size, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.COPY_SRC | (usage & 128 ? GPUBufferUsage.VERTEX : 0) | (usage & 64 ? GPUBufferUsage.INDEX : 0) | (usage & 16 ? GPUBufferUsage.UNIFORM : 0) | (usage & 32 ? GPUBufferUsage.STORAGE : 0) });
        }
        this.objects.set(id, b);
        break;
      }
      case MAKE.IMAGE: {
        const [format, width, height, samples, usage] = w;
        const name = TEXTURE_FORMAT[format];
        const texture = device.createTexture({
          size: [width, height],
          format: name,
          sampleCount: samples,
          usage: GPUTextureUsage.TEXTURE_BINDING | (usage & USAGE_ATTACHMENT ? GPUTextureUsage.RENDER_ATTACHMENT : 0) | (samples === 1 && name !== 'depth32float' ? GPUTextureUsage.COPY_DST | GPUTextureUsage.COPY_SRC : 0),
        });
        this.objects.set(id, { texture, format: name, view: texture.createView() });
        break;
      }
      case MAKE.CANVAS_IMAGE:
        this.objects.set(id, { canvas: true });
        break;
      case MAKE.VIEW:
        this.objects.set(id, this.objects.get(w[0]).view);
        break;
      case MAKE.SAMPLER: {
        const [mag, min, u, v, compareOn, compare] = w;
        const d = { magFilter: mag ? 'linear' : 'nearest', minFilter: min ? 'linear' : 'nearest', addressModeU: ADDRESS[u], addressModeV: ADDRESS[v] };
        if (compareOn) d.compare = COMPARE[compare];
        this.objects.set(id, device.createSampler(d));
        break;
      }
      case MAKE.MODULE:
        this.objects.set(id, this.shader(w[0]));
        break;
      case MAKE.PASS:
        this.objects.set(id, readPass(w));
        break;
      case MAKE.FRAMEBUFFER:
        this.objects.set(id, { width: w[0], height: w[1], views: Array.from(w.subarray(3, 3 + w[2]), (v) => this.objects.get(v)) });
        break;
      case MAKE.PIPELINE:
        this.objects.set(id, this.pipeline(w, f));
        break;
      case MAKE.COMPUTE: {
        const shader = this.objects.get(w[0]);
        const groups = this.groupsOf([[shader, GPUShaderStage.COMPUTE]]);
        this.objects.set(id, this.start({ groups, buffers: [] }, 'Compute', { label: shader.name, layout: this.pipelineLayout(groups), compute: { module: shader.module, entryPoint: 'main' } }));
        break;
      }
      case MAKE.SET:
        this.objects.set(id, { bindings: new Map(), groups: new Map() });
        break;
      case MAKE.WRITE_SET: {
        const set = this.objects.get(id);
        const [binding, type, a, b, c] = w;
        if (type === 6 || type === 7) set.bindings.set(binding, { buffer: this.objects.get(a), offset: b, range: c });
        else set.bindings.set(binding, { sampler: this.objects.get(a), view: this.objects.get(b) });
        set.groups.clear();
        break;
      }
    }
  }

  drop(id) {
    const o = this.objects.get(id);
    if (!o) return;
    this.objects.delete(id);
    if (o.texture) o.texture.destroy();
    else if (o.host !== undefined && o.gpu) o.gpu.destroy();
  }

  // A shader with what it binds, read from its text: `group`, `binding` and what a bind group layout has to say of each.
  shader(index) {
    if (this.shaders[index]) return this.shaders[index];
    const { name, code } = SHADERS[index];
    const bindings = [];
    for (const m of code.matchAll(/@group\((\d+)\) @binding\((\d+)\)\s*var(?:<([a-z_, ]+)>)?\s+(\w+): ([^;]+);/g)) {
      const [, group, binding, space, variable, type] = m;
      const b = { group: +group, binding: +binding };
      if (b.group === PUSH_GROUP) continue;
      if (space === 'uniform') b.entry = { buffer: { type: 'uniform' } };
      else if (space) b.entry = { buffer: { type: space.includes('write') ? 'storage' : 'read-only-storage' } };
      else if (type === 'sampler') b.entry = { sampler: { type: 'filtering' } };
      else if (type === 'sampler_comparison') b.entry = { sampler: { type: 'comparison' } };
      else if (type.startsWith('texture_depth')) b.entry = { texture: { sampleType: 'depth' } };
      else if (type.startsWith('texture_multisampled')) b.entry = { texture: { sampleType: 'unfilterable-float', multisampled: true } };
      // read texel by texel: any format will do (32-bit float and depth cannot be filtered everywhere)
      else b.entry = { texture: { sampleType: new RegExp(`textureSample\\w*\\(${variable}\\b`).test(code) ? 'float' : 'unfilterable-float' } };
      bindings.push(b);
    }
    this.shaders[index] = { name, module: this.device.createShaderModule({ label: name, code }), bindings };
    return this.shaders[index];
  }

  // For sets 0 and 1 of a pipeline: null, or the layout, the bindings in it and a key that says what they are.
  groupsOf(stages) {
    const groups = [null, null];
    for (let g = 0; g < PUSH_GROUP; g++) {
      const entries = new Map();
      for (const [shader, visibility] of stages) {
        for (const b of shader.bindings) {
          if (b.group !== g) continue;
          const e = entries.get(b.binding);
          if (!e) entries.set(b.binding, { binding: b.binding, visibility, ...b.entry });
          else {
            e.visibility |= visibility;
            if (b.entry.texture && b.entry.texture.sampleType === 'float') e.texture = b.entry.texture;
          }
        }
      }
      if (entries.size === 0) continue;
      const list = [...entries.values()].sort((a, b) => a.binding - b.binding);
      const key = JSON.stringify(list);
      if (!this.layouts.has(key)) this.layouts.set(key, this.device.createBindGroupLayout({ entries: list }));
      groups[g] = { key, layout: this.layouts.get(key), bindings: list.map((e) => e.binding) };
    }
    return groups;
  }

  pipelineLayout(groups) {
    return this.device.createPipelineLayout({ bindGroupLayouts: [...groups.map((g) => (g ? g.layout : this.emptyLayout)), this.pushLayout] });
  }

  pipeline(w, f) {
    let i = 0;
    const next = () => w[i++];
    const vertex = this.objects.get(next());
    const fragmentId = next();
    const fragment = fragmentId === NONE ? null : this.objects.get(fragmentId);
    const pass = this.objects.get(next());
    const subpass = pass.subpasses[next()];
    const samples = next();
    const buffers = [];
    for (let n = next(); n > 0; n--) {
      const binding = next();
      buffers[binding] = { arrayStride: next(), stepMode: next() ? 'instance' : 'vertex', attributes: [] };
    }
    for (let n = next(); n > 0; n--) {
      const [shaderLocation, binding, format, offset] = [next(), next(), next(), next()];
      buffers[binding].attributes.push({ shaderLocation, format: VERTEX_FORMAT[format], offset });
    }
    const topology = TOPOLOGY[next()];
    const cull = next();
    const frontFace = next() ? 'cw' : 'ccw';
    const biased = next();
    const bias = { depthBias: Math.round(f[i]), depthBiasSlopeScale: f[i + 1], depthBiasClamp: f[i + 2] };
    i += 3;
    const [test, write, compare] = [next(), next(), next()];
    const targets = [];
    for (let k = 0, n = next(); k < n; k++) {
      const [on, sc, dc, oc, sa, da, oa, writeMask] = [next(), next(), next(), next(), next(), next(), next(), next()];
      const target = { format: pass.attachments[subpass.colors[k].attachment].format, writeMask };
      if (on) target.blend = { color: { srcFactor: FACTOR[sc], dstFactor: FACTOR[dc], operation: BLEND_OP[oc] }, alpha: { srcFactor: FACTOR[sa], dstFactor: FACTOR[da], operation: BLEND_OP[oa] } };
      targets.push(target);
    }
    const stages = [[vertex, GPUShaderStage.VERTEX]];
    if (fragment) stages.push([fragment, GPUShaderStage.FRAGMENT]);
    const groups = this.groupsOf(stages);
    const d = {
      label: `${vertex.name} + ${fragment ? fragment.name : 'depth only'}`,
      layout: this.pipelineLayout(groups),
      vertex: { module: vertex.module, entryPoint: 'main', buffers: Array.from(buffers, (b) => b || null) },
      primitive: { topology, frontFace, cullMode: cull === 2 ? 'back' : cull === 1 ? 'front' : 'none' },
      multisample: { count: samples },
    };
    if (fragment) d.fragment = { module: fragment.module, entryPoint: 'main', targets };
    else if (targets.length > 0) {
      if (!this.emptyFragModule) {
        this.emptyFragModule = this.device.createShaderModule({ label: 'empty_frag', code: '@fragment fn main() {}' });
      }
      d.fragment = { module: this.emptyFragModule, entryPoint: 'main', targets };
    }
    if (subpass.depth !== NONE) {
      d.depthStencil = { format: pass.attachments[subpass.depth].format, depthWriteEnabled: test !== 0 && write !== 0, depthCompare: test ? COMPARE[compare] : 'always' };
      if (biased) Object.assign(d.depthStencil, bias);
    }
    return this.start({ groups, buffers: buffers.map((b) => ({ stride: b.arrayStride, instance: b.stepMode === 'instance' })) }, 'Render', d);
  }

  // Fills in `gpu` of a pipeline, now or when the browser has compiled it.
  start(pipeline, kind, d) {
    if (this.wait) {
      pipeline.gpu = this.device[`create${kind}Pipeline`](d);
      return pipeline;
    }
    const p = this.device[`create${kind}PipelineAsync`](d)
      .then((gpu) => (pipeline.gpu = gpu), (e) => this.fail(`${d.label}: ${e.message}`))
      .finally(() => {
        this.making.delete(p);
        this.madeCount++;
      });
    this.making.add(p);
    return pipeline;
  }

  // Resolves when every pipeline asked for so far can draw. `progress(done, all)` is called as they come.
  async ready(progress = () => {}) {
    while (this.making.size > 0) {
      progress(this.madeCount, this.madeCount + this.making.size);
      await Promise.race(this.making);
    }
  }

  // The bind group of a set as a pipeline wants it.
  bindGroup(set, group) {
    let g = set.groups.get(group.key);
    if (!g) {
      const entries = group.bindings.map((binding) => {
        const b = set.bindings.get(binding >> 1);
        if (b.buffer) return { binding, resource: { buffer: b.buffer.gpu, offset: b.offset, size: b.range || undefined } };
        return { binding, resource: binding & 1 ? b.sampler : b.view };
      });
      g = { gpu: this.device.createBindGroup({ layout: group.layout, entries }), uniforms: group.bindings.map((b) => set.bindings.get(b >> 1).buffer).filter((b) => b && b.host) };
      set.groups.set(group.key, g);
    }
    return g;
  }

  roomForPushes(count) {
    if (this.pushRoom >= count) return;
    this.pushRoom = Math.max(count, (this.pushRoom || 0) * 2);
    if (this.pushBuffer) this.pushBuffer.destroy();
    this.pushBuffer = this.device.createBuffer({ size: this.pushRoom * PUSH_STRIDE, usage: GPUBufferUsage.UNIFORM | GPUBufferUsage.COPY_DST });
    this.pushGroup = this.device.createBindGroup({ layout: this.pushLayout, entries: [{ binding: 0, resource: { buffer: this.pushBuffer, size: PUSH_BYTES } }] });
    this.pushWords = new Uint32Array((this.pushRoom * PUSH_STRIDE) / 4);
  }

  // ---- frames --------------------------------------------------------------------------------------------------------

  // Replays recorded commands. Everything the program wrote into mapped memory goes to the GPU just before them, as the draws need it.
  submit(at, count, pushes) {
    const w = this.words();
    const f = this.f32;
    const { device, queue, objects } = this;
    this.roomForPushes(pushes + 1);
    const encoder = device.createCommandEncoder();
    const end = at + count;
    const touched = new Set(); // mapped buffers with something to copy
    let pass = null; // the open render pass
    let open = null; // what it was begun with: { pass, framebuffer, clears, subpass }
    let pipeline = null;
    let sets = [null, null];
    let vertexBuffers = []; // [{ buffer, offset }]
    let indexBuffer = null; // { buffer, offset }
    let viewport = null;
    let scissor = null;
    let blend = null;
    let clear = null;
    // the push constants as they are set, and the slot they were last written to
    const push = new Uint32Array(PUSH_BYTES / 4);
    let slot = 0;
    let pushStale = true;
    // what the open pass has already been told
    let told = {};

    const mark = (buffer, from, to) => {
      const d = buffer.dirty;
      const n = d.length;
      if (n && from >= d[n - 2] && to <= d[n - 1]) return;
      if (n && from <= d[n - 1] + GAP && from >= d[n - 2]) d[n - 1] = Math.max(d[n - 1], to);
      else d.push(from, to);
      touched.add(buffer);
    };
    const bind = (target) => {
      if (told.pipeline !== pipeline) {
        target.setPipeline(pipeline.gpu);
        told.pipeline = pipeline;
      }
      for (let g = 0; g < PUSH_GROUP; g++) {
        const want = pipeline.groups[g];
        const group = want ? this.bindGroup(sets[g], want) : null;
        const gpu = group ? group.gpu : this.emptyGroup;
        if (told[g] !== gpu) {
          target.setBindGroup(g, gpu);
          told[g] = gpu;
        }
        if (group) for (const b of group.uniforms) mark(b, 0, b.size);
      }
      if (pushStale) {
        this.pushWords.set(push, (slot * PUSH_STRIDE) / 4);
        slot++;
        pushStale = false;
        told.push = -1;
      }
      if (told.push !== slot) {
        target.setBindGroup(PUSH_GROUP, this.pushGroup, [Math.max(slot - 1, 0) * PUSH_STRIDE]);
        told.push = slot;
      }
    };
    const begin = () => {
      const { pass: p, framebuffer: fb, clears, subpass } = open;
      const s = p.subpasses[subpass];
      const d = { colorAttachments: [] };
      const ops = (a) => ({
        load: p.first[a] === subpass ? LOAD[p.attachments[a].load] : 'load',
        store: p.last[a] === subpass && p.attachments[a].store ? 'discard' : 'store',
      });
      for (const c of s.colors) {
        const o = ops(c.attachment);
        const v = clears[c.attachment];
        const a = { view: fb.views[c.attachment], loadOp: o.load, storeOp: o.store };
        if (o.load === 'clear') a.clearValue = v ? { r: v[0], g: v[1], b: v[2], a: v[3] } : { r: 0, g: 0, b: 0, a: 0 };
        if (c.resolve !== NONE) a.resolveTarget = fb.views[c.resolve];
        d.colorAttachments.push(a);
      }
      if (s.depth !== NONE) {
        const a = { view: fb.views[s.depth] };
        if (s.readOnly) a.depthReadOnly = true;
        else {
          const o = ops(s.depth);
          a.depthLoadOp = o.load;
          a.depthStoreOp = o.store;
          if (o.load === 'clear') a.depthClearValue = clears[s.depth] ? clears[s.depth][0] : 0;
        }
        d.depthStencilAttachment = a;
      }
      pass = encoder.beginRenderPass(d);
      told = {};
    };

    let i = at;
    while (i < end) {
      const op = w[i++];
      switch (op) {
        case OP.BEGIN_PASS: {
          const clears = [];
          const n = w[i + 2];
          for (let k = 0; k < n; k++) clears.push(f.slice(i + 3 + k * 4, i + 7 + k * 4));
          open = { pass: objects.get(w[i]), framebuffer: objects.get(w[i + 1]), clears, subpass: 0 };
          begin();
          i += 3 + n * 4;
          break;
        }
        case OP.NEXT_SUBPASS:
          pass.end();
          open.subpass++;
          begin();
          break;
        case OP.END_PASS:
          pass.end();
          pass = null;
          break;
        case OP.PIPELINE:
          pipeline = objects.get(w[i++]);
          break;
        case OP.VIEWPORT:
          viewport = f.slice(i, i + 6);
          i += 6;
          break;
        case OP.SCISSOR:
          scissor = w.slice(i, i + 4);
          i += 4;
          break;
        case OP.BLEND:
          // only the constant's alpha is ever a factor, and WebGPU's "constant" is the constant channel by channel
          blend = f[i + 3];
          i += 4;
          break;
        case OP.VERTEX_BUFFERS: {
          const first = w[i++];
          const n = w[i++];
          for (let k = 0; k < n; k++, i += 2) vertexBuffers[first + k] = { buffer: objects.get(w[i]), offset: w[i + 1] };
          break;
        }
        case OP.PUSH: {
          const offset = w[i++];
          const n = w[i++];
          push.set(w.subarray(i, i + n), offset);
          pushStale = true;
          i += n;
          break;
        }
        case OP.SETS: {
          const first = w[i++];
          const n = w[i++];
          for (let k = 0; k < n; k++) sets[first + k] = objects.get(w[i++]);
          break;
        }
        case OP.INDEX_BUFFER:
          indexBuffer = { buffer: objects.get(w[i]), offset: w[i + 1] };
          i += 2;
          break;
        case OP.DRAW:
        case OP.DRAW_INDEXED: {
          const indexed = op === OP.DRAW_INDEXED;
          const [count, instances, first, base] = [w[i], w[i + 1], w[i + 2], indexed ? w[i + 3] | 0 : 0]; // base: added to every index
          const firstInstance = w[i + (indexed ? 4 : 3)];
          i += indexed ? 5 : 4;
          if (!pipeline.gpu) break; // still being compiled (see `ready`)
          bind(pass);
          if (told.viewport !== viewport) {
            pass.setViewport(viewport[0], viewport[1], viewport[2], viewport[3], viewport[4], viewport[5]);
            told.viewport = viewport;
          }
          if (told.scissor !== scissor) {
            pass.setScissorRect(scissor[0], scissor[1], scissor[2], scissor[3]);
            told.scissor = scissor;
          }
          if (blend !== null && told.blend !== blend) {
            pass.setBlendConstant({ r: blend, g: blend, b: blend, a: blend });
            told.blend = blend;
          }
          for (let k = 0; k < pipeline.buffers.length; k++) {
            const v = vertexBuffers[k];
            if (told[`v${k}`] !== v) {
              pass.setVertexBuffer(k, v.buffer.gpu, v.offset);
              told[`v${k}`] = v;
            }
            if (v.buffer.host) {
              const { stride, instance } = pipeline.buffers[k];
              if (instance) mark(v.buffer, v.offset + firstInstance * stride, v.offset + (firstInstance + instances) * stride);
              else if (indexed) mark(v.buffer, v.offset, v.buffer.size); // which vertices the indices name is not known here
              else mark(v.buffer, v.offset + first * stride, v.offset + (first + count) * stride);
            }
          }
          if (indexed) {
            if (told.index !== indexBuffer) {
              pass.setIndexBuffer(indexBuffer.buffer.gpu, 'uint32', indexBuffer.offset);
              told.index = indexBuffer;
            }
            if (indexBuffer.buffer.host) mark(indexBuffer.buffer, indexBuffer.offset + first * 4, indexBuffer.offset + (first + count) * 4);
            pass.drawIndexed(count, instances, first, base, firstInstance);
          } else pass.draw(count, instances, first, firstInstance);
          this.frame.draws++;
          break;
        }
        case OP.DISPATCH: {
          if (!pipeline.gpu) {
            i += 3;
            break;
          }
          const c = encoder.beginComputePass();
          told = {};
          bind(c);
          c.dispatchWorkgroups(w[i], w[i + 1], w[i + 2]);
          c.end();
          i += 3;
          break;
        }
        case OP.COPY_BUFFER: {
          const from = objects.get(w[i]);
          const to = objects.get(w[i + 1]);
          const [fromAt, toAt] = [w[i + 2], w[i + 3]];
          const size = (w[i + 4] + 3) & ~3;
          if (from.host) queue.writeBuffer(to.gpu, toAt, this.memory.buffer, from.host + fromAt, size);
          else encoder.copyBufferToBuffer(from.gpu, fromAt, to.gpu, toAt, size);
          this.frame.bytes += size;
          i += 5;
          break;
        }
        case OP.COPY_TO_IMAGE: {
          const from = objects.get(w[i]);
          const to = objects.get(w[i + 1]);
          const width = w[i + 6];
          const height = w[i + 7];
          const bytesPerRow = (w[i + 3] || width) * TEXEL_BYTES[to.format];
          queue.writeTexture({ texture: to.texture, origin: [w[i + 4], w[i + 5]] }, this.memory.buffer, { offset: from.host + w[i + 2], bytesPerRow }, [width, height]);
          this.frame.bytes += bytesPerRow * height;
          i += 8;
          break;
        }
        case OP.READ: {
          const [width, height] = [w[i + 1], w[i + 2]];
          const bytesPerRow = (width * 4 + 255) & ~255;
          if (!this.read || this.read.width !== width || this.read.height !== height) {
            if (this.read) this.read.buffer.destroy();
            this.read = { width, height, bytesPerRow, buffer: device.createBuffer({ size: bytesPerRow * height, usage: GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ }) };
          }
          encoder.copyTextureToBuffer({ texture: objects.get(w[i]).texture }, { buffer: this.read.buffer, bytesPerRow }, [width, height]);
          i += 3;
          break;
        }
        case OP.CLEAR:
          clear = f.slice(i + 1, i + 5);
          i += 5;
          break;
        case OP.BLIT:
          this.blit(encoder, objects.get(w[i]), clear, w[i + 2], w[i + 3], w[i + 4], w[i + 5], w[i + 6]);
          i += 7;
          break;
        default:
          throw new Error(`gpu.mjs: unknown command ${op}`);
      }
    }
    for (const b of touched) this.flush(b);
    if (slot > 0) queue.writeBuffer(this.pushBuffer, 0, this.pushWords, 0, (slot * PUSH_STRIDE) / 4);
    queue.submit([encoder.finish()]);
    this.frame.submits++;
  }

  // The last picture the program read back: { width, height, rgba }.
  async picture() {
    const { width, height, bytesPerRow, buffer } = this.read;
    await buffer.mapAsync(GPUMapMode.READ);
    const rows = new Uint8Array(buffer.getMappedRange());
    const rgba = new Uint8Array(width * height * 4);
    for (let y = 0; y < height; y++) rgba.set(rows.subarray(y * bytesPerRow, y * bytesPerRow + width * 4), y * width * 4);
    buffer.unmap();
    return { width, height, rgba };
  }

  // Copies the marked pieces of a mapped buffer to the GPU.
  flush(buffer) {
    const d = buffer.dirty;
    const pieces = [];
    for (let k = 0; k < d.length; k += 2) pieces.push([d[k], d[k + 1]]);
    buffer.dirty = [];
    pieces.sort((a, b) => a[0] - b[0]);
    for (let k = 0; k < pieces.length; ) {
      let [from, to] = pieces[k++];
      while (k < pieces.length && pieces[k][0] <= to + GAP) to = Math.max(to, pieces[k++][1]);
      from &= ~3;
      to = Math.min((to + 3) & ~3, buffer.size);
      if (to > from) this.queue.writeBuffer(buffer.gpu, from, this.memory.buffer, buffer.host + from, to - from);
      this.frame.bytes += to - from;
    }
  }

  ensureBlitter(sync = false) {
    if (this.blitter) return;
    if (this.blitterMaking) {
      if (!sync) return;
    }
    if (!this.blitterModule) {
      this.blitterModule = this.device.createShaderModule({
        label: 'blit',
        code: `@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var picture_s: sampler;
struct Out { @builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32> }
@vertex fn corner(@builtin(vertex_index) i: u32) -> Out {
  let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
  return Out(vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), p);
}
@fragment fn paint(in: Out) -> @location(0) vec4<f32> { return vec4<f32>(textureSampleLevel(picture, picture_s, in.uv, 0.0).rgb, 1.0); }`,
      });
      this.blitSamplers = ['nearest', 'linear'].map((magFilter) => this.device.createSampler({ magFilter, minFilter: magFilter }));
    }
    const d = { layout: 'auto', vertex: { module: this.blitterModule, entryPoint: 'corner' }, fragment: { module: this.blitterModule, entryPoint: 'paint', targets: [{ format: this.format }] } };
    if (sync || this.wait) {
      this.blitter = this.device.createRenderPipeline(d);
    } else if (!this.blitterMaking) {
      this.blitterMaking = true;
      const p = this.device.createRenderPipelineAsync(d)
        .then((gpu) => { if (!this.blitter) this.blitter = gpu; }, (e) => this.fail(`blit: ${e.message}`))
        .finally(() => {
          this.making.delete(p);
          this.madeCount++;
        });
      this.making.add(p);
    }
  }

  // The finished picture into a rectangle of the canvas, the rest in the clear colour.
  blit(encoder, from, clear, x0, y0, x1, y1, linear) {
    if (!this.blitter) this.ensureBlitter(true);
    const target = this.context.getCurrentTexture();
    const same = x1 - x0 === from.texture.width && y1 - y0 === from.texture.height;
    if (!from.blits) from.blits = [];
    const which = linear && !same ? 1 : 0;
    from.blits[which] ||= this.device.createBindGroup({ layout: this.blitter.getBindGroupLayout(0), entries: [{ binding: 0, resource: from.view }, { binding: 1, resource: this.blitSamplers[which] }] });
    const c = clear || [0, 0, 0, 1];
    const pass = encoder.beginRenderPass({ colorAttachments: [{ view: target.createView(), loadOp: 'clear', storeOp: 'store', clearValue: { r: c[0], g: c[1], b: c[2], a: 1 } }] });
    // the canvas may have changed its size since the program asked for it: this once the picture is cut
    const [w, h] = [Math.min(x1, target.width) - x0, Math.min(y1, target.height) - y0];
    if (w > 0 && h > 0) {
      pass.setViewport(x0, y0, w, h, 0, 1);
      pass.setPipeline(this.blitter);
      pass.setBindGroup(0, from.blits[which]);
      pass.draw(3);
    }
    pass.end();
  }
}

// MAKE_PASS: the attachments and subpasses, and in which subpass each attachment is first and last drawn to or tested against.
function readPass(w) {
  let i = 0;
  const attachments = [];
  for (let n = w[i++]; n > 0; n--, i += 4) attachments.push({ format: TEXTURE_FORMAT[w[i]], samples: w[i + 1], load: w[i + 2], store: w[i + 3] });
  const subpasses = [];
  const first = [];
  const last = [];
  for (let k = 0, n = w[i++]; k < n; k++) {
    const colors = [];
    const use = (a) => {
      if (first[a] === undefined) first[a] = k;
      last[a] = k;
    };
    for (let c = w[i++]; c > 0; c--, i += 2) {
      colors.push({ attachment: w[i], resolve: w[i + 1] });
      use(w[i]);
    }
    const [depth, readOnly] = [w[i], w[i + 1] !== 0];
    i += 2;
    if (depth !== NONE) use(depth);
    subpasses.push({ colors, depth, readOnly });
  }
  return { attachments, subpasses, first, last };
}
