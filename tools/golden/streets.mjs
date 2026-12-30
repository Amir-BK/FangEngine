// streets.mjs - lets the original's code run on our street plans. The streets of a grid town are laid out by a rule of our own (world/worldgen/src/roads.rs,
// build_town), so they cannot be compared with the original's; what the original makes of a town's streets (lots, civic plans, rivers) still is.
//
//   import { useStreets } from './streets.mjs'; useStreets(FILE);      before town-roads.js is imported
//
// FILE is what `worldcheck streets R SEED ...` prints: a line "S seed" for each seed, then "tx ty x,y x,y ..." for each of its towns. The original's
// buildTown is replaced when its module is loaded, in memory only. A town that FILE does not have is an error, not an empty town.
import { registerHooks } from 'node:module';
import { readFileSync } from 'node:fs';

export function useStreets(file) {
  const plans = new Map();
  let seed = '';
  for (const line of readFileSync(file, 'utf8').split('\n')) {
    if (line.startsWith('S ')) { seed = line.slice(2); continue; }
    const w = line.split(' ');
    if (w.length > 2) plans.set(`${seed}|${w[0]}|${w[1]}`, w.slice(2));
  }
  globalThis.streetsOf = (s, t) => {
    const p = plans.get(`${s}|${t.tx}|${t.ty}`);
    if (!p) throw new Error(`no streets for the town of region ${t.tx}, ${t.ty} of ${s}: ask worldcheck for more`);
    return new Set(p);
  };
  const HEAD = 'export function buildTown(seed, town) {';
  registerHooks({
    load(url, context, next) {
      const r = next(url, context);
      if (!url.endsWith('/town-roads.js')) return r;
      const text = r.source.toString();
      if (!text.includes(HEAD)) throw new Error('town-roads.js has no buildTown to replace');
      return { ...r, source: text.replace(HEAD, HEAD + ' return globalThis.streetsOf(seed, town);') };
    },
  });
}
