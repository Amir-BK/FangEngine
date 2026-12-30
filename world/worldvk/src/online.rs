// online - a world shared with others (docs/design/multiplayer.md): who one is and where the server is (Wishes, kept in a file of its own), the line to
// the server (netplay), and the other players on the screen, dressed and with their names over them.

use fang::batch::Batch;
use fang::camera::Camera;
use fang::host::{Input, KEY_E};
use fang::math::{sin, cos, tan, Vec3};
use fangvk::gpu::Gpu;
use fangvk::mesh::{push_batch, Vertex, VERTEX_BYTES};
use netplay::line::Line;
use netplay::probe;
use netplay::{reason, Player, Session, Stage};
use survival::fauna;
use worldlib::character::{Character, PLAYER_HEIGHT};
use worldlib::company::Fellow;
use worldlib::fleet::{BIKE, BOAT, CAR};
use worldlib::boatshown::{self, Aboard};
use worldlib::fleetair;
use worldlib::flightshown;
use worldlib::game::Game;
use worldlib::led::{Led, Wish};
use worldlib::clothes;
use worldlib::people::Outfit;
use worldlib::standin::Blows;
use worldlib::survive_signal;
use worldlib::walker::Seen;
use survival::weapon::FISTS;

use crate::figures::Figures;
use crate::ink::{SOFT, WHITE};
use crate::onlinebag::BagView;
use crate::onlinefleet::{figure_in, FleetView};
use crate::screen;
use crate::survhud_draw::PROMPT;

pub const FILE: &str = "fang-online.txt";
pub const SERVERS_FILE: &str = "fang-servers.txt"; // beside it: an address a line, # for a comment
pub const SERVERS_MOST: usize = 8;
const HOME: &str = "ws://127.0.0.1:3020/"; // a server on this machine (tools/server.cmd starts one)
pub const NAME_MOST: usize = 24; // bytes, as the server has them
pub const WORD_MOST: usize = 32;
pub const SERVER_MOST: usize = 120;

const DRAWN: f64 = 14000.0; // game units (420 m): a figure farther off is a pixel or two
const NAMED: f64 = 34000.0; // the server tells of nobody farther than this
const OVER_CANOPY: f64 = 250.0; // game units from a diver's feet to the name over his canopy
const KEPT_FREE: usize = 1 << 20; // of the frame's vertex buffer, for what comes after the figures: one that overflows ends the run
const NOTICE_SECONDS: f32 = 10.0;

// What a server has been told and has given: the word to be let in, and the key, which is the player. They are sent to no other server, whoever
// may ask for them (a page's address can name one).
#[derive(Clone)]
struct Known {
    url: String,
    word: String,
    key: Vec<u8>,
}

#[derive(Clone)]
pub struct Wishes {
    pub name: String,
    pub server: String, // the chosen one
    known: Vec<Known>,
    given: String,       // FANG_SERVER, or nothing
    listed: Vec<String>, // SERVERS_FILE's
    added: Vec<String>,  // the player's own
    pub local: bool,     // a server on this machine has answered, one that nobody has put on the list (menu.rs looks for it)
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::new();
    for b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn bytes_of(hex: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let h = hex.as_bytes();
    for i in 0..h.len() / 2 {
        match u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16) {
            Ok(b) => out.push(b),
            Err(_) => return Vec::new(),
        }
    }
    out
}

// A file beside the settings'.
pub fn beside(settings: &str, file: &str) -> String {
    match settings.rfind(|c: char| c == '/' || c == '\\') {
        Some(i) => format!("{}{}", &settings[..i + 1], file),
        None => file.to_string(),
    }
}

// Where a server on this machine would be. FANG_HOME is another place for it, for the checks.
pub fn home() -> String {
    match std::env::var("FANG_HOME") {
        Ok(v) => v.trim().to_string(),
        Err(_) => HOME.to_string(),
    }
}

fn is_server(url: &str) -> bool {
    url.len() <= SERVER_MOST && probe::is_address(url)
}

impl Wishes {
    pub fn new() -> Wishes {
        Wishes { name: String::new(), server: HOME.to_string(), known: Vec::new(), given: String::new(), listed: Vec::new(), added: Vec::new(), local: false }
    }

    pub fn load(&mut self, settings: &str) {
        if let Ok(text) = std::fs::read_to_string(beside(settings, SERVERS_FILE)) {
            for line in text.lines() {
                let url = line.split('#').next().unwrap_or("").trim();
                if is_server(url) {
                    self.listed.push(url.to_string());
                }
            }
        }
        if let Ok(text) = std::fs::read_to_string(beside(settings, FILE)) {
            for line in text.lines() {
                let (what, value) = match line.find('=') {
                    Some(i) => (&line[..i], &line[i + 1..]),
                    None => continue,
                };
                if what == "name" {
                    self.name = value.to_string();
                } else if what == "server" {
                    self.server = value.to_string();
                } else if what == "added" {
                    self.added.push(value.to_string());
                } else if what == "at" {
                    self.known.push(Known { url: value.to_string(), word: String::new(), key: Vec::new() });
                } else if let Some(k) = self.known.last_mut() {
                    if what == "word" {
                        k.word = value.to_string();
                    } else if what == "key" && value.is_ascii() {
                        k.key = bytes_of(value);
                    }
                }
            }
        }
    }

    // FANG_SERVER, FANG_NAME, FANG_WORD: a browser's page says where its server is
    pub fn from_env(&mut self) {
        if let Ok(v) = std::env::var("FANG_SERVER") {
            self.server = v.trim().to_string();
            self.given = self.server.clone();
        }
        if let Ok(v) = std::env::var("FANG_NAME") {
            self.name = v.trim().to_string();
        }
        if let Ok(v) = std::env::var("FANG_WORD") {
            self.set_word(v.trim());
        }
    }

    pub fn save(&self, settings: &str) -> Result<(), String> {
        if self.name.is_empty() && self.known.is_empty() && self.added.is_empty() && self.server == HOME {
            return Ok(());
        }
        let mut s = format!("# FangEngine: playing with others. Whoever has the key of a server is this player there.\nname={}\n", self.name);
        if std::env::var("FANG_SERVER").is_err() {
            s.push_str(&format!("server={}\n", self.server));
        }
        for url in self.added.iter() {
            s.push_str(&format!("added={}\n", url));
        }
        for k in self.known.iter() {
            s.push_str(&format!("at={}\nword={}\nkey={}\n", k.url, k.word, hex(&k.key)));
        }
        let path = beside(settings, FILE);
        match std::fs::write(&path, s) {
            Ok(()) => Ok(()),
            Err(e) => Err(format!("cannot write {}: {}", path, e)),
        }
    }

    // The list of servers: FANG_SERVER's, the file's, the player's own; and one on this machine if it is there, or if there is no other (a page
    // knows its server).
    pub fn servers(&self) -> Vec<String> {
        let mut list: Vec<String> = Vec::new();
        for url in Some(&self.given).into_iter().chain(self.listed.iter()).chain(self.added.iter()) {
            if !url.is_empty() && list.len() < SERVERS_MOST && !list.contains(url) {
                list.push(url.clone());
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let home = home();
            if (list.is_empty() || self.local && list.len() < SERVERS_MOST) && !list.contains(&home) {
                list.push(home);
            }
        }
        list
    }

    // Puts an address on the list, if it is not there, and says where it is.
    pub fn add(&mut self, url: &str) -> Result<usize, &'static str> {
        if !is_server(url) {
            return Err("Not an address: ws:// or wss://");
        }
        if let Some(i) = self.servers().iter().position(|u| u == url) {
            return Ok(i);
        }
        self.added.push(url.to_string());
        match self.servers().iter().position(|u| u == url) {
            Some(i) => Ok(i),
            None => {
                self.added.pop();
                Err("The list is full")
            }
        }
    }

    // Takes one of the player's own off the list; false for the others.
    pub fn remove(&mut self, url: &str) -> bool {
        if self.given == url || self.listed.iter().any(|u| u == url) || !self.added.iter().any(|u| u == url) {
            return false;
        }
        self.added.retain(|u| u != url);
        true
    }

    fn here(&mut self) -> &mut Known {
        let at = match self.known.iter().position(|k| k.url == self.server) {
            Some(i) => i,
            None => {
                self.known.push(Known { url: self.server.clone(), word: String::new(), key: Vec::new() });
                self.known.len() - 1
            }
        };
        &mut self.known[at]
    }

    pub fn word(&self) -> &str {
        match self.known.iter().find(|k| k.url == self.server) {
            Some(k) => &k.word,
            None => "",
        }
    }

    pub fn set_word(&mut self, word: &str) {
        self.here().word = word.to_string();
    }

    fn player(&mut self) -> Player {
        let name = if self.name.trim().is_empty() { "Survivor".to_string() } else { self.name.trim().to_string() };
        let k = self.here();
        Player { name: name, word: k.word.clone(), key: k.key.clone(), looks: Vec::new() } // (what it wears is the game's to say, before the line opens)
    }
}

// What somebody wears; if it is not said, something that follows from the name, so that everybody sees the same.
fn worn(f: &Fellow) -> Outfit {
    match Outfit::from_bytes(&f.looks) {
        Some(o) => o,
        None => {
            let mut seed: u32 = 2166136261;
            for c in f.name.bytes() {
                seed = (seed ^ (c as u32)).wrapping_mul(16777619);
            }
            Outfit::random(seed)
        }
    }
}

struct Body {
    who: u16,
    ch: Character,
    blows: Blows, // of its fists
    seen: bool, // it is somewhere in this frame
    far: f64,   // game units from the eye
    dives: Option<f32>, // he is in the air: how far the canopy is open
    rails: bool,        // he stands at a ferry's rail: named with her, as who sits
}

pub struct Online {
    session: Session,
    line: Line,
    bodies: Vec<Body>,
    since: f32, // seconds on the island
    log: f32,   // FANG_ONLINE_LOG=n: how things stand, n times a second, for the checks
    logged: f32, // seconds since it was
    bag: BagView,
    notice: Option<(String, f32)>, // what the server's keeper said last, and for how many more seconds it is shown
    fleet: FleetView,
    keys: u64,
    fauna_verts: Vec<Vertex>,
}

impl Online {
    pub fn new(wishes: &mut Wishes, stamp: u32) -> Online {
        let log = match std::env::var("FANG_ONLINE_LOG") {
            Ok(v) => v.trim().parse::<f32>().unwrap_or(0.0),
            Err(_) => 0.0,
        };
        Online { session: Session::new(wishes.player(), stamp), line: Line::new(&wishes.server), bodies: Vec::new(), since: 0.0, log: log, logged: 0.0, bag: BagView::new(), notice: None, fleet: FleetView::new(), keys: 0, fauna_verts: Vec::new() }
    }

    // A picture's made-up company (skyscene.rs), with no server: somebody of this name is there, under this number; the first is oneself.
    pub fn pretend(&mut self, who: u16, name: &str) {
        if self.session.stage != Stage::Here {
            self.session.stage = Stage::Here;
            self.session.who = who;
        } else {
            self.session.company.came(who, name.to_string(), Vec::new());
        }
    }

    // ... or they stand there on foot, dressed like this.
    pub fn pretend_stand(&mut self, step: u32, dt: f32, list: &[(u16, &str, Vec<u8>, Seen)]) {
        let c = &mut self.session.company;
        c.report(step);
        for (who, name, looks, seen) in list {
            c.came(*who, name.to_string(), looks.clone());
            c.seen(step, *who, *seen);
        }
        c.advance(dt);
    }

    // FANG_ONLINE_LOG's line of the vehicles, for the checks of a client with no server.
    pub fn wheels_line(&self, game: &Game) -> Option<String> {
        self.fleet.log(game)
    }

    // What the figures that the last `draw` had to draw are made of, for its counts.
    pub fn figure_vertices(&self) -> usize {
        self.bodies.iter().filter(|b| b.seen && b.far <= DRAWN).map(|b| b.ch.dressed().map_or(0, |m| m.indices.len())).sum()
    }

    // What is heard once since the last frame, for whoever plays it.
    pub fn heard(&mut self, game: &mut Game) -> Vec<netplay::Heard> {
        let mut list = std::mem::take(&mut self.session.heard);
        if let Some(led) = game.led.as_mut() {
            for c in led.splinters.cracks.drain(..) {
                list.push(netplay::Heard { what: netplay::CRACK, loud: c.stuff, at: c.at });
            }
        }
        list
    }

    // Before the game's update: what the server says. `dt`: seconds since the last frame, also with the menu open.
    pub fn hear(&mut self, game: &mut Game, wishes: &mut Wishes, save: Option<&str>, dt: f32) {
        // (what was chosen goes out; what the others see of it, and what one sees of oneself, is as what one wears has it)
        self.session.wear(&game.ch.chosen.to_bytes());
        // one's own canopy has one's own colours, as the others see it
        game.chute_hue = flightshown::hue_for(self.session.who);
        if let Some(led) = game.led.as_mut() {
            self.line.hear(&mut self.session, led, &mut game.world, &mut game.ch, dt);
            if led.told {
                let worn = clothes::worn(&led.bag.list, &game.ch.chosen);
                game.ch.wear(worn);
            }
        }
        for text in self.session.notices.drain(..) {
            if self.log > 0.0 {
                eprintln!("worldvk: online: notice {}", text);
            }
            self.notice = Some((text, NOTICE_SECONDS));
        }
        if let Some((_, left)) = self.notice.as_mut() {
            *left -= dt;
            if *left <= 0.0 {
                self.notice = None;
            }
        }
        if self.session.new_key {
            self.session.new_key = false;
            wishes.here().key = self.session.player.key.clone();
            if let Some(p) = save {
                if let Err(e) = wishes.save(p) {
                    eprintln!("worldvk: online: {}", e);
                }
            }
        }
    }

    fn carcass_target(&self, game: &Game) -> Option<(u32, u8)> {
        let fx = -(sin(game.boom.yaw) as f64);
        let fy = -(cos(game.boom.yaw) as f64);
        self.session.flock.carcass_near(game.ch.x, game.ch.y, game.ch.z, fx, fy)
    }

    // The frame's keys and mouse: the bag's window has them while it is open. What is left is for the figure.
    pub fn input(&mut self, game: &mut Game, input: &Input, width: i32, height: i32) -> Input {
        let pressed = input.keys & !self.keys;
        self.keys = input.keys;
        if pressed & KEY_E != 0 {
            if let Some(led) = game.led.as_mut() {
                if !led.bag_open && led.placed && led.door.is_none() && led.target.is_none() {
                    let fx = -(sin(game.boom.yaw) as f64);
                    let fy = -(cos(game.boom.yaw) as f64);
                    if let Some((id, _)) = self.session.flock.carcass_near(game.ch.x, game.ch.y, game.ch.z, fx, fy) {
                        led.wishes.push(Wish::Dress { id: id });
                    }
                }
            }
        }
        match game.led.as_mut() {
            Some(led) => self.bag.input(led, &game.world, &game.ch, input, width, height),
            None => *input,
        }
    }

    // After it: what the player does goes out, and the others go on.
    pub fn say(&mut self, game: &mut Game, dt: f32) {
        if let Some(led) = game.led.as_mut() {
            self.line.say(&mut self.session, led);
        }
        // the server's zombies, as they are now (the throng has gone on in the line's `say`)
        if let Some(mob) = game.mob.as_mut() {
            mob.follow(&self.session.throng, dt, &game.onslaught, (game.ch.x, game.ch.y), &game.cam);
        }
        let mut swings: Vec<[f64; 3]> = Vec::new();
        if let Some(led) = game.led.as_mut() {
            if led.blows.fresh {
                led.blows.fresh = false;
                swings.push([game.ch.x, game.ch.y, game.ch.z]);
            }
        }
        self.write_log(game, dt);
        self.show_others(game, dt, swings);
    }

    // The others' figures as they are now: walking, seated, falling.
    pub fn show_others(&mut self, game: &mut Game, dt: f32, mut swings: Vec<[f64; 3]>) {
        self.since = if self.session.stage == Stage::Here { self.since + dt } else { 0.0 };
        let company = &mut self.session.company;
        self.bodies.retain(|b| company.list.iter().any(|f| f.who == b.who));
        for i in 0..company.list.len() {
            let who = company.list[i].who;
            let shown = company.shown(i, dt);
            let at = match self.bodies.iter().position(|b| b.who == who) {
                Some(k) => k,
                None => {
                    let mut ch = Character::new();
                    ch.set_rich(true);
                    ch.motion.begin_at((who % 97) as f32 * 1.37);
                    self.bodies.push(Body { who: who, ch: ch, blows: Blows::new(), seen: false, far: 0.0, dives: None, rails: false });
                    self.bodies.len() - 1
                }
            };
            let b = &mut self.bodies[at];
            b.rails = false;
            let wears = worn(&company.list[i]);
            if b.ch.outfit != wears {
                b.ch.set_outfit(wears);
                if self.log > 0.0 {
                    eprintln!("worldvk: online: {} wears {}", company.list[i].name, wears.summary());
                }
            }
            // Who has jumped falls or hangs under his canopy, and is not on foot either.
            let falls = game.led.as_ref().and_then(|l| l.convoy.falling.iter().find(|f| f.who == who).copied());
            if let Some(d) = falls {
                let (dx, dy) = (d.x - game.cam.x, d.y - game.cam.y);
                b.far = (dx * dx + dy * dy).sqrt();
                flightshown::pose_diver(&game.world, &mut b.ch, &d, game.seconds as f32 + who as f32 * 0.7, dt);
                b.seen = true;
                b.dives = Some(d.open);
                continue;
            }
            if b.dives.is_some() {
                b.dives = None;
                let (x, y, yaw) = (b.ch.x, b.ch.y, b.ch.yaw);
                flightshown::diver_down(&mut b.ch, x, y, yaw);
            }
            // Who sits in a vehicle is not on foot: a cyclist rides his bicycle, and who is in a car sits on its seats, behind the glass,
            // as who is in an aircraft does.
            let seated = game.led.as_ref().and_then(|l| l.convoy.seat_of(who).and_then(|(id, place)| l.convoy.stand(id).map(|s| (id, place, s.home.kind))));
            if let Some((id, place, _)) = seated.filter(|s| s.2 == BOAT) {
                b.seen = false;
                if b.ch.riding() {
                    b.ch.place(b.ch.x, b.ch.y, b.ch.yaw);
                }
                if let Some(a) = game.boats.as_ref().and_then(|boats| boats.find(&game.world, id, game.seconds)) {
                    let (dx, dy) = (a.x - game.cam.x, a.y - game.cam.y);
                    b.far = (dx * dx + dy * dy).sqrt();
                    b.seen = true;
                    match boatshown::aboard(&a, place) {
                        Aboard::Sits(s) => {
                            b.ch.sit(s, dt);
                            (b.ch.x, b.ch.y, b.ch.z) = (a.x, a.y, a.pose.z);
                        }
                        Aboard::Stands(at, yaw) => {
                            if b.ch.seated() {
                                b.ch.place(at[0], at[1], yaw);
                            }
                            (b.ch.x, b.ch.y, b.ch.z) = (at[0], at[1], at[2]);
                            b.ch.yaw = yaw;
                            b.rails = true;
                            if b.far < DRAWN {
                                b.ch.animate(dt);
                            }
                        }
                    }
                }
                continue;
            }
            if let Some((id, place, kind)) = seated.filter(|s| s.2 == CAR || s.2 == BIKE || fleetair::is_aircraft(s.2)) {
                b.seen = false;
                if (kind == BIKE && b.ch.seated()) || (kind != BIKE && b.ch.riding()) {
                    b.ch.place(b.ch.x, b.ch.y, b.ch.yaw); // from the one into the other
                }
                if kind != BIKE {
                    if let Some((s, at)) = figure_in(game, id, place) {
                        let (dx, dy) = (at[0] - game.cam.x, at[1] - game.cam.y);
                        b.far = (dx * dx + dy * dy).sqrt();
                        b.ch.sit(s, dt);
                        b.ch.x = at[0];
                        b.ch.y = at[1];
                        b.ch.z = at[2];
                        b.seen = true;
                    }
                } else {
                    let rolls = game.led.as_ref().and_then(|l| l.convoy.rolling.iter().find(|v| v.id == id));
                    if let Some(p) = rolls.and_then(|v| game.bikes.as_ref().and_then(|bikes| bikes.other_pedals(v))) {
                        let (dx, dy) = (p.x - game.cam.x, p.y - game.cam.y);
                        b.far = (dx * dx + dy * dy).sqrt();
                        b.ch.ride(p, dt);
                        b.seen = true;
                    }
                }
                continue;
            }
            b.seen = shown.is_some();
            if let Some(s) = shown {
                if b.ch.riding() || b.ch.seated() {
                    b.ch.place(s.at[0], s.at[1], s.yaw); // it has got off, or out
                }
                let (dx, dy) = (s.at[0] - game.cam.x, s.at[1] - game.cam.y);
                b.far = (dx * dx + dy * dy).sqrt();
                b.ch.show_as(&s, &game.world);
                b.blows.age(dt);
                b.blows.told(s.state);
                if b.blows.fresh {
                    b.blows.fresh = false;
                    swings.push(s.at);
                    if self.log > 0.0 {
                        eprintln!("worldvk: online: {} strikes", company.list[i].name);
                    }
                }
                b.ch.motion.arms_at(FISTS, b.blows.swung, b.blows.swings, 10.0);
                if b.far < DRAWN {
                    b.ch.animate(dt);
                    b.ch.float(&game.world, game.seconds, dt);
                    b.ch.settle(&game.world, dt);
                }
            }
        }
        if let Some(mob) = game.mob.as_mut() {
            mob.swings = swings;
        }
        self.bodies.sort_by(|a, b| a.far.partial_cmp(&b.far).unwrap_or(std::cmp::Ordering::Equal));
    }

    fn write_log(&mut self, game: &Game, dt: f32) {
        self.logged += dt;
        if self.log <= 0.0 || self.logged * self.log < 1.0 {
            return;
        }
        let led = match &game.led {
            Some(l) => l,
            None => return,
        };
        self.logged = 0.0;
        let p = led.shown().at;
        let mut others = String::new();
        for b in self.bodies.iter() {
            if b.seen && b.dives.is_none() && !b.ch.seated() && !b.rails {
                others.push_str(&format!(" {}:{:.0},{:.0},{:.0}", b.who, b.ch.x, b.ch.y, b.ch.z));
            }
        }
        // (what E would do with a thing or a front, one word; the bag, place.x.y:item x count for each thing; and how many things lie on the ground)
        let hand = if led.door.is_some() { "none".to_string() } else { would(led).map_or("none".to_string(), |w| w.replace(' ', "_")) };
        let bag: Vec<String> = led.bag.list.iter().map(|e| format!("{}.{}.{}:{}x{}", e.place, e.x, e.y, e.item, e.count)).collect();
        let bag = if bag.is_empty() { "empty".to_string() } else { bag.join(",") };
        let stage = match self.session.stage {
            Stage::Away => "away",
            Stage::Greeted => "greeted",
            Stage::Welcome => "welcome",
            Stage::Here => "here",
            Stage::Refused(_) => "refused",
        };
        // (how many zombies are drawn, and the nearest three)
        let zombies = game.mob.as_ref().map_or(String::new(), |m| m.words(p[0], p[1]));
        eprintln!("worldvk: online: {} who {} at {:.0},{:.0},{:.0} facing {:.3} {} corrected {} waiting {} door {} hand {} bag {} others{}{} ground {} {}", stage, self.session.who, p[0], p[1], p[2], game.boom.yaw, if game.world.indoors(p[0], p[1], p[2] + 1.0) { "indoors" } else { "outdoors" }, led.corrected, led.waiting(), match led.door { Some((_, true)) => "open", Some(_) => "shut", None => "none" }, hand, bag, others, zombies, led.shelves.lying.len(), self.line.trouble);
        if let (Some(k), Some(at)) = (&game.skies, led.server_time) {
            eprintln!("worldvk: shared weather: {} rain {:.2} wet {:.2} at {:.2} server {:.2}", k.word(), k.rain, k.wet, k.time, at);
        }
        if let Some(wheels) = self.fleet.log(game) {
            eprintln!("worldvk: online: wheels {}", wheels);
        }
    }

    // The others' vehicles, then their figures, the nearest first, as far as there is room for them. `lamps`: how far the day's lamps
    // are on (Daylight::lamps_on).
    pub fn draw(&mut self, gpu: &mut Gpu, game: &Game, camera: &Camera, lamps: f32, figures: &mut Figures, scratch: &mut Vec<Vec3>) {
        self.fleet.draw(gpu, game, camera, lamps, scratch);
        let mut batch = Batch::new();
        self.session.flock.draw(game.ox, game.oy, &mut batch);
        if batch.triangle_count() > 0 {
            self.fauna_verts.clear();
            push_batch(&batch, &mut self.fauna_verts);
            gpu.draw_dynamic(&self.fauna_verts);
        }
        for b in self.bodies.iter_mut() {
            let size = match b.ch.dressed() {
                Some(m) => m.indices.len() * VERTEX_BYTES,
                None => 0,
            };
            if !b.seen || b.far > DRAWN || size + KEPT_FREE > gpu.dynamic_free() {
                continue;
            }
            let at = place(game, b.ch.x, b.ch.y, b.ch.z);
            if (at - camera.position).dot(camera.forward()) < -1.5 {
                continue;
            }
            let model = b.ch.pose(game.ox, game.oy);
            figures.player(gpu, &b.ch, &model, scratch);
        }
    }

    // Their names, and how things stand with the server.
    pub fn hud(&self, gpu: &mut Gpu, game: &Game, camera: &Camera, map_open: bool) {
        let (w, h) = (gpu.width(), gpu.height());
        let u = ((h as f32) / 720.0).max(0.7);
        let small = screen::size(12.0 * u);
        // the radio tower's switch is the server's to work, and it cannot yet
        if let Some(at) = survive_signal::station(&game.world) {
            if !map_open && survive_signal::switch_in_reach(&game.world, &at, game.ch.x, game.ch.y, game.ch.z) {
                let text = "The switch does nothing online yet";
                gpu.hud_words((w - gpu.hud_words_width(small, text)) / 2, h - (122.0 * u) as i32, small, WHITE, 0.9, text);
            }
        }
        if !map_open {
            self.fleet.names(gpu, game, camera, &self.session.company.list, self.session.who, small);
            let (forward, right, up) = (camera.forward(), camera.right(), camera.up());
            let focal = 0.5 * (h as f32) / tan(0.5 * camera.fov_y);
            for b in self.bodies.iter() {
                if !b.seen || b.far > NAMED || b.ch.seated() || b.rails {
                    // (who sits in a car is named in the car's line)
                    continue;
                }
                // (over the canopy of one who hangs under it)
                let over = if b.dives.map_or(false, |open| open > 0.3) { OVER_CANOPY } else { (PLAYER_HEIGHT as f64) * 1.2 };
                let v = place(game, b.ch.x, b.ch.y, b.ch.z + over) - camera.position;
                let d = v.dot(forward);
                if d < 0.3 {
                    continue;
                }
                let name = match self.session.company.list.iter().find(|f| f.who == b.who) {
                    Some(f) => &f.name,
                    None => continue,
                };
                let text = if b.far > 1500.0 { format!("{}  {} m", name, (b.far * 0.03) as i32) } else { name.clone() };
                let x = 0.5 * (w as f32) + v.dot(right) / d * focal - 0.5 * (gpu.hud_words_width(small, &text) as f32);
                let y = 0.5 * (h as f32) - v.dot(up) / d * focal - 7.0 * (small as f32);
                if x > -200.0 && x < w as f32 && y > 0.0 && y < h as f32 {
                    gpu.hud_words(x as i32, y as i32, small, WHITE, if b.far > 1500.0 { 0.6 } else { 0.9 }, &text);
                }
            }
        }
        if let Some((text, left)) = &self.notice {
            screen::banner(gpu, 0.2 * (h as f32), 14.0 * u, if *left < 1.0 { SOFT } else { WHITE }, text);
        }
        let middle = 0.5 * (h as f32) - 40.0 * u;
        let (large, less) = match self.session.stage {
            Stage::Here => {
                let n = self.session.company.list.len();
                let text = if n == 0 { "Nobody else is here".to_string() } else { format!("{} here with you", n) };
                // (the inventory window takes the screen, and E is its own)
                let window = game.led.as_ref().map_or(false, |l| l.bag_open);
                if !window {
                    gpu.hud_words((24.0 * u) as i32, (18.0 * u) as i32, small, SOFT, 0.9, &text);
                }
                let led = match game.led.as_ref().filter(|_| !map_open) {
                    Some(l) => l,
                    None => return,
                };
                if let Some(text) = would(led).filter(|_| !window) {
                    screen::prompt(gpu, h - (PROMPT * u) as i32, u, "E", &text);
                } else if !window {
                    if let Some((_, kind)) = self.carcass_target(game) {
                        let text = format!("Dress the {}", fauna::def(kind).name);
                        screen::prompt(gpu, h - (PROMPT * u) as i32, u, "E", &text);
                    }
                }
                self.bag.draw(gpu, led);
                return;
            }
            Stage::Refused(why) => (reason(why).to_string(), "Esc opens the menu".to_string()),
            Stage::Welcome => ("Looking for a place to arrive".to_string(), String::new()),
            _ if self.line.tries > 1 => ("There is no line to the server. Trying again".to_string(), self.line.trouble.clone()),
            _ => ("Asking the server to let you in".to_string(), String::new()),
        };
        screen::banner(gpu, middle, 21.0 * u, WHITE, &large);
        screen::banner(gpu, middle + 30.0 * u, 14.0 * u, SOFT, &less);
    }
}

// What E would do, in words.
fn would(led: &Led) -> Option<String> {
    if let Some((_, open)) = led.door {
        return Some(if open { "Close door" } else { "Open door" }.to_string());
    }
    let t = led.target?;
    if led.shelves.is_thing(&t) && !led.bag.takes(t.thing) {
        return Some("The bag is full".to_string());
    }
    led.shelves.words(&t)
}

fn place(game: &Game, x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(((x - game.ox) * 0.01) as f32, (z * 0.01) as f32, ((y - game.oy) * 0.01) as f32)
}
