// weather.mjs - checks the Rust port of the weather rules (world/worldgen/src/weather.rs) against the ORIGINAL JavaScript of ZombieGame,
// number for number, for the seeds dead-signal, ashfall and mirelands:
//   - weatherAt and windAt at 20,000 uniform times over 0..200,000 s per seed, and at every spell edge of the seed's timeline nudged 1e-9 s
//     either side (each must straddle a change of spell in the original); forcedWeather of each word;
//   - stepCover over four runs of 1,500 steps and wetness over 2,000 steps per seed (chained, from 0);
//   - gustAt at 20,000 times per seed; strikesIn over 100 windows per seed (some at negative places), each strike and its spikes;
//   - hash32 on 240 keys, and stormDim, strikeBrightness, flashEnvelope, strikeSpikes, blizzardAmount, gustLift, snowSlant, swayGain and
//     thawIntensity over grids that include out-of-range inputs; the spell names;
//   - the sound: windVoiceLevel, windVoicePitch, enclosureCutoff, enclosureGain and the four curves of a thunder over its distance.
// The original functions are called as they are (weather.js, public/engine/weather/*.js). Each check is a number; a difference bigger than
// tolerance * max(1, |original|) fails, and so does a missing count: every spell must occur in every seed, and the strikes must be compared.
//
//   node tools/golden/weather.mjs [--root D:/Repositories/ZombieGame] [--tolerance 1e-9] --file out.txt
//     out.txt is the output of `weathercheck golden`; tools/check-weather.sh writes it to build/weather-golden.txt (run it in WSL, then this here)
//   node tools/golden/weather.mjs [--root ...] -- wsl -d rattle -u root -- /mnt/d/.../build/weathercheck-rustc
//     runs the command with `golden` appended (no Windows path mangling: the command runs in WSL, the paths are WSL paths)
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const argv = process.argv.slice(2);
let root = 'D:/Repositories/ZombieGame', tolerance = 1e-9, file = null, cmd = null;
for (let i = 0; i < argv.length; i++) {
  if (argv[i] === '--root') root = argv[++i];
  else if (argv[i] === '--tolerance') tolerance = Number(argv[++i]);
  else if (argv[i] === '--file') file = argv[++i];
  else if (argv[i] === '--') { cmd = argv.slice(i + 1); break; }
  else { console.error('unknown argument', argv[i]); process.exit(2); }
}
if (!file && !(cmd && cmd.length)) { console.error('usage: weather.mjs [--root dir] [--tolerance t] (--file out.txt | -- weathercheck-command...)'); process.exit(2); }

const imp = (f) => import(pathToFileURL(path.join(root, f)).href);
const weather = await imp('weather.js');
const wetnessMod = await imp('public/engine/weather/wetness.js');
const hashMod = await imp('public/engine/weather/hash.js');
const events = await imp('public/engine/weather/weather-events.js');
const storm = await imp('public/engine/weather/storm-look.js');
const snow = await imp('public/engine/weather/snow-look.js');
const windLook = await imp('public/engine/weather/wind-look.js');
const { weatherAt, forcedWeather, stepCover, windAt } = weather;
const { wetness } = wetnessMod;
const { hash32 } = hashMod;
const { gustAt, strikesIn } = events;
const { stormDim, strikeBrightness, flashEnvelope, strikeSpikes } = storm;
const { blizzardAmount, snowSlant, thawIntensity } = snow;
const { gustLift, swayGain } = windLook;
const sound = await imp('public/engine/weather/weather-sound-look.js');
const soundOf = { windlevel: sound.windVoiceLevel, windpitch: sound.windVoicePitch, cutoff: sound.enclosureCutoff, enclosed: sound.enclosureGain };

const SPELLS = ['clear', 'windy', 'rain', 'storm', 'snow', 'blizzard'];
const SEEDS = ['dead-signal', 'ashfall', 'mirelands'];

let text;
if (file) text = readFileSync(file, 'utf8');
else {
  const r = spawnSync(cmd[0], [...cmd.slice(1), 'golden'], { encoding: 'utf8', maxBuffer: 1 << 29 });
  if (r.status !== 0) { console.error('the command failed', r.status, r.error || r.stderr); process.exit(2); }
  text = r.stdout;
}
const lines = text.split('\n').filter((l) => l.startsWith('G ')).map((l) => l.trim().split(' '));

// ---- comparisons: numbers within the tolerance, the rest exactly ----
const failures = [];
const counts = { numbers: 0, exact: 0, weather: 0, wind: 0, gust: 0, strikes: 0, strikeFields: 0, cover: 0, wet: 0, hash: 0, scalars: 0, sound: 0, edgeStraddles: 0, forced: 0 };
const spellsSeen = Object.fromEntries(SEEDS.map((s) => [s, new Set()]));
let maxDiff = 0, maxWhere = '(none)';
function near(label, got, want) {
  counts.numbers++;
  const d = Math.abs(got - want);
  if (d > maxDiff) { maxDiff = d; maxWhere = label; }
  if (!(d <= tolerance * Math.max(1, Math.abs(want)))) failures.push(`${label}: rust ${got} js ${want}`);
}
function exact(label, got, want) {
  counts.exact++;
  if (got !== want) failures.push(`${label}: rust ${JSON.stringify(got)} js ${JSON.stringify(want)}`);
}
const num = (s) => Number(s);

// the weather of one line: tokens[i] is the spell word, then kind, intensity, storm, sight, hearing, the pull count and the pulls
function checkWeather(label, tk, i, want, into) {
  exact(label + ' spell', tk[i], want.spell);
  exact(label + ' kind', tk[i + 1], want.kind);
  near(label + ' intensity', num(tk[i + 2]), want.intensity);
  near(label + ' storm', num(tk[i + 3]), want.storm);
  near(label + ' sight', num(tk[i + 4]), want.sightScale);
  near(label + ' hearing', num(tk[i + 5]), want.hearingScale);
  const n = num(tk[i + 6]);
  exact(label + ' pull count', n, want.wind.length);
  for (let k = 0; k < want.wind.length; k++) {
    const p = want.wind[k], at = i + 7 + 3 * k;
    near(`${label} pull ${k} strength`, num(tk[at]), p.strength);
    near(`${label} pull ${k} gust`, num(tk[at + 1]), p.gust);
    near(`${label} pull ${k} blend`, num(tk[at + 2]), p.blend);
  }
  if (into) into();
}

// ---- walk the lines, by tag ----
const cover = new Map(), wet = new Map();
const strikeQueries = {};
let forcedSeen = 0;
for (const tk of lines) {
  const tag = tk[1];
  if (tag === 'forced') {
    const want = forcedWeather(tk[2]);
    checkWeather(`forced ${tk[2]}`, tk, 2, want, () => { counts.forced++; });
    forcedSeen++;
  } else if (tag === 'weather') {
    const name = tk[2], t = num(tk[3]);
    const w = weatherAt(t, undefined, name);
    checkWeather(`weather ${name} ${tk[3]}`, tk, 4, w, () => {
      counts.weather++;
      spellsSeen[name].add(w.spell);
    });
    // a time next to an edge must straddle a change of spell in the original (so the edge really is tested)
    if (weatherAt(t - 1e-9, undefined, name).spell !== weatherAt(t + 1e-9, undefined, name).spell) counts.edgeStraddles++;
  } else if (tag === 'wind') {
    const name = tk[2], t = num(tk[3]);
    const w = windAt(t, weatherAt(t, undefined, name), name);
    near(`wind ${name} ${tk[3]} dir`, num(tk[4]), w.dir);
    near(`wind ${name} ${tk[3]} strength`, num(tk[5]), w.strength);
    near(`wind ${name} ${tk[3]} gust`, num(tk[6]), w.gust);
    counts.wind++;
  } else if (tag === 'gust') {
    near(`gust ${tk[2]} ${tk[3]}`, num(tk[4]), gustAt(num(tk[3]), tk[2]));
    counts.gust++;
  } else if (tag === 'strikes') {
    const name = tk[2], t0 = num(tk[3]), t1 = num(tk[4]), x = num(tk[5]), y = num(tk[6]), r = num(tk[7]), n = num(tk[8]);
    const want = strikesIn(t0, t1, name, x, y, r);
    const label = `strikes ${name} ${tk[3]}..${tk[4]} at ${tk[5]} ${tk[6]} r ${tk[7]}`;
    exact(label + ' count', n, want.length);
    for (let k = 0; k < want.length; k++) {
      const s = want[k], at = 9 + 5 * k;
      near(label + ' t', num(tk[at]), s.t);
      near(label + ' x', num(tk[at + 1]), s.x);
      near(label + ' y', num(tk[at + 2]), s.y);
      near(label + ' power', num(tk[at + 3]), s.power);
      exact(label + ' spikes', num(tk[at + 4]), strikeSpikes(s.id));
      counts.strikeFields += 5;
      counts.strikes++;
    }
    strikeQueries[name] = (strikeQueries[name] || 0) + 1;
  } else if (tag === 'cover') {
    const key = tk[2] + ' ' + tk[3];
    const k = num(tk[4]);
    if (k === 0) cover.set(key, 0);
    const before = cover.get(key);
    const next = stepCover(before, weatherAt(num(tk[5]), undefined, tk[2]), num(tk[6]));
    near(`cover ${key} step ${k}`, num(tk[7]), next);
    cover.set(key, next);
    counts.cover++;
  } else if (tag === 'wet') {
    const name = tk[2], k = num(tk[3]);
    if (k === 0) wet.set(name, 0);
    const next = wetness(wet.get(name), num(tk[4]), num(tk[5]));
    near(`wet ${name} step ${k}`, num(tk[6]), next);
    wet.set(name, next);
    counts.wet++;
  } else if (tag === 'hash') {
    const want = hash32(tk[2]);
    exact(`hash ${tk[2]}`, num(tk[3]), want);
    counts.hash++;
  } else if (tag === 'stormdim') {
    near(`stormdim ${tk[2]} ${tk[3]}`, num(tk[4]), stormDim(num(tk[2]), num(tk[3])));
    counts.scalars++;
  } else if (tag === 'brightness') {
    near(`brightness ${tk[2]}`, num(tk[3]), strikeBrightness(num(tk[2])));
    counts.scalars++;
  } else if (tag === 'flash') {
    near(`flash ${tk[2]} ${tk[3]}`, num(tk[4]), flashEnvelope(num(tk[2]), false, num(tk[3])));
    counts.scalars++;
  } else if (tag === 'spikes') {
    exact(`spikes ${tk[2]}`, num(tk[3]), strikeSpikes(tk[2]));
    counts.scalars++;
  } else if (tag === 'blizzard') {
    near(`blizzard ${tk[2]} ${tk[3]}`, num(tk[4]), blizzardAmount(num(tk[2]), num(tk[3])));
    counts.scalars++;
  } else if (tag === 'gustlift') {
    near(`gustlift ${tk[2]} ${tk[3]}`, num(tk[4]), gustLift(num(tk[2]), num(tk[3])));
    counts.scalars++;
  } else if (soundOf[tag]) {
    near(`${tag} ${tk[2]} ${tk[3]}`, num(tk[4]), soundOf[tag](num(tk[2]), num(tk[3])));
    counts.sound++;
  } else if (tag === 'thunder') {
    const d = num(tk[2]), power = num(tk[3]);
    [sound.thunderDelay(d), sound.thunderLevel(d, power), sound.crackShare(d), sound.rumbleSeconds(d)].forEach((want, k) => near(`thunder ${d} ${k}`, num(tk[4 + k]), want));
    counts.sound += 4;
  } else if (tag === 'slant') {
    near(`slant ${tk[2]}`, num(tk[3]), snowSlant(num(tk[2])));
    counts.scalars++;
  } else if (tag === 'sway') {
    near(`sway ${tk[2]}`, num(tk[3]), swayGain(num(tk[2])));
    counts.scalars++;
  } else if (tag === 'thaw') {
    near(`thaw ${tk[2]} ${tk[3]}`, num(tk[4]), thawIntensity(num(tk[2]), tk[3] === '1'));
    counts.scalars++;
  } else if (tag === 'named') {
    const want = SPELLS.indexOf(tk[2]);
    exact(`named ${tk[2]}`, num(tk[3]), want);
    if (want >= 0) exact(`named ${tk[2]} is an original spell`, forcedWeather(tk[2]).spell, tk[2]);
    counts.scalars++;
  } else {
    console.error('unknown line:', tk.join(' '));
    process.exit(2);
  }
}

// ---- coverage: the counts must be there, or the check does not pass ----
const coverage = [];
const need = (ok, msg) => { if (!ok) coverage.push(msg); };
for (const s of SEEDS) {
  const times = lines.filter((tk) => tk[1] === 'weather' && tk[2] === s).length;
  const winds = lines.filter((tk) => tk[1] === 'wind' && tk[2] === s).length;
  const gusts = lines.filter((tk) => tk[1] === 'gust' && tk[2] === s).length;
  need(times >= 20000, `${s}: only ${times} weatherAt times (need 20000)`);
  need(winds >= 20000, `${s}: only ${winds} windAt times (need 20000)`);
  need(gusts >= 20000, `${s}: only ${gusts} gustAt times (need 20000)`);
  for (const sp of SPELLS) need(spellsSeen[s].has(sp), `${s}: spell ${sp} never occurs`);
  need(counts.edgeStraddles > 0, 'no edge time straddles a spell change');
}
need(forcedSeen === 6, `forced words: ${forcedSeen} (need 6)`);
need(counts.strikes > 0, 'no strike compared');
need(Object.values(strikeQueries).reduce((a, b) => a + b, 0) >= 200, `only ${Object.values(strikeQueries).reduce((a, b) => a + b, 0)} strike windows (need 200)`);
need(counts.cover > 0 && counts.wet > 0, 'no cover or wetness steps');
need(counts.sound >= 1400, `only ${counts.sound} numbers of the sound (need 1400)`);

console.log(`weather golden: ${counts.numbers} numbers and ${counts.exact} exact values compared (tolerance ${tolerance})`);
console.log(`  weatherAt: ${counts.weather} times (${SEEDS.map((s) => lines.filter((tk) => tk[1] === 'weather' && tk[2] === s).length).join(', ')} per seed), of which ${counts.edgeStraddles} straddle a spell change within 1e-9 s`);
for (const s of SEEDS) console.log(`    ${s}: spells seen ${[...spellsSeen[s]].join(" ")}`);
console.log(`  windAt: ${counts.wind} times; gustAt: ${counts.gust}; forcedWeather: ${counts.forced} words`);
console.log(`  strikesIn: ${counts.strikes} strikes in ${Object.values(strikeQueries).reduce((a, b) => a + b, 0)} windows (${counts.strikeFields} fields)`);
console.log(`  stepCover: ${counts.cover} steps; wetness: ${counts.wet} steps; hash32: ${counts.hash} keys; scalar grid points: ${counts.scalars}; of the sound: ${counts.sound}`);
console.log(`  largest difference: ${maxDiff} at ${maxWhere}`);
for (const c of coverage) failures.push('coverage: ' + c);
if (failures.length === 0) {
  console.log('ALL PASS');
} else {
  console.log(`FAIL: ${failures.length} differences or gaps`);
  for (const f of failures.slice(0, 20)) console.log('  ' + f);
  process.exit(1);
}
