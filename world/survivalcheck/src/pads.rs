// The gamepad: fang::pad on its own (dead zone, presses, look), and worldlib::padkeys through Game: walking, the bag, a car and the plane,
// with a made-up pad and no device.

use fang::host::{Input, BUTTON_LEFT, BUTTON_RIGHT, KEY_1, KEY_BRAKE, KEY_C, KEY_D, KEY_E, KEY_ESCAPE, KEY_F, KEY_FIRE, KEY_I, KEY_LEFT, KEY_Q, KEY_RESTART, KEY_RIGHT, KEY_THRUST, KEY_UP};
use fang::pad::{dead_zone, Added, Pad, PadKeys, GAME, PAD_BACK, PAD_EAST, PAD_L3, PAD_LB, PAD_NORTH, PAD_R3, PAD_RB, PAD_SOUTH, PAD_START, PAD_UP, PAD_WEST};
use worldlib::game::Game;
use worldlib::padkeys::Hands;
use survival::mode::ROYALE;
use survival::weapon;

use crate::harness::{new_game, survival, survival_mut, Check, DT};

fn held(buttons: u32) -> Pad {
    let mut p = Pad::idle();
    p.buttons = buttons;
    p
}

fn stick(x: f32, y: f32) -> Pad {
    let mut p = Pad::idle();
    p.lx = x;
    p.ly = y;
    p
}

// One frame of the game with this pad, as worldvk does it.
fn play(g: &mut Game, h: &mut Hands, p: &Pad) -> Added {
    let a = h.step(p, g, DT);
    let i = Input { keys: a.keys, dt: DT, buttons: a.buttons, dx: a.dx, dy: a.dy, wheel: a.wheel };
    if g.survival.is_some() {
        survival_mut(g).foes.list.clear();
    }
    g.update(&i);
    g.update_horde(&i);
    a
}

fn plain(c: &mut Check) {
    let rest = dead_zone(0.1, -0.2, 0.24);
    let full = dead_zone(1.0, 0.0, 0.24);
    let edge = dead_zone(0.25, 0.0, 0.24);
    let corner = dead_zone(1.0, 1.0, 0.24);
    let length = (corner.0 * corner.0 + corner.1 * corner.1).sqrt();
    c.line(rest.0 == 0.0 && rest.1 == 0.0 && (full.0 - 1.0).abs() < 1e-5 && edge.0 > 0.0 && edge.0 < 0.05 && (length - 1.0).abs() < 1e-5, "pad: the dead zone is empty, begins at nothing and ends at 1, in the corners too");
    let p = Pad::from_xinput(0xFFFF, [255, 20], [-32768, 0], [0, 32767]);
    c.line(p.buttons == 0xF3FF && p.lt == 1.0 && p.rt == 0.0 && (p.lx + 1.0).abs() < 1e-4 && p.ly == 0.0 && (p.ry - 1.0).abs() < 1e-5, "pad: XInput's numbers, the least and the greatest");

    let mut k = PadKeys::new();
    let mut seen: Vec<bool> = Vec::new();
    for v in [0.4f32, 0.5, 0.35, 0.2, 0.4] {
        seen.push(k.step(&stick(v, 0.0), 0, &GAME, 0.0, DT).keys & KEY_RIGHT != 0);
    }
    c.line(!seen[0] && seen[1] && seen[2] && !seen[3] && !seen[4], "pad: a direction goes down half way over and does not flicker");
    let a = k.step(&stick(-0.7, 0.7), 0, &GAME, 0.0, DT);
    c.line(a.keys == KEY_LEFT | KEY_UP, "pad: a diagonal is two arrows");
    let a = k.step(&held(PAD_SOUTH | PAD_START), 0, &GAME, 0.0, DT);
    c.line(a.keys == KEY_FIRE | KEY_RESTART, "pad: in a plain game A is Space and Start is Enter");

    // slowly to the right for a second: whole pixels a frame, and none is lost
    let mut slow = Pad::idle();
    slow.rx = 0.2;
    let mut sum = 0;
    let mut most = 0;
    for _n in 0..60 {
        let a = k.step(&slow, 0, &GAME, 900.0, DT);
        sum += a.dx;
        most = a.dx.max(most);
    }
    c.line((sum - 36).abs() <= 1 && most <= 1, "pad: slow looking adds up over the frames");
}

fn on_foot(c: &mut Check) {
    let mut g = new_game();
    let mut h = Hands::new();
    play(&mut g, &mut h, &Pad::idle());
    let (x, y) = (g.ch.x, g.ch.y);
    let mut keys = 0;
    for _n in 0..30 {
        keys |= play(&mut g, &mut h, &stick(0.8, 0.6)).keys;
    }
    let walked = ((g.ch.x - x) * (g.ch.x - x) + (g.ch.y - y) * (g.ch.y - y)).sqrt();
    c.line(walked > 20.0 && keys & KEY_D != 0, "pad: the stick walks, and sideways it steps like D");

    // L3 tapped while walking: runs until the stick is let go
    let mut p = stick(0.0, 1.0);
    p.buttons = PAD_L3;
    play(&mut g, &mut h, &p);
    let mut on = 0;
    for _n in 0..20 {
        on = play(&mut g, &mut h, &stick(0.0, 1.0)).keys & KEY_THRUST;
    }
    let running = survival(&g).player.sprinting;
    play(&mut g, &mut h, &Pad::idle());
    let after = play(&mut g, &mut h, &stick(0.0, 1.0)).keys & KEY_THRUST;
    c.line(on != 0 && running && after == 0, "pad: a tap on the left stick runs until it is let go");

    let yaw = g.boom.yaw;
    let mut right = Pad::idle();
    right.rx = 1.0;
    for _n in 0..15 {
        play(&mut g, &mut h, &right);
    }
    let turned = yaw - g.boom.yaw;
    c.line(turned > 0.7 && turned < 0.9, "pad: the right stick turns the view, 3.2 a second");
    right.lt = 1.0;
    play(&mut g, &mut h, &right);
    play(&mut g, &mut h, &right);
    let yaw = g.boom.yaw;
    let a = play(&mut g, &mut h, &right);
    let aimed = (yaw - g.boom.yaw) * 60.0;
    c.line(a.buttons == BUTTON_RIGHT && survival(&g).player.aiming && aimed > 1.0 && aimed < 1.8, "pad: the left trigger aims, and the view turns slower");
    right.rt = 1.0;
    c.line(play(&mut g, &mut h, &right).buttons == BUTTON_LEFT | BUTTON_RIGHT, "pad: the right trigger attacks");
    play(&mut g, &mut h, &Pad::idle());

    let once = play(&mut g, &mut h, &held(PAD_RB)).wheel;
    let still = play(&mut g, &mut h, &held(PAD_RB)).wheel;
    play(&mut g, &mut h, &Pad::idle());
    c.line(once == 1 && still == 0, "pad: a shoulder button is one notch of the wheel a press");
    let a = play(&mut g, &mut h, &held(PAD_UP));
    let b = play(&mut g, &mut h, &held(PAD_SOUTH));
    c.line(a.keys == KEY_1 && b.keys == KEY_E, "pad: the cross is the hotbar, A is use");
    let a = play(&mut g, &mut h, &held(PAD_EAST));
    let sneaks = survival(&g).sneaking;
    play(&mut g, &mut h, &Pad::idle());
    play(&mut g, &mut h, &held(PAD_EAST));
    c.line(a.keys == KEY_C && sneaks && !survival(&g).sneaking, "pad: B sneaks, on and off");
    play(&mut g, &mut h, &Pad::idle());
    let ground = g.ch.z;
    let a = play(&mut g, &mut h, &held(PAD_R3));
    let mut up = 0.0f64;
    for _n in 0..90 {
        play(&mut g, &mut h, &Pad::idle());
        up = up.max(g.ch.z - ground);
    }
    c.line(a.keys == KEY_FIRE && up > 10.0 && (g.ch.z - ground).abs() < 1.0, "pad: the right stick, pressed, jumps");

    // with arms: B held half a second lies down, tapped it sneaks still (on letting go)
    g.arms_on = true;
    play(&mut g, &mut h, &Pad::idle());
    let mut when = 0;
    for n in 0..60 {
        play(&mut g, &mut h, &held(PAD_EAST));
        if when == 0 && survival(&g).lying {
            when = n + 1;
        }
    }
    play(&mut g, &mut h, &Pad::idle());
    let lay = survival(&g).lying && !survival(&g).sneaking;
    play(&mut g, &mut h, &held(PAD_EAST));
    play(&mut g, &mut h, &Pad::idle());
    let crouches = !survival(&g).lying && survival(&g).sneaking;
    for _n in 0..90 {
        play(&mut g, &mut h, &Pad::idle());
    }
    play(&mut g, &mut h, &held(PAD_EAST));
    let early = survival(&g).sneaking;
    play(&mut g, &mut h, &Pad::idle());
    c.line(when >= 29 && when <= 32 && lay && crouches && early && !survival(&g).sneaking, "pad: with arms B held lies down, and tapped it gets up to a crouch and sneaks on letting go");
    g.arms_on = false;
    play(&mut g, &mut h, &Pad::idle());

    // the bag: Back opens it, held on it does not shut again, the stick marks a pocket, B shuts it and does not sneak
    play(&mut g, &mut h, &held(PAD_BACK));
    let mut open = survival(&g).bag_open;
    for _n in 0..10 {
        let a = play(&mut g, &mut h, &held(PAD_BACK));
        open = open && survival(&g).bag_open && a.keys == 0;
    }
    play(&mut g, &mut h, &Pad::idle());
    let (x, y) = (g.ch.x, g.ch.y);
    let a = play(&mut g, &mut h, &stick(1.0, 0.0));
    let b = play(&mut g, &mut h, &held(PAD_SOUTH));
    let d = play(&mut g, &mut h, &held(PAD_WEST));
    let e = play(&mut g, &mut h, &held(PAD_RB));
    let stood = g.ch.x == x && g.ch.y == y;
    c.line(open && a.keys == KEY_RIGHT && b.keys == KEY_RESTART && d.keys == KEY_E && e.keys == KEY_BRAKE && stood, "pad: Back opens the bag, and there the stick and the buttons are the window's");
    let a = play(&mut g, &mut h, &held(PAD_EAST));
    let b = play(&mut g, &mut h, &held(PAD_EAST));
    c.line(a.keys == KEY_I && !survival(&g).ui_open() && b.keys == 0 && !survival(&g).sneaking, "pad: B shuts the bag, and held on it does not sneak");
    play(&mut g, &mut h, &Pad::idle());

    let a = play(&mut g, &mut h, &held(PAD_START)).keys;
    play(&mut g, &mut h, &Pad::idle());
    survival_mut(&mut g).needs.health = 0.0;
    play(&mut g, &mut h, &Pad::idle());
    let dead = survival(&g).dead;
    play(&mut g, &mut h, &held(PAD_SOUTH));
    c.line(a == KEY_ESCAPE && dead && !survival(&g).dead, "pad: Start is Escape (the menu), and A begins again after death");

    // the menu: the button that opened it is dead until let go, B leaves it, and in the launcher B quits nothing
    let a = h.step(&held(PAD_START), &g, DT).keys;
    let b = h.menu(&held(PAD_START), false, DT).keys;
    h.menu(&Pad::idle(), false, DT);
    let d = h.menu(&held(PAD_SOUTH), false, DT).keys;
    let e = h.menu(&held(PAD_EAST), false, DT).keys;
    let f = h.menu(&held(PAD_EAST), true, DT).keys;
    c.line(a == KEY_ESCAPE && b == 0 && d == KEY_RESTART && e == KEY_ESCAPE && f == 0, "pad: the menu's keys");
}

// In a round LB and RB lean while one aims (peek.rs); through a scope they magnify still.
fn in_a_round(c: &mut Check) {
    let mut g = Game::with_options(4, true, true, false);
    g.mode = ROYALE;
    g.sights_on = true;
    g.enable_survival();
    survival_mut(&mut g).director.on = false;
    let mut h = Hands::new();
    play(&mut g, &mut h, &Pad::idle());
    crate::sights::arm(&mut g, weapon::RIFLE);
    play(&mut g, &mut h, &Pad::idle());
    let quiet = play(&mut g, &mut h, &held(PAD_RB)).wheel;
    crate::sights::arm(&mut g, weapon::RIFLE);
    let aiming = |b: u32| {
        let mut p = held(b);
        p.lt = 1.0;
        p
    };
    for _n in 0..15 {
        play(&mut g, &mut h, &aiming(0));
    }
    let mut a = Added { keys: 0, buttons: 0, dx: 0, dy: 0, wheel: 0 };
    let mut most = [0.0f32; 2];
    for (k, b) in [PAD_LB, PAD_RB].iter().enumerate() {
        for _n in 0..30 {
            let now = play(&mut g, &mut h, &aiming(*b));
            a.keys |= now.keys;
            a.wheel += now.wheel;
        }
        most[k] = g.ch.peek.out;
        for _n in 0..30 {
            play(&mut g, &mut h, &aiming(0));
        }
    }
    let shoulder = !survival(&g).sights.up && survival(&g).player.aiming;
    let rests = play(&mut g, &mut h, &aiming(PAD_SOUTH)).keys;
    c.line(shoulder, "pad: in a round the trigger held goes on aiming over the shoulder");
    c.line(quiet == 1 && a.keys == KEY_Q | KEY_E && a.wheel == 0 && most == [-1.0, 1.0] && rests & KEY_E == 0 && g.ch.peek.out == 0.0, "pad: in a round LB and RB lean while one aims, and A rests; not aiming they change the weapon");
    for _n in 0..20 {
        play(&mut g, &mut h, &aiming(PAD_RB));
    }
    let mut late = 0;
    for _n in 0..30 {
        late += play(&mut g, &mut h, &held(PAD_RB)).wheel;
    }
    play(&mut g, &mut h, &Pad::idle());
    c.line(late == 0 && survival(&g).weapon() == weapon::RIFLE, "pad: RB held on when the trigger is let go does not change the weapon");
    for _n in 0..30 {
        play(&mut g, &mut h, &Pad::idle());
    }
    play(&mut g, &mut h, &aiming(0));
    play(&mut g, &mut h, &aiming(0));
    for _n in 0..30 {
        play(&mut g, &mut h, &Pad::idle());
    }
    let scoped = survival(&g).sights.scoped();
    let zoom = survival(&g).sights.zoom;
    let on = play(&mut g, &mut h, &held(PAD_RB));
    c.line(scoped && on.wheel == 1 && on.keys == 0 && survival(&g).sights.zoom == zoom + 1, "pad: and through a scope RB magnifies still");
}

fn in_car(c: &mut Check) {
    let mut g = new_game();
    if g.cars.is_none() {
        g.enable_cars();
    }
    let mut h = Hands::new();
    for _n in 0..5 {
        play(&mut g, &mut h, &Pad::idle());
    }
    let there = g.teleport_car();
    play(&mut g, &mut h, &Pad::idle());
    let mut stays = true;
    for n in 0..30 {
        let a = play(&mut g, &mut h, &held(PAD_NORTH));
        stays = stays && g.driving() && (n == 0 || a.keys & KEY_F == 0);
    }
    c.line(there && stays, "pad: Y gets into a car, and held on it does not get out");
    let mut gas = Pad::idle();
    gas.rt = 1.0;
    let mut fast: f64 = 0.0;
    for _n in 0..60 {
        play(&mut g, &mut h, &gas);
        if let Some(cars) = &g.cars {
            if let Some(d) = cars.driven {
                fast = fast.max(d.state.speed);
            }
        }
    }
    c.line(fast > 20.0, "pad: the right trigger drives");
}

fn in_air(c: &mut Check, rotor: bool) {
    let mut g = Game::with_options(4, true, true, false);
    g.world.radius = 2;
    g.mouse_sens = 0.0025; // the window's
    let mut h = Hands::new();
    let there = g.select_aircraft(rotor);
    play(&mut g, &mut h, &Pad::idle());
    play(&mut g, &mut h, &held(PAD_NORTH));
    c.line(there && g.aboard() && g.in_helicopter() == rotor, "pad: Y boards it");
    let at = |g: &Game| -> (f32, f32) {
        match &g.flight {
            Some(f) => (f.stick.x, f.stick.y),
            None => (9.0, 9.0),
        }
    };
    let what = if rotor { "helicopter" } else { "plane" };
    let a = play(&mut g, &mut h, &held(PAD_UP));
    c.line(a.keys == KEY_1, &format!("pad: the cross is the hotbar in the {}", what));
    let mut good = true;
    for n in 0..40 {
        // round the edge, and at half way a quarter of the reach
        let t = (n as f32) * 0.3;
        let far = if n % 2 == 0 { 1.0 } else { 0.5 };
        let (x, y) = (fang::math::cos(t) * far, fang::math::sin(t) * far);
        play(&mut g, &mut h, &stick(x, y));
        let s = at(&g);
        good = good && (s.0 - x * far * 0.8).abs() < 0.02 && (s.1 + y * far * 0.8).abs() < 0.02;
    }
    c.line(good, &format!("pad: the {}'s stick is where the pad's is", what));
    play(&mut g, &mut h, &Pad::idle());
    let s = at(&g);
    let a = play(&mut g, &mut h, &Pad::idle());
    c.line(s.0.abs() < 0.02 && s.1.abs() < 0.02 && a.dx == 0 && a.dy == 0, "pad: let go, it goes to the middle and leaves the stick to the mouse");
}

pub fn run(c: &mut Check) {
    plain(c);
    on_foot(c);
    in_a_round(c);
    in_car(c);
    in_air(c, false);
    in_air(c, true);
}
