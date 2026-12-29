// large - the large towns of every seed's island (worldgen::roads::with_large, docs/design/cities.md): that there are two, far enough apart and built up all
// round, what stands in them, and that no two lots and no lot and street lie on each other.

use worldgen::civic::{flats, organic_sites, BLOCK, CENTRE, CHURCH, DINER, FIRE, ORDER, PLAYGROUND, POLICE, SCHOOL, SHOP, SQUARE, TOWER};
use worldgen::hash::Seed;
use worldgen::island::DEFAULT_RADIUS;
use worldgen::organic::{rect_seg, rects_overlap, OLot};
use worldgen::roads::{organic_radius, town_at, with_large, KERB_W};
use worldgen::terrain::Cache;

// A lot's rectangle: its middle, its direction along the front, half its width and half its depth (and `more` all round).
fn around(l: &OLot, more: f64) -> [f64; 6] {
    [l.px, l.py, -l.fy, l.fx, l.w * 0.5 + more, l.d * 0.5 + more]
}

pub fn run(name: &str) -> bool {
    let mut plain = Seed::new(name);
    plain.island = DEFAULT_RADIUS;
    plain.relief = true;
    plain.civic = true;
    plain.rivers = true;
    plain.roads = true;
    plain.grown = true;
    plain.flow = true;
    plain.sea = true;
    let seed = with_large(&plain);
    let mut ok = seed.larges == 2 && with_large(&seed).large == seed.large && plain.larges == 0;
    let mut cache = Cache::new();
    cache.towns.organic = true;
    cache.air.on = true;
    cache.ready_isle(&seed);
    let mut said = String::new();
    for k in 0..seed.larges as usize {
        let t = town_at(&seed, seed.large[k].0 as i32, seed.large[k].1 as i32);
        let i = cache.org.slot(&seed, &mut cache.lakes, &t);
        let p = &cache.org.slots[i];
        let r = organic_radius(&t);
        let mut has = [0usize; 256];
        let mut quarter = [0usize; 4];
        let (mut centre, mut blocks, mut small) = (0, 0, 0);
        for l in p.lots.iter() {
            has[l.civic as usize] += 1;
            quarter[(l.px > p.cx) as usize + 2 * (l.py > p.cy) as usize] += 1;
            if ((l.px - p.cx) * (l.px - p.cx) + (l.py - p.cy) * (l.py - p.cy)).sqrt() < CENTRE * r {
                centre += 1;
                blocks += flats(l.civic) as usize;
            }
            small += (flats(l.civic) && (l.w < 512.0 || l.d < 360.0)) as usize;
        }
        // how far out the nearer church is
        let inner = p.lots.iter().filter(|l| l.civic == CHURCH).map(|l| ((l.px - p.cx) * (l.px - p.cx) + (l.py - p.cy) * (l.py - p.cy)).sqrt() / r).fold(9.0, f64::min);
        let mut on = 0;
        for a in 0..p.lots.len() {
            let me = around(&p.lots[a], 29.0);
            for b in 0..a {
                on += rects_overlap(&me, &around(&p.lots[b], 29.0)) as usize;
            }
            for q in p.pieces.iter() {
                on += (rect_seg(me[0], me[1], me[2], me[3], p.lots[a].w * 0.5, p.lots[a].d * 0.5, q.x1, q.y1, q.x2, q.y2) < q.hw + KERB_W) as usize;
            }
        }
        // the same again, given out from nothing
        let mut again = p.lots.clone();
        for l in again.iter_mut() {
            l.civic = 0;
        }
        let kinds = organic_sites(&t, &again, &ORDER);
        let same = (0..again.len()).all(|n| kinds[n].kind == p.lots[n].civic);
        let fewest = *quarter.iter().min().unwrap_or(&0);
        let good = p.lots.len() > 400 && fewest * 6 > p.lots.len() && blocks * 2 > centre && has[BLOCK as usize] > 80 && has[TOWER as usize] == 8 && has[SCHOOL as usize] == 2
            && has[POLICE as usize] == 2 && has[FIRE as usize] == 2 && has[SQUARE as usize] == 3 && has[PLAYGROUND as usize] == 5 && has[SHOP as usize] == 19 && has[DINER as usize] == 4 && has[CHURCH as usize] == 2 && inner < 0.45;
        said.push_str(&format!("; {} lots ({} in the poorest quarter), {} blocks and {} towers, {} of {} in the centre flats, {} on top of something, {} too small, {} churches, one {:.2} out", p.lots.len(), fewest, has[BLOCK as usize], has[TOWER as usize], blocks, centre, on, small, has[CHURCH as usize], inner));
        ok = ok && good && same && on == 0 && small == 0;
    }
    println!("{} {}: {} large towns{}", if ok { "PASS" } else { "FAIL" }, name, seed.larges, said);
    ok
}
