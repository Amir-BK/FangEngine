// squadview - the camera over the ground in Squad (squad.rs, docs/design/squad.md), the pointer, and the keys and clicks that become orders. The pointer is the game's own, moved by
// the mouse's motion (the host turns a free pointer into motion), so that a tape plays the same again.

use fang::host::{Input, BUTTON_LEFT, BUTTON_MIDDLE, BUTTON_RIGHT, KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_B, KEY_C, KEY_E, KEY_ESCAPE, KEY_F, KEY_FIRE, KEY_G, KEY_I, KEY_M, KEY_Q, KEY_R, KEY_RESTART, KEY_TAB, KEY_THRUST, KEY_V};
use fang::math::{cos, sin, tan, Quat, Vec3};
use survival::npcio::wrap;
use survival::squad::{self as rules, Say, METRE};
use survival::weapon;

use crate::game::Game;
use crate::squad::{ahead, flat, Phase, Squad};
use crate::squadgrid::long;
use crate::squadpanel::{self, Before, Spot};
use crate::squadplan::Order;
use crate::world::World;

const PAN: f64 = 700.0; // units a second, at the usual height
const USUAL: f64 = 760.0;
const NEAR: f64 = 300.0; // the camera's distance from what it looks at
const FAR: f64 = 2300.0;
const EDGE: f64 = 6.0; // pixels: at the edge of the picture the pointer moves it
const CLICKED: f64 = 34.0; // pixels at 720 lines: so near somebody the pointer is on him
const CLOSER: f64 = 12.0; // the same for one's own, whom one more often wants to walk past than to pick: on the figure itself, but not less than this

pub struct View {
    pub at: [f64; 3], // what is looked at,
    pub to: [f64; 3], // and where that goes
    pub yaw: f32,
    pub yaw_to: f32,
    pub tilt: f32, // down, radians
    pub far: f64,
    pub far_to: f64,
    pub eye: [f64; 3],
    pub pointer: [f64; 2], // pixels of the picture
    pub size: (i32, i32),
    pub fov: f32,
    pub system: bool, // the pointer is where the system shows its own
    moved: bool, // the pointer, ever
}

pub struct Hover {
    pub spot: Option<Spot>, // of the panel: then nothing on the ground
    pub unit: Option<usize>,
    pub cell: Option<usize>,
    pub at: [f64; 3],
    pub way: Vec<[f64; 3]>, // of the chosen one, to there
    pub cost: i32,
    pub odds: f64,
    of: (usize, usize, i32, bool, i32, [i64; 2], [i64; 2]), // what `odds` is of
}

impl Hover {
    pub fn none() -> Hover {
        Hover { spot: None, unit: None, cell: None, at: [0.0; 3], way: Vec::new(), cost: 0, odds: 0.0, of: (usize::MAX, 0, 0, false, 0, [0; 2], [0; 2]) }
    }
}

impl View {
    pub fn new(at: [f64; 3]) -> View {
        View { at: at, to: at, yaw: 0.0, yaw_to: 0.0, tilt: 0.86, far: USUAL, far_to: USUAL, eye: at, pointer: [640.0, 360.0], size: (1280, 720), fov: 1.0, system: false, moved: false }
    }

    pub fn look_at(&mut self, at: [f64; 3]) {
        self.to = at;
    }

    // The motion that brings the pointer to a pixel of the picture.
    pub fn toward(&self, x: i32, y: i32) -> (i32, i32) {
        // (out of the window it does not move the picture)
        let (w, h, b) = (self.size.0, self.size.1, EDGE as i32 + 3);
        let out = x < 0 || y < 0 || x >= w || y >= h;
        let (x, y) = if out { (x.max(b).min(w - b), y.max(b).min(h - b)) } else { (x, y) };
        (x - self.pointer[0] as i32, y - self.pointer[1] as i32)
    }

    // The way through a pixel of the picture.
    fn ray(&self, p: [f64; 2]) -> [f64; 3] {
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        let focal = 0.5 * h / tan(0.5 * self.fov) as f64;
        let (x, y) = ((p[0] - 0.5 * w) / focal, (0.5 * h - p[1]) / focal);
        let (st, ct) = (sin(self.tilt) as f64, cos(self.tilt) as f64);
        let (fx, fy) = ahead(self.yaw);
        let level = ct + y * st;
        [fx * level - fy * x, fy * level + fx * x, -st + y * ct]
    }

    // Where in the picture a place is; None: behind the camera.
    pub fn seen(&self, at: [f64; 3]) -> Option<[f64; 2]> {
        let (w, h) = (self.size.0 as f64, self.size.1 as f64);
        let focal = 0.5 * h / tan(0.5 * self.fov) as f64;
        let d = [at[0] - self.eye[0], at[1] - self.eye[1], at[2] - self.eye[2]];
        let (st, ct) = (sin(self.tilt) as f64, cos(self.tilt) as f64);
        let (fx, fy) = ahead(self.yaw);
        let level = d[0] * fx + d[1] * fy;
        let deep = level * ct - d[2] * st;
        if deep < 20.0 {
            return None;
        }
        let up = level * st + d[2] * ct;
        let side = -d[0] * fy + d[1] * fx;
        Some([0.5 * w + side / deep * focal, 0.5 * h - up / deep * focal])
    }
}

fn whole(p: [f64; 3]) -> [i64; 2] {
    [p[0].floor() as i64, p[1].floor() as i64]
}

impl Squad {
    fn moves_view(&mut self, input: &Input) {
        let dt = self.dt.min(0.1);
        let v = &mut self.view;
        let (w, h) = (v.size.0 as f64, v.size.1 as f64);
        let turns = input.buttons & BUTTON_MIDDLE != 0;
        if turns {
            v.yaw_to = wrap(v.yaw_to - input.dx as f32 * 0.005);
            v.yaw = v.yaw_to;
            v.tilt = (v.tilt + input.dy as f32 * 0.004).max(0.45).min(1.45);
        } else {
            if input.dx != 0 || input.dy != 0 {
                v.moved = true;
            }
            v.pointer = [(v.pointer[0] + input.dx as f64).max(0.0).min(w - 1.0), (v.pointer[1] + input.dy as f64).max(0.0).min(h - 1.0)];
        }
        let mut go = [0.0f64; 2];
        if input.up() {
            go[1] += 1.0;
        }
        if input.down() {
            go[1] -= 1.0;
        }
        if input.left() {
            go[0] -= 1.0;
        }
        if input.right() {
            go[0] += 1.0;
        }
        if v.moved && !turns {
            let p = v.pointer;
            go[0] += if p[0] < EDGE { -1.0 } else if p[0] > w - EDGE - 1.0 { 1.0 } else { 0.0 };
            go[1] += if p[1] < EDGE { 1.0 } else if p[1] > h - EDGE - 1.0 { -1.0 } else { 0.0 };
        }
        if go[0] != 0.0 || go[1] != 0.0 {
            let (fx, fy) = ahead(v.yaw);
            let pace = PAN * dt * (v.far / USUAL).max(0.5);
            v.to[0] += (fx * go[1] - fy * go[0]) * pace;
            v.to[1] += (fy * go[1] + fx * go[0]) * pace;
            v.at[0] += (fx * go[1] - fy * go[0]) * pace;
            v.at[1] += (fy * go[1] + fx * go[0]) * pace;
        }
        let half = crate::squad::HALF;
        for k in 0..2 {
            v.to[k] = v.to[k].max(self.site[k] - half).min(self.site[k] + half);
            v.at[k] = v.at[k].max(self.site[k] - half).min(self.site[k] + half);
        }
        if input.wheel != 0 {
            v.far_to = (v.far_to * if input.wheel > 0 { 0.86 } else { 1.0 / 0.86 }).max(NEAR).min(FAR);
        }
        let part = 1.0 - (-7.0 * dt).exp();
        for k in 0..3 {
            v.at[k] += (v.to[k] - v.at[k]) * part;
        }
        v.far += (v.far_to - v.far) * part;
        v.yaw = wrap(v.yaw + wrap(v.yaw_to - v.yaw) * part as f32);
        let (fx, fy) = ahead(v.yaw);
        let (st, ct) = (sin(v.tilt) as f64, cos(v.tilt) as f64);
        v.eye = [v.at[0] - fx * ct * v.far, v.at[1] - fy * ct * v.far, v.at[2] + 30.0 + st * v.far];
    }

    // What lies under the pointer.
    fn points(&mut self, world: &World) {
        let u = self.view.size.1 as f64 / 720.0;
        let p = self.view.pointer;
        let mut best = CLICKED * u;
        self.hover.unit = None;
        self.hover.spot = self.spot(p);
        match self.hover.spot {
            None => {}
            Some(s) => {
                if let Spot::Card(i) = s {
                    self.hover.unit = Some(i);
                }
                self.hover.cell = None;
                self.hover.way.clear();
                self.hover.cost = 0;
                return;
            }
        }
        for i in 0..self.units.len() {
            let o = &self.units[i];
            if !o.alive || !o.ours && !o.seen {
                continue;
            }
            let high = if o.low { 22.0 } else { 32.0 };
            if let Some(q) = self.view.seen([o.at[0], o.at[1], o.at[2] + high]) {
                let d = (q[0] - p[0]).hypot((q[1] - p[1]) * 0.7);
                // (whoever is still tied up is to be cut loose, and as easy to hit as a foe)
                let on = if o.ours && !o.bound {
                    let half = self.view.seen(o.at).map_or(0.0, |f| (f[1] - q[1]).abs());
                    half.max(CLOSER * u).min(CLICKED * u)
                } else {
                    CLICKED * u
                };
                if d < best && d < on {
                    best = d;
                    self.hover.unit = Some(i);
                }
            }
        }
        // down along the way until it is under the ground that one stands on
        let ray = self.view.ray(p);
        let mut cell = None;
        if ray[2] < -0.02 {
            let mut t = ((self.view.eye[2] - self.site[2] - 160.0) / -ray[2]).max(0.0);
            let mut n = 0;
            while n < 400 && cell.is_none() {
                let at = [self.view.eye[0] + ray[0] * t, self.view.eye[1] + ray[1] * t, self.view.eye[2] + ray[2] * t];
                match self.grid.at(at[0], at[1]) {
                    Some(c) if self.grid.free[c] => {
                        if at[2] <= self.grid.z[c] as f64 + 1.0 {
                            cell = Some(c);
                            self.hover.at = at;
                        }
                    }
                    _ => {
                        if at[2] <= world.footing(at[0], at[1]) {
                            self.hover.at = at;
                            cell = self.grid.nearest(at[0], at[1], 2, &[]);
                            break;
                        }
                    }
                }
                t += 6.0;
                n += 1;
            }
        }
        let i = self.chosen;
        let key = (i, self.units[i].ap, whole(self.units[i].at));
        if self.orders(i) && (self.field.is_none() || self.field_of != key) {
            let most = if self.in_turns() { self.reach(i, self.units[i].ap) } else { 1.0e6 };
            self.field = self.field_from(i, most);
            self.field_of = key;
            self.hover.cell = None;
        }
        if cell != self.hover.cell || cell.is_none() {
            self.hover.cell = cell;
            self.hover.way.clear();
            self.hover.cost = 0;
            if let (Some(c), Some(f)) = (cell, &self.field) {
                if f.reached(c) {
                    self.hover.way = self.grid.way(f, c);
                    self.hover.cost = rules::walk(long(self.units[i].at, &self.hover.way) / METRE, self.units[i].low);
                }
            }
        }
        if let Some(j) = self.hover.unit {
            if !self.units[j].ours && self.orders(i) {
                let of = (i, j, self.units[i].aims, self.units[i].low, self.units[i].loaded as i32, whole(self.units[i].at), whole(self.units[j].at));
                if of != self.hover.of {
                    self.hover.of = of;
                    self.hover.odds = self.odds(world, i, j, self.units[i].aims, 0);
                }
            }
        }
    }

    // Too dear, or not possible: he says so.
    fn refuses(&mut self, what: Say) {
        let i = self.chosen;
        self.say(i, what);
    }

    fn gives(&mut self, world: &World, o: Order) {
        let i = self.chosen;
        if !self.orders(i) {
            return;
        }
        if self.order(world, i, o) {
            if matches!(o, Order::Walk(_)) && self.dice.next_u32() & 0x700 == 0 {
                self.say(i, Say::Goes);
            }
        } else {
            let u = &self.units[i];
            match o {
                Order::Shoot(..) if u.loaded == 0 => self.refuses(Say::Dry),
                Order::Shoot(..) if self.hover.odds <= 0.0 => self.tell(true, "No line of fire"),
                Order::Throw(at) if u.metres(at) > rules::THROWS => self.tell(true, "Too far to throw"),
                Order::Throw(_) if u.grenades == 0 => self.tell(true, "No grenades"),
                Order::Mend(_) if u.bandages == 0 => self.tell(true, "No bandages"),
                Order::Reload if u.spare == 0 => self.tell(true, "No more rounds"),
                Order::Reload => {}
                Order::Walk(_) if !self.in_turns() => {}
                _ => self.refuses(Say::Tired),
            }
        }
    }

    fn clicks(&mut self, world: &World, all: bool) {
        let i = self.chosen;
        if self.throwing {
            self.throwing = false;
            let at = match self.hover.unit {
                Some(j) => self.units[j].at,
                None => self.hover.at,
            };
            self.gives(world, Order::Throw(at));
            return;
        }
        if let Some(j) = self.hover.unit {
            if !self.units[j].ours {
                self.gives(world, Order::Shoot(j, self.units[i].aims, self.units[i].burst));
            } else if self.units[j].bound {
                self.gives(world, Order::Loose(j));
            } else if j != i {
                self.choose(j);
                self.say(j, Say::Picked);
            }
            return;
        }
        let c = match self.hover.cell {
            Some(c) => c,
            None => return,
        };
        if all && self.phase == Phase::Free {
            // everybody, side by side
            let mut taken: Vec<[f64; 3]> = Vec::new();
            let mid = self.grid.place(c);
            for k in 0..self.units.len() {
                if self.orders(k) {
                    self.units[k].act = None;
                    if let Some(to) = self.grid.nearest(mid[0], mid[1], 8, &taken) {
                        let p = self.grid.place(to);
                        taken.push(p);
                        taken.push([p[0] + 30.0, p[1], p[2]]);
                        let _ = self.order_walk(k, to, None);
                    }
                }
            }
            return;
        }
        self.gives(world, Order::Walk(c));
    }

    // Before they go: Enter sets out, I looks into the bags (squadkit.rs), Tab, a number or a card into another one's.
    fn brief(&mut self, pressed: u64, click: bool) {
        let spot = if click { self.brief_spot(self.view.pointer) } else { None };
        let four = self.cards();
        for (n, key) in [KEY_1, KEY_2, KEY_3, KEY_4].iter().enumerate() {
            if (pressed & key != 0 || spot == Some(Before::Card(n))) && n < four.len() {
                self.wants = Some(Some(four[n]));
            }
        }
        if let Some(i) = self.kit {
            if pressed & KEY_TAB != 0 {
                let n = four.iter().position(|k| *k == i).unwrap_or(0);
                self.wants = Some(Some(four[(n + 1) % four.len()]));
            }
            self.grabs = pressed & KEY_E != 0;
            if pressed & KEY_I != 0 || spot == Some(Before::Done) {
                self.wants = Some(None);
            }
            return;
        }
        if (pressed & (KEY_I | KEY_TAB) != 0 || spot == Some(Before::Equip)) && !four.is_empty() {
            self.wants = Some(Some(four[0]));
        } else if pressed & (KEY_RESTART | KEY_FIRE) != 0 || spot == Some(Before::Go) || self.auto && self.stood {
            self.phase = Phase::Free;
            self.say(self.chosen, Say::Picked);
        }
    }

    pub(crate) fn keys(&mut self, world: &World, input: &Input) {
        let mut pressed = input.keys & !self.held.0;
        let mut clicked = input.buttons & !self.held.1;
        self.held = (input.keys, input.buttons);
        let open = self.kit.is_some();
        if pressed & KEY_Q != 0 && !open {
            self.view.yaw_to = wrap(self.view.yaw_to + 0.7853982);
        }
        if pressed & KEY_E != 0 && !open {
            self.view.yaw_to = wrap(self.view.yaw_to - 0.7853982);
        }
        if self.phase == Phase::Brief {
            // (with a bag open the keys and the wheel are its window's)
            let mut only = *input;
            if self.kit.is_some() {
                only.keys = 0;
                only.wheel = 0;
                only.buttons = 0;
            }
            self.moves_view(&only);
            self.brief(pressed, clicked & BUTTON_LEFT != 0);
            return;
        }
        self.moves_view(input);
        if self.over() {
            return;
        }
        self.points(world);
        // a button is its key
        if let (Some(s), true) = (self.hover.spot, clicked & BUTTON_LEFT != 0) {
            clicked &= !BUTTON_LEFT;
            match s {
                Spot::Button(n) => match self.buttons().get(n) {
                    Some(b) if b.key == squadpanel::AIM => clicked |= BUTTON_RIGHT,
                    Some(b) => pressed |= b.key,
                    None => {}
                },
                Spot::Card(i) => pressed |= [KEY_1, KEY_2, KEY_3, KEY_4, KEY_5][i.min(4)],
                Spot::Gun => {}
            }
        }
        for (n, key) in [KEY_1, KEY_2, KEY_3, KEY_4, KEY_5].iter().enumerate() {
            if pressed & key != 0 && n < self.units.len() && self.units[n].ours && self.units[n].alive && !self.units[n].bound {
                if self.chosen == n {
                    self.view.look_at(self.units[n].at); // (once more: there he is)
                } else {
                    self.choose(n);
                    self.say(n, Say::Picked);
                    if self.view.seen(self.units[n].at).map_or(true, |p| p[0] < 0.1 * self.view.size.0 as f64 || p[0] > 0.9 * self.view.size.0 as f64 || p[1] < 0.1 * self.view.size.1 as f64 || p[1] > 0.75 * self.view.size.1 as f64) {
                        self.view.look_at(self.units[n].at);
                    }
                }
            }
        }
        if pressed & KEY_FIRE != 0 {
            self.next(1);
            self.view.look_at(self.units[self.chosen].at);
        }
        if pressed & KEY_V != 0 {
            self.roofs = !self.roofs;
        }
        if self.auto {
            return;
        }
        let i = self.chosen;
        if pressed & KEY_RESTART != 0 {
            self.end_turn();
        }
        if pressed & KEY_C != 0 {
            self.gives(world, Order::Low);
        }
        if pressed & KEY_R != 0 {
            self.gives(world, Order::Reload);
        }
        if pressed & KEY_F != 0 && rules::bursts(self.units[i].weapon) {
            self.units[i].burst = !self.units[i].burst;
        }
        if pressed & KEY_G != 0 {
            if self.units[i].grenades > 0 {
                self.throwing = !self.throwing;
            } else {
                self.tell(true, "No grenades");
            }
        }
        if pressed & KEY_B != 0 {
            let j = self.hover.unit.filter(|j| self.units[*j].ours && !self.units[*j].bound).unwrap_or(i);
            self.gives(world, Order::Mend(j));
        }
        if clicked & BUTTON_RIGHT != 0 {
            if self.throwing {
                self.throwing = false;
            } else if weapon::def(self.units[i].weapon).gun {
                self.units[i].aims = (self.units[i].aims + 1) % (rules::AIMS + 1);
            }
        }
        if clicked & BUTTON_LEFT != 0 {
            self.clicks(world, input.keys & KEY_THRUST != 0);
        }
    }

    // Whom one would lose sight of: the camera goes with who walks, if he leaves the middle of the picture.
    fn follows(&mut self) {
        // (when they play by themselves: with the first of them, or with the one they came for)
        let first = self.captive().filter(|c| !self.units[*c].bound).or(self.units.iter().position(|u| u.ours && u.alive)).unwrap_or(0);
        for k in 0..self.units.len() {
            let u = &self.units[k];
            if u.act.is_none() || !u.ours && !u.seen || self.phase == Phase::Free && k != if self.auto { first } else { self.chosen } {
                continue;
            }
            let (w, h) = (self.view.size.0 as f64, self.view.size.1 as f64);
            let out = match self.view.seen(u.at) {
                Some(p) => p[0] < 0.22 * w || p[0] > 0.78 * w || p[1] < 0.2 * h || p[1] > 0.68 * h,
                None => true,
            };
            if out && (self.phase != Phase::Free || self.auto) {
                let (at, to) = (u.at, self.view.to);
                let far = flat(at, to).max(1.0);
                let part = (6.0f64).min(far) / far;
                self.view.to = if far > 900.0 { at } else { [to[0] + (at[0] - to[0]) * part, to[1] + (at[1] - to[1]) * part, at[2]] };
            }
        }
    }
}

impl Game {
    // The size of the picture and its lens, for the pointer: the host says it before update.
    pub fn squad_frame(&mut self, width: i32, height: i32) {
        let fov = self.fov();
        if let Some(q) = self.squad.as_mut() {
            if q.view.size != (width, height) && width > 0 && height > 0 {
                q.view.pointer = [q.view.pointer[0] * width as f64 / q.view.size.0 as f64, q.view.pointer[1] * height as f64 / q.view.size.1 as f64];
                q.view.size = (width, height);
            }
            q.view.fov = fov;
        }
    }

    // The keys of this frame, first of all. Nothing of them goes on to the figure, which only stands in the middle of it all.
    pub(crate) fn squad_keys(&mut self, input: &Input) -> Input {
        let over = self.squad.as_ref().map_or(false, |q| q.over());
        if over && input.keys & KEY_RESTART != 0 && self.squad.as_ref().map_or(false, |q| q.held.0 & KEY_RESTART == 0) {
            let _ = self.start_squad();
        }
        if let Some(q) = self.squad.as_mut() {
            q.dt = (input.dt as f64).min(0.1);
            let before = q.phase == Phase::Brief;
            q.keys(&self.world, input);
            if let (true, Some(s)) = (before, self.survival.as_mut()) {
                if q.phase == Phase::Brief {
                    q.equips(s);
                } else {
                    q.sets_out(s);
                }
            }
            q.follows();
        }
        let mut left = *input;
        left.keys &= KEY_ESCAPE | KEY_TAB | KEY_M;
        left.buttons = 0;
        left.dx = 0;
        left.dy = 0;
        left.wheel = 0;
        left
    }

    // After the game's own camera: the one over the ground.
    pub(crate) fn squad_after(&mut self) {
        let q = match &self.squad {
            Some(q) => q,
            None => return,
        };
        let (e, yaw, tilt) = (q.view.eye, q.view.yaw, q.view.tilt);
        self.cam.x = e[0];
        self.cam.y = e[1];
        self.cam.alt = e[2];
        self.cam.yaw = yaw;
        self.cam.pitch = -tilt;
        self.cam_pos = Vec3::new(((e[0] - self.ox) * 0.01) as f32, (e[2] * 0.01) as f32, ((e[1] - self.oy) * 0.01) as f32);
        self.cam_orient = Quat::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), yaw).mul(Quat::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), -tilt)).normalized();
    }
}
