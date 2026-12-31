// survive_sights - looking down a gun's sights (docs/design/aiming.md, "The view"): the tap that raises them and what lowers them,
// each gun's numbers, and what is then drawn: the gun before the eye, the sights that only this view has, two hands with their
// sleeves, or the ring of a scope. The camera's way to the eye is the boom's (character.rs, Boom::sights); the cross-hair and the
// scope's reticle are the screen's (worldvk's survhud_draw.rs). Nothing here does anything while Sights::allowed is false.
//
// A gun's own space, as in survive_held: x along the barrel from the middle of the fist, y up, z right, in game units.

use fang::batch::{Batch, MAT_PLAIN};
use fang::camera::Camera;
use fang::color::Color;
use fang::host::{Input, BUTTON_RIGHT, KEY_THRUST};
use fang::math::{atan2, cos, sin, tan, Vec3, PI, TWO_PI};
use survival::fit::{self, SLOTS};
use survival::item::{self, ItemId};
use survival::weapon;

use crate::cam::Cam;
use crate::character::{Boom, Character};
use crate::survive::{Aim, Survival, AIM_RANGE};
use crate::survive_fight::InHand;
use crate::survive_held::{self, Holding};
use crate::world::World;

pub const TAP: f64 = 0.2; // seconds: the button let go within this is a tap,
const STUTTER: f64 = 0.05; // of which one frame is at most this much: in a frame that took long nobody knows when it was let go
pub const SWAP: f32 = 0.5; // of the camera's way to the eye: from here on the view is the sights'
pub const ZOOMS: [f32; 3] = [4.0, 6.0, 8.0]; // a scope's magnifications
const IRON_FOV: f32 = 46.0; // degrees down iron sights
const DOT_FOV: f32 = 50.0; // through a red dot, both eyes open
pub const SCOPE_ROUND: f32 = 0.92; // of the frame's height: the clear circle of a scope
const RING_AT: f32 = 6.0; // game units before the eye: beyond the near plane (5)

pub struct Sights {
    pub allowed: bool, // Game::sights_on
    pub blocked: bool, // a window of the program's is open (the console, the map)
    pub up: bool,
    pub pressed: f64, // seconds the button has been down, of what may still be a tap; below 0: of nothing
    pub zoom: usize,  // of ZOOMS
    pub view: bool,   // in this step the gun is drawn as the eye behind its sights has it
    weapon: u8,       // what was in hand at the press,
    sight: Option<ItemId>, // and the sight on it
    wanted: bool,     // the view was to go up in the step before
    // for the drawing
    pub eye: [f64; 3],
    pub look: [f64; 3],
    pub open: f32, // the field of view, radians
    sleeve: [u8; 3],
    cuff: [u8; 3],
    skin: [u8; 3],
    hand: Vec3, // how far the right hand is off the grip, at a bolt or a lever
    pump: f32, // how far back the left one is, with a pump gun's fore-end
}

// Where the eye is behind a gun and what it looks over: the eye at (eye, line, 0), looking along x, so that the line of sight is
// y = line.
#[derive(Clone, Copy)]
pub struct Gun {
    pub eye: f32,
    pub line: f32,
    pub scope: bool,
    pub dot: bool,
}

pub fn gun(w: u8) -> Gun {
    gun_of(w).unwrap_or(Gun { eye: -16.0, line: 2.65, scope: false, dot: false })
}

// The gun with `sight` on it: the eye looks through the dot's window or along the scope's axis. With none: gun(w), to the bit.
pub fn gun_fitted(w: u8, sight: Option<ItemId>) -> Gun {
    let mut g = gun(w);
    if let (Some(s), Some(p)) = (sight, survive_held::sight_place(w)) {
        g.dot = s == item::RED_DOT;
        g.scope = s == item::SCOPE;
        g.line = if g.dot { p.dot } else { p.scope };
        // (a red dot's view is wider than the irons': the eye a little farther back, or the near plane would cut the stock)
        if g.dot {
            g.eye -= 1.5;
        }
    }
    g
}

// A gun's own line (survivalcheck walks them all).
pub fn gun_of(w: u8) -> Option<Gun> {
    // (the eye so far back that the near plane cuts nothing that is in the frame)
    let (eye, line) = match w {
        weapon::PISTOL => (-15.0, 2.65),
        weapon::SHOTGUN => (-16.0, 2.65),
        weapon::SMG => (-16.0, 3.2),
        weapon::RIFLE => (-17.0, 2.8),
        weapon::MOSIN => (-16.0, 2.65),
        weapon::GARAND => (-15.0, 2.8),
        weapon::WINCHESTER => (-15.0, 2.75),
        weapon::AK => (-17.0, 3.0),
        weapon::CARBINE => (-16.0, 3.9),
        weapon::REVOLVER => (-14.0, 2.9),
        weapon::SAWN_OFF => (-14.0, 2.25),
        weapon::CROSSBOW => (-16.0, 2.9),
        _ => return None,
    };
    Some(Gun { eye: eye, line: line, scope: w == weapon::RIFLE, dot: false })
}

fn smooth(s: f32) -> f32 {
    s * s * (3.0 - 2.0 * s)
}

impl Sights {
    pub fn new() -> Sights {
        Sights { allowed: false, blocked: false, up: false, pressed: -1.0, zoom: 0, view: false, pump: 0.0, weapon: weapon::FISTS, sight: None, wanted: false, eye: [0.0; 3], look: [0.0, 1.0, 0.0], open: 0.0, sleeve: [0; 3], cuff: [0; 3], skin: [0; 3], hand: Vec3::ZERO }
    }

    // The field of view with the camera `s` of its way to the eye: with s == 0 the very bits of Camera::new().
    pub fn fov(&self, s: f32) -> f32 {
        let wide = Camera::new().fov_y;
        if s <= 0.0 {
            return wide;
        }
        let g = gun_fitted(self.weapon, self.sight);
        let narrow = if g.scope { 2.0 * atan2(tan(wide * 0.5) / ZOOMS[self.zoom], 1.0) } else if g.dot { DOT_FOV * PI / 180.0 } else { IRON_FOV * PI / 180.0 };
        wide + (narrow - wide) * smooth(s.min(1.0))
    }

    // Is the view through a scope?
    pub fn scoped(&self) -> bool {
        self.view && gun_fitted(self.weapon, self.sight).scope
    }

    // Is it through a red dot? (The dot is the screen's.)
    pub fn dotted(&self) -> bool {
        self.view && gun_fitted(self.weapon, self.sight).dot
    }
}

// The very point the cross-hair is on. Survival::aim looks for the ground in long steps, so that its target can be so much behind it,
// under the ground: on the cross-hair from the boom, and beside it from anywhere else.
fn marked(world: &World, aim: Aim) -> [f64; 3] {
    let t = aim.target;
    let under = |p: [f64; 3]| world.has((p[0] / 1000.0).floor() as i32, (p[1] / 1000.0).floor() as i32) && world.in_earth(p[0], p[1], p[2]);
    let back = |d: f64| [t[0] - aim.look[0] * d, t[1] - aim.look[1] * d, t[2] - aim.look[2] * d];
    let (mut near, mut far) = (AIM_RANGE / 64.0, 0.0);
    if !under(t) || under(back(near)) {
        return t;
    }
    for _k in 0..12 {
        let mid = (near + far) * 0.5;
        if under(back(mid)) {
            far = mid;
        } else {
            near = mid;
        }
    }
    back(far)
}

// Where the gun is, so that its line of sight is the middle of the frame. A shot kicks it back and up.
fn placed(w: u8, on: [Option<ItemId>; SLOTS], eye: [f64; 3], look: [f64; 3], shot: f32) -> InHand {
    let g = gun_fitted(w, on[fit::SIGHT]);
    let f = Vec3::new(look[0] as f32, look[2] as f32, look[1] as f32).normalized();
    let r = f.cross(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let u = r.cross(f).normalized();
    let back = (1.0 - shot / 0.16).max(0.0);
    let kick = back * back;
    let lift = match w {
        weapon::PISTOL => 0.08,
        weapon::REVOLVER => 0.11,
        weapon::SAWN_OFF => 0.10,
        weapon::CROSSBOW => 0.02,
        _ => 0.04,
    };
    let forward = (f + u * (kick * lift)).normalized();
    let up = r.cross(forward).normalized();
    let d = u * (0.25 * kick - g.line) - f * (g.eye + 0.9 * kick);
    InHand { weapon: w, at: [eye[0] + d.x as f64, eye[1] + d.z as f64, eye[2] + d.y as f64], forward: forward, up: up, on: on }
}

impl Survival {
    // The tap and what ends it, once a step before the step asks whether the player aims. True: the wheel was the scope's.
    pub fn sights_step(&mut self, input: &Input, clicked: u8, world: &World, cam: &Cam, ch: &Character, boom: &mut Boom, dt: f64) -> bool {
        let was_view = self.sights.view;
        self.sights.view = false;
        if !self.sights.allowed {
            return false;
        }
        let w = self.weapon();
        let afoot = self.player.on_foot && self.hide.is_none();
        // running: the key held, and moving, and able to (with ballistics or arms the key held while standing is the breath's)
        let running = input.keys & KEY_THRUST != 0 && !((self.ballistics || self.arms) && self.steady.key) && !self.sneaking && self.player.moving && self.needs.can_sprint();
        let can = !self.dead && afoot && !self.player.swimming && !self.player.climbing && self.leap.is_none() && !self.ui_open() && !self.building.on && !self.sights.blocked && boom.shoulder && weapon::def(w).gun && !running;
        let was = self.sights.up;
        let click = clicked & BUTTON_RIGHT != 0;
        // a sight that goes on or comes off lowers them, and the next look through a scope starts at its least
        let sight = self.fitted.on(w)[fit::SIGHT];
        let refitted = w == self.sights.weapon && sight != self.sights.sight;
        if refitted {
            self.sights.zoom = 0;
        }
        if !can || (was && (click || w != self.sights.weapon || refitted)) {
            self.sights.up = false;
            self.sights.pressed = -1.0;
        } else if click {
            self.sights.pressed = 0.0;
            self.sights.weapon = w;
            self.sights.sight = sight;
        } else if self.sights.pressed >= 0.0 {
            self.sights.pressed += dt.min(STUTTER);
            if w != self.sights.weapon || self.sights.pressed > TAP + 0.001 {
                self.sights.pressed = -1.0;
            } else if input.buttons & BUTTON_RIGHT == 0 {
                self.sights.up = true;
                self.sights.pressed = -1.0;
            }
        }
        // in a car, a boat, an aircraft or a wardrobe the boom is not asked for the camera: nothing is left of the view
        if !afoot {
            boom.drop_sights();
        }
        if self.dead && was_view {
            self.fight.held = None;
        }
        // as the view goes up the camera is turned so that the cross-hair stays on what it was on
        let wanted = self.sights.up && self.fight.reload_left <= 0.0 && !self.lie_between && !self.fight.room.blind;
        if wanted && !self.sights.wanted {
            let aim = self.aim(world, cam, ch);
            let t = marked(world, aim);
            let eye = Boom::eye(world, ch);
            let (dx, dy, dz) = (t[0] - eye[0], t[1] - eye[1], t[2] - eye[2]);
            let level = (dx * dx + dy * dy).sqrt();
            if level > 30.0 {
                boom.turn_for_sights(atan2(-(dx as f32), -(dy as f32)), atan2(dz as f32, level as f32));
            }
        }
        self.sights.wanted = wanted;
        if !wanted || !gun_fitted(w, sight).scope || input.wheel == 0 {
            return false;
        }
        let z = self.sights.zoom as i32 + input.wheel.max(-1).min(1);
        self.sights.zoom = z.max(0).min(ZOOMS.len() as i32 - 1) as usize;
        true
    }

    // The gun in the view, for Fight::held, and what its drawing needs.
    pub fn sights_held(&mut self, aim: Aim, ch: &Character, boom: &Boom, holding: Holding) -> InHand {
        let w = holding.weapon;
        let mut h = holding;
        h.upm = 1.0; // the hand's way in the gun's own units
        h.raised = true;
        let colors = ch.outfit.palette();
        self.sights.view = true;
        self.sights.eye = aim.eye;
        self.sights.look = aim.look;
        self.sights.open = self.sights.fov(boom.sights);
        self.sights.sleeve = colors[3];
        self.sights.cuff = colors[4];
        self.sights.skin = colors[0];
        self.sights.pump = survive_held::pumped(w, holding.shot, holding.reload) * crate::pumpgun::STROKE as f32;
        self.sights.hand = survive_held::hand_motion(h, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        placed(w, holding.on, aim.eye, aim.look, holding.shot)
    }

    // What only this view draws, about the gun `h` (which fight_props has drawn): sights, hands and sleeves.
    pub fn sights_props(&self, h: InHand, at: Vec3, out: &mut Batch) {
        let x = h.forward.normalized();
        let y = (h.up - x * h.up.dot(x)).normalized();
        let s = Space { o: at, x: x, y: y, z: x.cross(y) };
        out.mat = MAT_PLAIN;
        // (with a sight fitted the irons are folded away)
        if h.on[fit::SIGHT].is_none() {
            irons(out, s, h.weapon);
        }
        let grip = survive_held::grip_place(h.weapon).filter(|_p| h.on[fit::RAIL] == Some(item::FOREGRIP));
        self.hands(out, s, h.weapon, grip);
    }

    // The ring of the scope: black from the clear circle out past the corners of any frame, just beyond the near plane.
    pub fn scope_props(&self, ox: f64, oy: f64, out: &mut Batch) {
        let e = self.sights.eye;
        let o = Vec3::new(((e[0] - ox) * 0.01) as f32, (e[2] * 0.01) as f32, ((e[1] - oy) * 0.01) as f32);
        let f = Vec3::new(self.sights.look[0] as f32, self.sights.look[2] as f32, self.sights.look[1] as f32).normalized();
        let r = f.cross(Vec3::new(0.0, 1.0, 0.0)).normalized();
        let u = r.cross(f).normalized();
        let half = RING_AT * tan(self.sights.open * 0.5); // half the frame's height there
        let mid = o + f * (RING_AT * 0.01);
        let at = |a: f32, k: f32| mid + (r * cos(a) + u * sin(a)) * (half * k * 0.01);
        let black = Color::rgb(0, 0, 0);
        out.mat = MAT_PLAIN;
        let n = 128;
        for i in 0..n {
            let a = TWO_PI * (i as f32) / (n as f32);
            let b = TWO_PI * ((i + 1) as f32) / (n as f32);
            let p = [at(a, SCOPE_ROUND), at(a, 6.0), at(b, 6.0), at(b, SCOPE_ROUND)];
            // (wound so that they face the eye: the software renderer culls by that)
            out.add_tri_pts(p[0], p[1], p[2], black);
            out.add_tri_pts(p[0], p[2], p[3], black);
        }
    }

    fn hands(&self, b: &mut Batch, s: Space, w: u8, grip: Option<(f32, f32)>) {
        let c = |v: [u8; 3]| Color::rgb(v[0], v[1], v[2]);
        let (skin, sleeve, cuff) = (c(self.sights.skin), c(self.sights.sleeve), c(self.sights.cuff));
        let m = self.sights.hand;
        let long = survive_held::gun_hold(w).map_or(true, |g| g.0);
        // the right hand, round the grip: its half width, and how high the thumb goes over it
        let classic = weapon::classic(w) || w == weapon::RIFLE;
        let (half, over, behind) = if classic { (0.65, 0.95, -0.5) } else { (0.52, 0.3, -0.4) };
        let g = Space { o: s.at(m.x + behind, m.y, m.z), x: s.x, y: s.y, z: s.z };
        slab(b, g, -0.9, 0.6, -1.5, 0.0, half - 0.1, half + 0.5, skin); // the palm
        for k in 0..3 {
            // fingers: round the front and along the far side
            let y = -0.3 - 0.48 * (k as f32);
            finger(b, g.at(0.4, y, half + 0.4), g.at(0.95, y - 0.05, 0.1), 0.25, skin);
            finger(b, g.at(0.95, y - 0.05, 0.1), g.at(0.5, y - 0.1, -half - 0.2), 0.23, skin);
        }
        finger(b, g.at(-0.9, over - 0.6, half), g.at(-0.7, over - 0.2, -half - 0.1), 0.3, skin); // the thumb
        finger(b, g.at(-0.7, over - 0.2, -half - 0.1), g.at(0.4, over - 0.35, -half - 0.2), 0.26, skin);
        let wrist = g.at(-0.8, -0.9, half + 0.3);
        let elbow = g.at(-8.0, -8.0, 5.0);
        finger(b, g.at(0.0, -0.7, half + 0.2), wrist, 0.65, skin);
        tube(b, wrist, elbow, 0.7, 1.05, cuff);
        tube(b, elbow, g.at(-13.0, -14.0, 9.0), 1.1, 1.25, sleeve);
        // the left hand: under the fore-end, or cupped round the right one
        let (fore, low, wide) = match w {
            weapon::SHOTGUN => (11.2 - self.sights.pump, -0.3, 0.88),
            weapon::SMG => (7.0, 0.65, 0.55),
            weapon::RIFLE => (9.5, 0.0, 0.62),
            weapon::MOSIN => (12.5, -0.3, 0.68),
            weapon::GARAND => (12.0, -0.3, 0.68),
            weapon::WINCHESTER => (10.5, -0.2, 0.68),
            weapon::AK => (8.0, 0.1, 0.68),
            // (round the grip under its handguard)
            weapon::CARBINE => (7.7, -1.1, 0.45),
            weapon::SAWN_OFF => (4.2, -0.3, 0.82),
            weapon::CROSSBOW => (7.0, 0.5, 0.55),
            _ => (0.2, -1.6, 0.5),
        };
        // round a foregrip
        let (fore, low, wide) = match grip {
            Some((x, y)) => (x, y - survive_held::GRIP_FIST - 0.2, 0.45),
            None => (fore, low, wide),
        };
        if long {
            slab(b, s, fore - 1.1, fore + 1.0, low - 0.75, low, -wide - 0.2, wide, skin); // the palm
            for k in 0..4 {
                let x = fore - 0.85 + 0.58 * (k as f32);
                finger(b, s.at(x, low - 0.4, wide - 0.1), s.at(x, low + 0.1, wide + 0.3), 0.27, skin);
                finger(b, s.at(x, low + 0.1, wide + 0.3), s.at(x, low + 0.95, wide + 0.15), 0.25, skin);
            }
            finger(b, s.at(fore - 0.9, low - 0.3, -wide - 0.15), s.at(fore + 0.7, low + 0.8, -wide - 0.2), 0.32, skin); // the thumb
            let wrist = s.at(fore - 1.4, low - 0.7, -wide);
            let elbow = s.at(fore - 8.0, low - 8.0, -6.0);
            finger(b, s.at(fore - 0.6, low - 0.45, -0.3), wrist, 0.6, skin);
            tube(b, wrist, elbow, 0.65, 1.0, cuff);
            tube(b, elbow, s.at(fore - 13.0, low - 14.0, -10.0), 1.05, 1.2, sleeve);
        } else {
            slab(b, s, -0.9, 0.6, -1.85, -0.35, -1.3, -0.65, skin);
            for k in 0..3 {
                // over the right hand's fingers
                let y = -0.6 - 0.48 * (k as f32);
                finger(b, s.at(0.5, y, -1.1), s.at(1.35, y - 0.05, -0.2), 0.26, skin);
                finger(b, s.at(1.35, y - 0.05, -0.2), s.at(1.0, y - 0.1, 0.75), 0.23, skin);
            }
            finger(b, s.at(-0.6, -0.3, -1.0), s.at(0.8, 0.0, -0.9), 0.28, skin);
            let wrist = s.at(-0.7, -1.6, -1.15);
            let elbow = s.at(-6.0, -8.0, -5.5);
            finger(b, s.at(-0.2, -1.1, -1.0), wrist, 0.6, skin);
            tube(b, wrist, elbow, 0.65, 1.0, cuff);
            tube(b, elbow, s.at(-10.0, -14.0, -9.0), 1.05, 1.2, sleeve);
        }
    }
}

// A finger, or a joint of one.
fn finger(b: &mut Batch, p: Vec3, q: Vec3, r: f32, c: Color) {
    tube(b, p, q, r, r * 0.92, c);
}

// ---- shapes ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Space {
    o: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

impl Space {
    fn at(&self, x: f32, y: f32, z: f32) -> Vec3 {
        self.o + (self.x * x + self.y * y + self.z * z) * 0.01
    }
}

fn quad(b: &mut Batch, p: [Vec3; 4], c: Color) {
    let i = b.add_vertex(p[0]);
    b.add_vertex(p[1]);
    b.add_vertex(p[2]);
    b.add_vertex(p[3]);
    b.add_quad(i, i + 1, i + 2, i + 3, c);
}

// A box from x0 to x1, y0 to y1, z0 to z1.
fn slab(b: &mut Batch, s: Space, x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, c: Color) {
    let p = [s.at(x0, y0, z0), s.at(x1, y0, z0), s.at(x1, y0, z1), s.at(x0, y0, z1), s.at(x0, y1, z0), s.at(x1, y1, z0), s.at(x1, y1, z1), s.at(x0, y1, z1)];
    quad(b, [p[1], p[5], p[6], p[2]], c); // front
    quad(b, [p[0], p[3], p[7], p[4]], c); // back
    quad(b, [p[4], p[7], p[6], p[5]], c); // top
    quad(b, [p[0], p[1], p[2], p[3]], c); // bottom
    quad(b, [p[3], p[2], p[6], p[7]], c); // right
    quad(b, [p[0], p[4], p[5], p[1]], c); // left
}

// A six-sided tube from p to q, of radius r0 at p and r1 at q, closed at both ends.
fn tube(b: &mut Batch, p: Vec3, q: Vec3, r0: f32, r1: f32, c: Color) {
    let d = (q - p).normalized();
    let v = d.cross(Vec3::new(0.0, 1.0, 0.0)).normalized();
    let w = v.cross(d).normalized();
    let n = 6;
    for k in 0..n {
        let a = TWO_PI * (k as f32) / (n as f32);
        let e = TWO_PI * ((k + 1) as f32) / (n as f32);
        let ra = v * cos(a) + w * sin(a);
        let re = v * cos(e) + w * sin(e);
        let (s0, s1) = (p + ra * (r0 * 0.01), p + re * (r0 * 0.01));
        let (t0, t1) = (q + ra * (r1 * 0.01), q + re * (r1 * 0.01));
        quad(b, [s0, t0, t1, s1], c);
        b.add_tri_pts(q, t1, t0, c);
        b.add_tri_pts(p, s0, s1, c);
    }
}

// How wide the sights are is told in lines of a frame of 720 (LINE: one of them, for each unit from the eye), not in the gun's units: a
// notch 14 units from the eye and a post 45 from it then look as slim on every gun. A head is 8 lines wide at 30 m, a body 12.
const LINE: f32 = 0.00118; // tan(IRON_FOV / 2) / 360
const POST: f32 = 2.0; // half a front post,
const BEAD: f32 = 3.0; // half a bead,
const GAP: f32 = 13.0; // from the middle to an ear of the notch,
const EAR: (f32, f32) = (4.0, 5.0); // an ear's width, and how far it stays under the line,
const RING: (f32, f32) = (24.0, 27.5); // an aperture, inside and outside,
const WING: (f32, f32, f32) = (7.0, 9.0, 9.0); // the wings beside a post: from, to, and how far they stay under its top

// A post whose top is the line of sight, from `foot` up, at x; `one` is a line of the frame there.
fn post(b: &mut Batch, s: Space, x: f32, foot: f32, line: f32, one: f32, c: Color) {
    slab(b, s, x - 0.2, x + 0.2, foot, line, -POST * one, POST * one, c);
}

// The two wings that guard a post. They end under its top, so that nothing stands beside what is aimed at.
fn wings(b: &mut Batch, s: Space, x: f32, foot: f32, line: f32, one: f32, c: Color) {
    slab(b, s, x - 0.2, x + 0.2, foot, line - WING.2 * one, -WING.1 * one, -WING.0 * one, c);
    slab(b, s, x - 0.2, x + 0.2, foot, line - WING.2 * one, WING.0 * one, WING.1 * one, c);
}

// A bead about the line of sight on a stem.
fn bead(b: &mut Batch, s: Space, x: f32, foot: f32, line: f32, one: f32, stem: Color, c: Color) {
    let r = BEAD * one;
    slab(b, s, x - 0.15, x + 0.15, foot, line - r, -0.4 * r, 0.4 * r, stem);
    slab(b, s, x - 0.15, x + 0.15, line - r, line + r, -r, r, c);
}

// A notch at x: two thin ears on a base. They end a little under the line, so that the post is seen to be what one aims with.
fn notch(b: &mut Batch, s: Space, x: f32, foot: f32, line: f32, one: f32, c: Color) {
    let (gap, out, top) = (GAP * one, (GAP + EAR.0) * one, line - EAR.1 * one);
    slab(b, s, x - 0.2, x + 0.2, foot - 0.4, foot, -out, out, c);
    slab(b, s, x - 0.2, x + 0.2, foot, top, -out, -gap, c);
    slab(b, s, x - 0.2, x + 0.2, foot, top, gap, out, c);
}

// An aperture at x: a thin ring about the line of sight.
fn peep(b: &mut Batch, s: Space, x: f32, line: f32, one: f32, c: Color) {
    let (inner, outer) = (RING.0 * one, RING.1 * one);
    let n = 28;
    for i in 0..n {
        let a = TWO_PI * (i as f32) / (n as f32);
        let e = TWO_PI * ((i + 1) as f32) / (n as f32);
        let at = |t: f32, r: f32| s.at(x, line + sin(t) * r, cos(t) * r);
        quad(b, [at(a, inner), at(a, outer), at(e, outer), at(e, inner)], c);
    }
}

// The front and rear sights of this view: each gun's model has at most a lump where they go.
fn irons(b: &mut Batch, s: Space, w: u8) {
    let Gun { eye, line, .. } = gun(w);
    let one = |x: f32| (x - eye) * LINE;
    let dark = Color::rgb(30, 32, 36);
    let brass = Color::rgb(214, 170, 88);
    match w {
        weapon::PISTOL => {
            notch(b, s, -0.8, 2.2, line, one(-0.8), dark);
            post(b, s, 4.4, 2.2, line, one(4.4), dark);
        }
        weapon::SHOTGUN => bead(b, s, 23.5, 2.15, line, one(23.5), dark, brass), // at the muzzle
        weapon::SMG => {
            notch(b, s, -1.8, 2.75, line, one(-1.8), dark);
            post(b, s, 9.2, 2.6, line, one(9.2), dark);
        }
        weapon::MOSIN => {
            notch(b, s, 7.5, 2.12, line, one(7.5), dark);
            post(b, s, 29.35, 1.75, line, one(29.35), dark);
        }
        weapon::GARAND => {
            // the ring stands on the block at the back of the receiver
            peep(b, s, 0.4, line, one(0.4), dark);
            post(b, s, 24.35, 2.2, line, one(24.35), dark);
            wings(b, s, 24.35, 1.7, line, one(24.35), dark);
        }
        weapon::WINCHESTER => {
            notch(b, s, 7.0, 2.2, line, one(7.0), dark);
            slab(b, s, 6.8, 7.2, 1.2, 1.8, -0.2, 0.2, dark);
            post(b, s, 21.85, 2.3, line, one(21.85), dark);
        }
        weapon::AK => {
            // a notch on the block over the receiver, a post between its wings at the muzzle
            notch(b, s, 4.6, 2.55, line, one(4.6), dark);
            post(b, s, 17.5, 2.0, line, one(17.5), dark);
            wings(b, s, 17.5, 1.9, line, one(17.5), dark);
        }
        weapon::CARBINE => {
            // the ring on the carrying handle, the post on the tower
            slab(b, s, -1.5, -1.1, 3.3, line - RING.0 * one(-1.3), -0.12, 0.12, dark);
            peep(b, s, -1.3, line, one(-1.3), dark);
            post(b, s, 12.2, 3.1, line, one(12.2), dark);
            wings(b, s, 12.2, 2.9, line, one(12.2), dark);
        }
        weapon::REVOLVER => {
            notch(b, s, -0.7, 2.5, line, one(-0.7), dark);
            post(b, s, 6.65, 2.3, line, one(6.65), dark);
        }
        weapon::SAWN_OFF => bead(b, s, 10.9, 1.7, line, one(10.9), dark, brass), // between the two muzzles
        weapon::CROSSBOW => {
            notch(b, s, 2.9, 2.25, line, one(2.9), dark);
            post(b, s, 11.6, 1.9, line, one(11.6), dark);
        }
        _ => {} // the scope's rifle has none
    }
}
