// menu - Vulkan launcher and in-game pause/settings menu for worldvk.
// A dark column on the left holds what there is to choose: in the launcher the ways to play, in a game to go on, and the pages of settings, whose rows stand
// in a second column beside it. The chosen row is turned round, dark on white (ink.rs). By keyboard (arrows, Tab for the other column, Enter, Esc) and
// mouse (click, a slider drags). One Layout for where a click is and what is drawn; with and without the look.

use fang::color::Color;
use fang::host::{BUTTON_LEFT, KEY_DOWN, KEY_ESCAPE, KEY_FIRE, KEY_LEFT, KEY_RESTART, KEY_RIGHT, KEY_TAB, KEY_UP};
use fangvk::gpu::Gpu;
use fangvk::typing;
use netplay::probe::{Found, Probe, Sign};
use survival::mode;
use worldlib::people::{self, Outfit};

use crate::ink::{self, DIM, GREY, PLATE, RED, SOFT, WHITE};
use crate::invpics::Portrait;
use crate::online::{self, NAME_MOST, SERVER_MOST, WORD_MOST};
use crate::settings::{GameMode, Settings, TIME_PRESETS};

#[derive(Clone, Copy, PartialEq)]
pub enum MenuKind {
    Launcher,
    Pause,
}

#[derive(Clone, Copy, PartialEq)]
pub enum MenuAction {
    None,
    Resume,
    Launch,
    ReturnToLauncher,
    Quit,
    SettingsChanged,
}

#[derive(Clone, Copy, PartialEq)]
enum RowId {
    ModeAt(u8), // a way to play, by its place in WAYS
    Page(u8),   // a page of settings, by its place in PAGES
    Resolution,
    Fullscreen,
    VSync,
    Msaa,
    Scale,
    Sound,
    Volume,
    Sensitivity,
    ViewDistance,
    Clouds,
    Ao,
    Bloom,
    Grade,
    TimePreset,
    Ballistics,
    Blueprints,
    Markers,
    Dash,
    DebugHud,
    BtnResume,
    BtnSettings,
    BtnBack, // from the launcher's settings
    BtnSave,
    BtnReset,
    BtnCharacter,
    BtnToLauncher,
    BtnQuit,
    CharTop,
    CharTopColor,
    CharPants,
    CharPack,
    CharHat,
    CharHair,
    CharBeard,
    CharHairColor,
    CharEyeColor,
    CharSkin,
    CharBody,
    BtnRandomChar,
    BtnCharBack,
    ServerAt(u8), // a row of the list of servers
    BtnJoin,
    BtnServersBack,
    Name, // these are typed
    Password,
    #[allow(dead_code)] // (not in a browser)
    AddServer,
}

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn has(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

const GROUND: Color = Color { r: 40, g: 44, b: 49 }; // behind the launcher's figure

const WAYS: [GameMode; 11] = [
    GameMode::Survival,
    GameMode::Hardcore,
    GameMode::Royale,
    GameMode::ZombieRoyale,
    GameMode::Online,
    GameMode::Flight,
    GameMode::Airlift,
    GameMode::Sandbox,
    GameMode::Onslaught,
    GameMode::TestMap,
    GameMode::Squad,
];

const PAGES: [&str; 4] = ["Graphics", "Sound and screen", "Game", "Keys"];
const KEYS_PAGE: usize = 3;

const GRAPHICS: [RowId; 12] = [
    RowId::Resolution,
    RowId::Fullscreen,
    RowId::VSync,
    RowId::Msaa,
    RowId::Scale,
    RowId::ViewDistance,
    RowId::Clouds,
    RowId::Ao,
    RowId::Bloom,
    RowId::Grade,
    RowId::BtnSave,
    RowId::BtnReset,
];

const SOUND: [RowId; 8] = [
    RowId::Sound,
    RowId::Volume,
    RowId::Sensitivity,
    RowId::Dash,
    RowId::DebugHud,
    RowId::Markers,
    RowId::BtnSave,
    RowId::BtnReset,
];

const GAME: [RowId; 5] = [
    RowId::TimePreset,
    RowId::Ballistics,
    RowId::Blueprints,
    RowId::BtnSave,
    RowId::BtnReset,
];

// What the page of keys tells, on foot in survival (world/GUIDE.md).
const KEYS: [(&str, &str); 19] = [
    ("W A S D", "Move"),
    ("Shift", "Sprint"),
    ("Space", "Jump, climb over"),
    ("C, Z", "Crouch, lie down"),
    ("Left click", "Attack"),
    ("Right click", "Aim"),
    ("R", "Reload"),
    ("G", "Throw"),
    ("V", "Shove"),
    ("E", "Use, take"),
    ("F", "Get in, get out"),
    ("T, B", "Build, bar a door"),
    ("I", "Bag"),
    ("Q", "Torch"),
    ("Q, E", "Lean, in a round"),
    ("1 to 9", "What is on the bar"),
    ("M", "Map"),
    ("Alt", "Look round"),
    ("F8", "Report a fault"),
];

const CHAR_ROWS: [RowId; 13] = [
    RowId::CharBody,
    RowId::CharTop,
    RowId::CharTopColor,
    RowId::CharPants,
    RowId::CharPack,
    RowId::CharHat,
    RowId::CharHair,
    RowId::CharBeard,
    RowId::CharHairColor,
    RowId::CharEyeColor,
    RowId::CharSkin,
    RowId::BtnRandomChar,
    RowId::BtnCharBack,
];

fn is_button(id: RowId) -> bool {
    match id {
        RowId::ModeAt(_) | RowId::Page(_) | RowId::BtnResume | RowId::BtnSettings | RowId::BtnBack | RowId::BtnSave | RowId::BtnReset | RowId::BtnCharacter | RowId::BtnToLauncher | RowId::BtnQuit | RowId::BtnRandomChar | RowId::BtnCharBack | RowId::BtnJoin | RowId::BtnServersBack => true,
        _ => false,
    }
}

// Does it stand a little below the row before it?
fn apart(kind: MenuKind, id: RowId) -> bool {
    match id {
        RowId::BtnCharacter => kind == MenuKind::Launcher,
        RowId::BtnBack | RowId::BtnToLauncher | RowId::BtnSave | RowId::BtnRandomChar | RowId::Name => true,
        _ => false,
    }
}

fn is_text(id: RowId) -> bool {
    match id {
        RowId::Name | RowId::Password | RowId::AddServer => true,
        _ => false,
    }
}

fn is_server(id: RowId) -> bool {
    match id {
        RowId::ServerAt(_) => true,
        _ => false,
    }
}

fn is_slider(id: RowId) -> bool {
    match id {
        RowId::Volume | RowId::Sensitivity | RowId::ViewDistance => true,
        _ => false,
    }
}

struct Layout {
    w: i32,
    h: i32,
    u: f32,
    text: i32,
    left: usize, // so many of the rows stand in the first column
    plate: i32,  // how far the columns reach
    title_y: i32,
    second: i32, // where the second column's rows begin
    rows: Vec<Rect>,
}

const TOP: f32 = 162.0; // the first row, in a frame 720 high
const STEP: f32 = 34.0; // from one row to the next
const HIGH: f32 = 30.0;
const EDGE: f32 = 32.0; // left of the rows
const FIRST: f32 = 316.0; // the width of the first column's rows,
const SECOND: f32 = 388.0; // of the second's (and of the first's on a page with one column),
const LIST: f32 = 738.0; // and of the servers'

impl Layout {
    // `ids`: the rows, `left` of them in the first column, `wide` each.
    fn new(w: i32, h: i32, kind: MenuKind, ids: &[RowId], left: usize, wide: f32, two: bool) -> Layout {
        // how many steps the longer column takes, and what is under it
        let mut most = 0.0f32;
        let mut at = 0.0f32;
        for (i, id) in ids.iter().enumerate() {
            if i == left {
                at = 0.0;
            }
            at += if i != 0 && i != left && apart(kind, *id) { 1.5 } else { 1.0 };
            most = most.max(at);
        }
        let across = if two { 2.0 * EDGE + FIRST + 18.0 + SECOND } else { wide + 2.0 * EDGE };
        let u = ((h as f32) / 720.0).min((w as f32) / across).max(0.25);
        // (many rows, of servers, stand closer)
        let room = (h as f32 - (TOP + 60.0) * u) / most.max(1.0);
        let step = (STEP * u).min(room);
        let high = (HIGH * u).min(step * 0.94);
        let mut rows = Vec::new();
        let second = ((EDGE + FIRST + 50.0) * u) as i32;
        let mut y = TOP * u;
        for (i, id) in ids.iter().enumerate() {
            if i == left {
                y = TOP * u;
            } else if i != 0 && apart(kind, *id) {
                y += step * 0.5;
            }
            let (x, width) = if i < left { ((EDGE * u) as i32, wide) } else { (second, SECOND) };
            rows.push(Rect { x: x, y: y as i32, w: (width * u) as i32, h: high as i32 });
            y += step;
        }
        let plate = if two { second + ((SECOND + 16.0) * u) as i32 } else { ((wide + 2.0 * EDGE) * u) as i32 };
        Layout { w: w, h: h, u: u, text: crate::screen::size(14.0 * u), left: left, plate: plate, title_y: (58.0 * u) as i32, second: second, rows: rows }
    }

    // The line of a slider in its row.
    fn slider_bar(&self, i: usize) -> Rect {
        let r = self.rows[i];
        let (wide, high) = ((116.0 * self.u) as i32, ((3.0 * self.u) as i32).max(2));
        Rect { x: r.x + r.w - (170.0 * self.u) as i32, y: r.y + (r.h - high) / 2, w: wide.max(10), h: high }
    }

    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        self.rows.iter().position(|r| r.has(x, y))
    }
}

pub struct Menu {
    pub kind: MenuKind,
    pub open: bool,
    page: Option<usize>, // of the settings, shown in the second column
    selected: usize,     // of rows(): the first column's, then the second's
    begun: bool,         // the first frame has been
    settings_page: bool, // the launcher's
    char_page: bool,
    pub told: String, // under the pause menu's title: the day and the hour
    servers_page: bool,
    probes: Vec<(Probe, String)>, // one a server while the page is open, and what was last logged of it
    home: Option<Probe>,          // looks for a server on this machine, as long as the list has none there
    adding: String,               // the address being typed
    entered: Option<RowId>,       // a typed row that Enter has just ended
    portrait: Option<Portrait>, // of who is chosen, in the launcher and while the character page is open
    rand_seed: u32,
    prev_keys: u64,
    prev_buttons: u8,
    prev_cx: i32,
    prev_cy: i32,
    dragging: Option<RowId>,
    writing: Option<RowId>, // a row that is being typed: the keys are letters
    status: String,
    status_ttl: f32,
    status_good: bool,
    log: bool,
    pub max_view: i32,
}

impl Menu {
    pub fn new(kind: MenuKind, max_view: i32) -> Menu {
        let log = match std::env::var("FANG_MENU_LOG") {
            Ok(v) => v.trim() == "1",
            Err(_) => false,
        };
        Menu {
            kind: kind,
            open: kind == MenuKind::Launcher,
            page: None,
            selected: 0,
            begun: false,
            settings_page: false,
            char_page: false,
            told: String::new(),
            servers_page: false,
            probes: Vec::new(),
            home: None,
            adding: String::new(),
            entered: None,
            portrait: None,
            rand_seed: 1337,
            prev_keys: 0,
            prev_buttons: 0,
            prev_cx: -1,
            prev_cy: -1,
            dragging: None,
            writing: None,
            status: String::new(),
            status_ttl: 0.0,
            status_good: true,
            log: log,
            max_view: max_view.max(8).min(64),
        }
    }

    pub fn set_status(&mut self, msg: &str, good: bool) {
        self.status = msg.to_string();
        self.status_ttl = 3.0;
        self.status_good = good;
    }

    pub fn sync_keys(&mut self, keys: u64, buttons: u8) {
        if self.kind == MenuKind::Pause {
            // opened anew: on Resume, with no page beside it
            self.page = None;
            self.char_page = false;
            self.selected = 0;
            self.status_ttl = 0.0;
        }
        self.prev_keys = keys;
        self.prev_buttons = buttons;
        self.dragging = None;
    }

    fn log_msg(&self, msg: &str) {
        if self.log {
            eprintln!("worldvk: menu: {}", msg);
        }
    }

    // The rows of what is shown now, the first column's first; and how many those are.
    fn rows(&self, s: &Settings) -> (Vec<RowId>, usize) {
        if self.char_page {
            return (CHAR_ROWS.to_vec(), CHAR_ROWS.len());
        }
        let mut rows: Vec<RowId> = Vec::new();
        if self.servers_page {
            rows.extend((0..s.online.servers().len()).map(|i| RowId::ServerAt(i as u8)));
            rows.push(RowId::Name);
            rows.push(RowId::Password);
            rows.push(RowId::BtnJoin);
            #[cfg(not(target_arch = "wasm32"))]
            rows.push(RowId::AddServer);
            rows.push(RowId::BtnServersBack);
            let n = rows.len();
            return (rows, n);
        }
        let pages = (0..PAGES.len()).map(|i| RowId::Page(i as u8));
        if self.kind == MenuKind::Pause {
            rows.push(RowId::BtnResume);
            rows.extend(pages);
            rows.extend([RowId::BtnCharacter, RowId::BtnToLauncher, RowId::BtnQuit]);
        } else if self.settings_page {
            rows.extend(pages);
            rows.push(RowId::BtnBack);
        } else {
            rows.extend((0..WAYS.len()).map(|i| RowId::ModeAt(i as u8)));
            rows.extend([RowId::BtnCharacter, RowId::BtnSettings, RowId::BtnQuit]);
        }
        let left = rows.len();
        match self.page {
            Some(0) => rows.extend(GRAPHICS),
            Some(1) => rows.extend(SOUND),
            // (the hour a game begins at is the launcher's)
            Some(2) => rows.extend(GAME.iter().filter(|id| **id != RowId::TimePreset || self.kind == MenuKind::Launcher)),
            _ => {}
        }
        (rows, left)
    }

    fn layout(&self, w: i32, h: i32, s: &Settings) -> Layout {
        let (ids, left) = self.rows(s);
        let wide = if self.servers_page { LIST } else if self.char_page { SECOND } else { FIRST };
        Layout::new(w, h, self.kind, &ids, left, wide, self.page.is_some())
    }

    // Marks the row with this name.
    fn mark(&mut self, id: RowId, s: &Settings) {
        self.selected = self.rows(s).0.iter().position(|r| *r == id).unwrap_or(0);
    }

    fn open_page(&mut self, i: usize) {
        if self.page != Some(i) {
            self.page = Some(i);
            self.log_msg(&format!("page {}", PAGES[i]));
        }
        self.dragging = None;
    }

    // To a list of its own, and back to `at`.
    fn leave(&mut self, at: RowId, s: &Settings) {
        self.char_page = false;
        self.settings_page = false;
        self.servers_page = false;
        self.page = None;
        self.dragging = None;
        self.mark(at, s);
    }

    fn found(&self, url: &str) -> Found {
        match self.probes.iter().find(|p| p.0.url == url) {
            Some(p) => p.0.found.clone(),
            None => Found::Looking,
        }
    }

    // Does the chosen server let people in without a password?
    fn asks_none(&self, s: &Settings) -> bool {
        match self.found(&s.online.server) {
            Found::There(sign) => !sign.asks,
            _ => false,
        }
    }

    // Once a frame while the page of servers is open: a probe for each on the list, and no other.
    fn look(&mut self, dt: f32, s: &mut Settings) {
        self.look_at_home(dt, s);
        let list = s.online.servers();
        self.probes.retain(|p| list.contains(&p.0.url));
        for i in 0..list.len() {
            let at = match self.probes.iter().position(|p| p.0.url == list[i]) {
                Some(k) => k,
                None => {
                    self.probes.push((Probe::new(&list[i]), String::new()));
                    self.probes.len() - 1
                }
            };
            self.probes[at].0.frame(dt);
            // what kind of state it is in; the log has a line when that changes
            let (kind, more) = match &self.probes[at].0.found {
                Found::Looking => continue,
                Found::There(sign) if sign.ours => (format!("there {}", sign.title), format!(" {}/{} {}", sign.players, sign.most, mode_word(sign))),
                Found::There(_) | Found::Other => ("other version".to_string(), String::new()),
                Found::Nobody(why) => ("nobody".to_string(), format!(": {}", why)),
            };
            if self.probes[at].1 != kind {
                self.log_msg(&format!("server {} {}{}", i, kind, more));
                self.probes[at].1 = kind;
            }
        }
    }

    // A server on this machine gets a row when it answers.
    #[cfg(target_arch = "wasm32")]
    fn look_at_home(&mut self, _dt: f32, _s: &mut Settings) {}
    #[cfg(not(target_arch = "wasm32"))]
    fn look_at_home(&mut self, dt: f32, s: &mut Settings) {
        let home = online::home();
        let list = s.online.servers();
        if home.is_empty() || list.contains(&home) {
            self.home = None;
            return;
        }
        let probe = self.home.get_or_insert_with(|| Probe::new(&home));
        probe.frame(dt);
        match probe.found {
            Found::There(_) | Found::Other => {}
            _ => return,
        }
        s.online.local = true;
        if s.online.servers().len() > list.len() {
            if self.selected >= list.len() {
                self.selected += 1; // the rows below move down
            }
            if let Some(p) = self.home.take() {
                self.probes.push((p, String::new()));
            }
            self.log_msg("a server on this machine");
        }
    }

    fn open_servers(&mut self, s: &mut Settings) {
        s.online.local = s.online.server == online::home() && s.online.local;
        let list = s.online.servers();
        if !list.contains(&s.online.server) && !list.is_empty() {
            s.online.server = list[0].clone();
        }
        self.servers_page = true;
        self.selected = list.iter().position(|u| *u == s.online.server).unwrap_or(0);
        self.dragging = None;
        self.status_ttl = 0.0;
        self.log_msg("servers page open");
    }

    fn close_servers(&mut self, s: &Settings) {
        self.servers_page = false;
        self.probes.clear();
        self.home = None;
        self.writing = None;
        self.entered = None;
        self.status_ttl = 0.0;
        let at = WAYS.iter().position(|m| *m == GameMode::Online).unwrap_or(0);
        self.leave(RowId::ModeAt(at as u8), s);
        self.log_msg("servers page closed");
    }

    fn choose(&mut self, i: usize, s: &mut Settings) {
        let list = s.online.servers();
        if i >= list.len() {
            return;
        }
        s.online.server = list[i].clone();
        self.log_msg(&format!("chose server {}", i));
        if let Found::There(sign) = self.found(&list[i]) {
            if sign.ours && sign.asks && s.online.word().is_empty() {
                self.mark(RowId::Password, s);
                self.writing = Some(RowId::Password);
                self.log_msg("typing Password");
            }
        }
    }

    // Into the game, unless the server is known to be no good.
    fn join(&mut self, s: &mut Settings, save_path: Option<&str>) -> MenuAction {
        if s.online.servers().is_empty() {
            self.set_status("There is no server to join", false);
            return MenuAction::None;
        }
        let word = s.online.word().trim().to_string();
        s.online.set_word(&word);
        let why = match self.found(&s.online.server) {
            Found::Looking => None,
            Found::There(sign) if !sign.ours => Some("That server has another version"),
            Found::There(_) => None,
            Found::Other => Some("That server has another version"),
            Found::Nobody(_) => Some("Nobody answers at that server"),
        };
        if let Some(why) = why {
            self.set_status(why, false);
            self.log_msg(&format!("not joined: {}", why));
            return MenuAction::None;
        }
        self.servers_page = false;
        self.probes.clear();
        self.home = None;
        self.launch(s, save_path)
    }

    fn launch(&mut self, s: &mut Settings, save_path: Option<&str>) -> MenuAction {
        if let Some(p) = save_path {
            let _ = s.save(p);
        }
        self.log_msg(&format!("launched {}", s.summary()));
        MenuAction::Launch
    }

    // The player's own servers are kept at once, whether or not a game is started.
    fn keep_servers(&mut self, s: &Settings, save_path: Option<&str>) {
        if let Some(p) = save_path {
            if let Err(e) = s.online.save(p) {
                self.set_status(&e, false);
            }
        }
    }

    fn add_typed(&mut self, s: &mut Settings, save_path: Option<&str>) {
        let url = self.adding.trim().to_string();
        if url.is_empty() {
            return;
        }
        match s.online.add(&url) {
            Ok(i) => {
                self.adding.clear();
                self.selected = i;
                s.online.server = url;
                self.log_msg(&format!("added server {}", i));
                self.keep_servers(s, save_path);
            }
            Err(e) => {
                self.set_status(e, false);
                self.log_msg(&format!("not added: {}", e));
            }
        }
    }

    fn remove_server(&mut self, i: usize, s: &mut Settings, save_path: Option<&str>) {
        let list = s.online.servers();
        if i >= list.len() {
            return;
        }
        if !s.online.remove(&list[i]) {
            self.set_status("Only a server you added can be removed", false);
            return;
        }
        self.log_msg(&format!("removed server {}", i));
        let left = s.online.servers();
        if s.online.server == list[i] && !left.is_empty() {
            s.online.server = left[0].clone();
        }
        self.keep_servers(s, save_path);
    }

    fn row_label(&self, id: RowId) -> &'static str {
        let pause = self.kind == MenuKind::Pause;
        match id {
            RowId::ModeAt(i) => WAYS[(i as usize).min(WAYS.len() - 1)].name(),
            RowId::Page(i) => PAGES[(i as usize).min(PAGES.len() - 1)],
            RowId::BtnSettings => "Settings",
            RowId::BtnBack => "Back",
            RowId::Resolution => "Resolution",
            RowId::Fullscreen => "Display mode",
            RowId::VSync => "Vertical sync",
            RowId::Msaa => "Smooth edges",
            RowId::Scale => "Render scale",
            RowId::Sound => "Sound",
            RowId::Volume => "Volume",
            RowId::Sensitivity => "Mouse speed",
            RowId::ViewDistance => "View distance",
            RowId::Clouds => "Clouds",
            RowId::Ao => "Soft shadows",
            RowId::Bloom => "Glow",
            RowId::Grade => "Color grade",
            RowId::TimePreset => "Starts at",
            RowId::Dash => "Instruments",
            RowId::DebugHud => "Numbers",
            RowId::Ballistics => "Advanced ballistics",
            RowId::Blueprints => "Blueprint building",
            RowId::Markers => "Markers in the world",
            RowId::BtnResume => "Resume",
            RowId::BtnSave => "Save settings",
            RowId::BtnReset => "Back to the defaults",
            RowId::BtnCharacter => "Character",
            RowId::BtnToLauncher => "Back to the launcher",
            RowId::BtnQuit => if pause { "Quit to desktop" } else { "Quit" },
            RowId::CharTop => "Top",
            RowId::CharTopColor => "Top color",
            RowId::CharPants => "Pants",
            RowId::CharPack => "Backpack",
            RowId::CharHat => "Headwear",
            RowId::CharHair => "Hair",
            RowId::CharBeard => "Beard",
            RowId::CharHairColor => "Hair color",
            RowId::CharEyeColor => "Eye color",
            RowId::CharSkin => "Skin",
            RowId::CharBody => "Body",
            RowId::BtnRandomChar => "Random",
            RowId::BtnCharBack => "Back",
            RowId::Name => "Your name",
            RowId::Password => "Password",
            RowId::AddServer => "Add a server",
            RowId::ServerAt(_) => "Server",
            RowId::BtnJoin => "Join",
            RowId::BtnServersBack => "Back",
        }
    }

    fn row_value(&self, id: RowId, s: &Settings) -> String {
        let o = s.outfit.clamped();
        match id {
            RowId::Resolution => s.res_label(),
            RowId::Fullscreen => if s.fullscreen { "Fullscreen".to_string() } else { "Windowed".to_string() },
            RowId::VSync => on_off(s.vsync),
            RowId::Msaa => format!("{} x", s.msaa),
            RowId::Scale => format!("{}%", s.scale),
            RowId::Sound => on_off(s.sound),
            RowId::Volume => format!("{}%", s.volume),
            RowId::Sensitivity => format!("{}%", s.sensitivity),
            RowId::ViewDistance => s.view_distance.to_string(),
            RowId::Clouds => on_off(s.clouds),
            RowId::Ao => on_off(s.ao),
            RowId::Bloom => on_off(s.bloom),
            RowId::Grade => on_off(s.grade),
            RowId::TimePreset => s.time_preset_label().to_string(),
            RowId::Dash => on_off(s.dash),
            RowId::DebugHud => on_off(s.debug_hud),
            RowId::Ballistics => match s.ballistics {
                Some(on) => on_off(on),
                None => "In Hardcore only".to_string(),
            },
            RowId::Blueprints => on_off(s.blueprints),
            RowId::Markers => on_off(s.markers_shown()),
            RowId::CharTop => people::TOP_NAMES[o.top as usize].to_string(),
            RowId::CharTopColor => people::TOP_COLOR_NAMES[o.top_color as usize].to_string(),
            RowId::CharPants => people::PANTS_NAMES[o.pants as usize].to_string(),
            RowId::CharPack => people::PACK_NAMES[o.pack as usize].to_string(),
            RowId::CharHat => people::HAT_NAMES[o.hat as usize].to_string(),
            RowId::CharHair => people::HAIR_NAMES[o.hair as usize].to_string(),
            RowId::CharBeard => people::BEARD_NAMES[o.beard as usize].to_string(),
            RowId::CharHairColor => people::HAIR_COLOR_NAMES[o.hair_color as usize].to_string(),
            RowId::CharEyeColor => people::EYE_COLOR_NAMES[o.eye_color as usize].to_string(),
            RowId::CharSkin => people::SKIN_NAMES[o.skin as usize].to_string(),
            RowId::CharBody => people::BODY_NAMES[o.body as usize].to_string(),
            RowId::Name => s.online.name.clone(),
            RowId::Password => s.online.word().to_string(),
            RowId::AddServer => self.adding.clone(),
            _ => String::new(),
        }
    }

    // What was typed since the last frame. True: a row takes it, and no key is one of the menu's.
    fn write(&mut self, typed: &str, s: &mut Settings) -> bool {
        let id = match self.writing {
            Some(id) => id,
            None => return false,
        };
        let mut text = self.row_value(id, s);
        let most = match id {
            RowId::Name => NAME_MOST,
            RowId::Password => WORD_MOST,
            _ => SERVER_MOST,
        };
        for c in typed.chars() {
            if c == typing::ENTER {
                self.writing = None;
                self.entered = Some(id);
                self.log_msg(&format!("typed {}", self.row_label(id)));
                break;
            } else if c == typing::BACKSPACE {
                text.pop();
            } else if c >= ' ' && c != typing::CONSOLE && text.len() < most {
                // (keys type small letters: a name's words begin with a large one)
                let first = id == RowId::Name && (text.is_empty() || text.ends_with(' '));
                text.push(if first { c.to_ascii_uppercase() } else { c });
            }
        }
        match id {
            RowId::Name => s.online.name = text,
            RowId::Password => s.online.set_word(&text),
            _ => self.adding = text,
        }
        true
    }

    fn slider_frac(&self, id: RowId, s: &Settings) -> f32 {
        match id {
            RowId::Volume => (s.volume as f32) / 100.0,
            RowId::Sensitivity => ((s.sensitivity - 25) as f32) / 225.0,
            RowId::ViewDistance => ((s.view_distance - 4) as f32) / ((self.max_view - 4).max(1) as f32),
            _ => 0.0,
        }
    }

    fn set_slider_frac(&self, id: RowId, frac: f32, s: &mut Settings) -> bool {
        let f = frac.max(0.0).min(1.0);
        match id {
            RowId::Volume => {
                let v = (f * 20.0 + 0.5) as i32 * 5;
                if v != s.volume {
                    s.volume = v.max(0).min(100);
                    return true;
                }
            }
            RowId::Sensitivity => {
                let v = 25 + (f * 45.0 + 0.5) as i32 * 5;
                if v != s.sensitivity {
                    s.sensitivity = v.max(25).min(250);
                    return true;
                }
            }
            RowId::ViewDistance => {
                let span = (self.max_view - 4).max(1) as f32;
                let v = 4 + (f * span + 0.5) as i32;
                if v != s.view_distance {
                    s.view_distance = v.max(4).min(self.max_view);
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    fn step_row(&mut self, id: RowId, dir: i32, s: &mut Settings) -> bool {
        let pause = self.kind == MenuKind::Pause;
        match id {
            RowId::Resolution => s.step_resolution(dir),
            RowId::Fullscreen => s.fullscreen = !s.fullscreen,
            RowId::VSync => s.vsync = !s.vsync,
            RowId::Msaa => {
                s.step_msaa(dir);
                if pause {
                    self.set_status("Smooth edges change with the next game: save the settings", true);
                }
            }
            RowId::Scale => s.step_scale(dir),
            RowId::Sound => s.sound = !s.sound,
            RowId::Volume => s.volume = (s.volume + dir * 5).max(0).min(100),
            RowId::Sensitivity => s.sensitivity = (s.sensitivity + dir * 5).max(25).min(250),
            RowId::ViewDistance => s.view_distance = (s.view_distance + dir * 2).max(4).min(self.max_view),
            RowId::Clouds => {
                s.clouds = !s.clouds;
                if pause {
                    self.set_status("Clouds change with the next game", true);
                }
            }
            RowId::Ao => s.ao = !s.ao,
            RowId::Bloom => s.bloom = !s.bloom,
            RowId::Grade => s.grade = !s.grade,
            RowId::TimePreset => {
                if TIME_PRESETS.len() > 0 {
                    s.step_time_preset(dir);
                }
            }
            RowId::Dash => s.dash = !s.dash,
            RowId::DebugHud => s.debug_hud = !s.debug_hud,
            RowId::Ballistics => s.step_ballistics(dir),
            RowId::Blueprints => s.blueprints = !s.blueprints,
            RowId::Markers => s.markers = Some(!s.markers_shown()),
            RowId::CharTop => s.outfit.step_field("top", dir),
            RowId::CharTopColor => s.outfit.step_field("color", dir),
            RowId::CharPants => s.outfit.step_field("pants", dir),
            RowId::CharPack => s.outfit.step_field("pack", dir),
            RowId::CharHat => s.outfit.step_field("hat", dir),
            RowId::CharHair => s.outfit.step_field("hair", dir),
            RowId::CharBeard => s.outfit.step_field("beard", dir),
            RowId::CharHairColor => s.outfit.step_field("hair_color", dir),
            RowId::CharEyeColor => s.outfit.step_field("eye_color", dir),
            RowId::CharSkin => s.outfit.step_field("skin", dir),
            RowId::CharBody => s.outfit.step_field("body", dir),
            _ => return false,
        }
        self.log_msg(&format!("changed {} -> {}", self.row_label(id), self.row_value(id, s)));
        true
    }

    fn activate(&mut self, id: RowId, s: &mut Settings, save_path: Option<&str>) -> MenuAction {
        match id {
            RowId::Password if self.asks_none(s) => MenuAction::None,
            RowId::Name | RowId::Password | RowId::AddServer => {
                self.writing = Some(id);
                self.log_msg(&format!("typing {}", self.row_label(id)));
                MenuAction::None
            }
            RowId::ModeAt(i) => {
                s.mode = WAYS[(i as usize).min(WAYS.len() - 1)];
                self.log_msg(&format!("mode {}", s.mode.key()));
                if s.mode == GameMode::Online {
                    self.open_servers(s);
                    return MenuAction::None;
                }
                self.launch(s, save_path)
            }
            RowId::Page(i) => {
                self.open_page(i as usize);
                let (rows, left) = self.rows(s);
                if rows.len() > left {
                    self.selected = left;
                }
                MenuAction::None
            }
            RowId::BtnSettings => {
                self.settings_page = true;
                self.selected = 0;
                self.open_page(0);
                MenuAction::None
            }
            RowId::BtnBack => {
                self.leave(RowId::BtnSettings, s);
                MenuAction::None
            }
            RowId::ServerAt(i) => {
                self.choose(i as usize, s);
                MenuAction::None
            }
            RowId::BtnJoin => self.join(s, save_path),
            RowId::BtnServersBack => {
                self.close_servers(s);
                MenuAction::None
            }
            RowId::BtnResume => {
                self.log_msg("resume");
                MenuAction::Resume
            }
            RowId::BtnSave => {
                match save_path {
                    Some(p) => match s.save(p) {
                        Ok(()) => {
                            self.set_status("Settings saved", true);
                            self.log_msg(&format!("saved {} to {}", s.summary(), p));
                        }
                        Err(e) => {
                            self.set_status(&e, false);
                            self.log_msg(&format!("save failed: {}", e));
                        }
                    },
                    None => self.set_status("Saving is off (FANG_SETTINGS=none)", false),
                }
                MenuAction::None
            }
            RowId::BtnReset => {
                let keep_from = s.from_launcher;
                let online = s.online.clone();
                *s = Settings::launcher_defaults();
                s.online = online;
                s.from_launcher = keep_from;
                self.set_status("Defaults restored", true);
                self.log_msg("reset defaults");
                MenuAction::SettingsChanged
            }
            RowId::BtnCharacter => {
                self.char_page = true;
                self.page = None;
                self.selected = 0;
                self.dragging = None;
                self.log_msg("character page open");
                MenuAction::None
            }
            RowId::BtnRandomChar => {
                self.rand_seed = self.rand_seed.wrapping_add(1);
                let body = s.outfit.body; // (whose body it is stays)
                s.outfit = Outfit::random(self.rand_seed);
                s.outfit.body = body;
                if body == people::BODY_MAN {
                    s.outfit.beard = (self.rand_seed.wrapping_mul(0x9e3779b1) >> 24) as u8 % people::BEARD_COUNT;
                }
                self.set_status("Somebody else", true);
                self.log_msg(&format!("random outfit {}", s.outfit.summary()));
                MenuAction::SettingsChanged
            }
            RowId::BtnCharBack => {
                self.leave(RowId::BtnCharacter, s);
                self.log_msg("character page closed");
                MenuAction::None
            }
            RowId::BtnToLauncher => {
                if let Some(p) = save_path {
                    let _ = s.save(p);
                }
                self.log_msg("return to launcher");
                MenuAction::ReturnToLauncher
            }
            RowId::BtnQuit => {
                self.log_msg("quit");
                MenuAction::Quit
            }
            _ => {
                if self.step_row(id, 1, s) {
                    MenuAction::SettingsChanged
                } else {
                    MenuAction::None
                }
            }
        }
    }

    // A frame of the menu; the portrait is that of what is chosen after it.
    pub fn update(
        &mut self,
        typed: &str,
        keys: u64,
        buttons: u8,
        cx: i32,
        cy: i32,
        dt: f32,
        frame_w: i32,
        frame_h: i32,
        s: &mut Settings,
        save_path: Option<&str>,
    ) -> MenuAction {
        let act = self.answer(typed, keys, buttons, cx, cy, dt, frame_w, frame_h, s, save_path);
        if !self.char_page && self.kind == MenuKind::Pause {
            self.portrait = None;
        } else if !self.portrait.as_ref().map_or(false, |p| p.shows(&s.outfit)) {
            self.portrait = Some(Portrait::new(s.outfit));
        }
        act
    }

    fn answer(
        &mut self,
        typed: &str,
        keys: u64,
        buttons: u8,
        cx: i32,
        cy: i32,
        dt: f32,
        frame_w: i32,
        frame_h: i32,
        s: &mut Settings,
        save_path: Option<&str>,
    ) -> MenuAction {
        if self.status_ttl > 0.0 {
            self.status_ttl = (self.status_ttl - dt).max(0.0);
        }
        let pressed = keys & !self.prev_keys;
        let down = buttons & BUTTON_LEFT != 0;
        let clicked = down && (self.prev_buttons & BUTTON_LEFT == 0);
        let mouse_moved = cx != self.prev_cx || cy != self.prev_cy;
        self.prev_keys = keys;
        self.prev_buttons = buttons;
        self.prev_cx = cx;
        self.prev_cy = cy;

        if self.servers_page {
            self.look(dt, s);
        }
        if !self.begun {
            // the way last played is marked
            self.begun = true;
            if self.kind == MenuKind::Launcher {
                let at = WAYS.iter().position(|m| *m == s.mode).unwrap_or(0);
                self.mark(RowId::ModeAt(at as u8), s);
            }
        }
        let (rows, left) = self.rows(s);
        if self.selected >= rows.len() {
            self.selected = 0;
        }
        let layout = self.layout(frame_w, frame_h, s);

        // a click elsewhere, or Escape, ends the typing
        if self.write(typed, s) {
            match self.entered.take() {
                Some(RowId::Password) => return self.join(s, save_path),
                Some(RowId::AddServer) => {
                    self.add_typed(s, save_path);
                    return MenuAction::None;
                }
                _ => {}
            }
            if pressed & KEY_ESCAPE != 0 {
                self.writing = None;
                return MenuAction::None;
            }
            if !clicked {
                return MenuAction::None;
            }
            self.writing = None;
        }
        if self.servers_page && typed.contains(typing::BACKSPACE) && !clicked {
            if let RowId::ServerAt(i) = rows[self.selected] {
                self.remove_server(i as usize, s, save_path);
                return MenuAction::None;
            }
        }
        if pressed & KEY_ESCAPE != 0 {
            if self.servers_page {
                self.close_servers(s);
                return MenuAction::None;
            }
            if self.settings_page {
                self.leave(RowId::BtnSettings, s);
                return MenuAction::None;
            }
            if self.char_page {
                self.leave(RowId::BtnCharacter, s);
                self.log_msg("character page closed (esc)");
                return MenuAction::None;
            }
            return if self.kind == MenuKind::Pause {
                self.log_msg("resume (esc)");
                MenuAction::Resume
            } else {
                self.log_msg("quit (esc)");
                MenuAction::Quit
            };
        }
        if pressed & KEY_TAB != 0 {
            // the other column
            if rows.len() > left {
                self.selected = if self.selected < left { left } else { self.page.map_or(0, |p| rows.iter().position(|r| *r == RowId::Page(p as u8)).unwrap_or(0)) };
                self.dragging = None;
            }
            return MenuAction::None;
        }
        if pressed & (KEY_UP | KEY_DOWN) != 0 {
            // round and round in the column
            let (from, n) = if self.selected < left { (0, left) } else { (left, rows.len() - left) };
            let by = if pressed & KEY_UP != 0 { n - 1 } else { 1 };
            self.selected = from + (self.selected - from + by) % n;
            if let RowId::Page(i) = rows[self.selected] {
                self.open_page(i as usize);
                return MenuAction::None; // (its rows are others)
            }
        }
        let cur_id = rows[self.selected];
        if pressed & KEY_LEFT != 0 && self.step_row(cur_id, -1, s) {
            return MenuAction::SettingsChanged;
        }
        if pressed & KEY_RIGHT != 0 && matches!(cur_id, RowId::Page(_)) {
            return self.activate(cur_id, s, save_path);
        }
        if pressed & KEY_RIGHT != 0 && self.step_row(cur_id, 1, s) {
            return MenuAction::SettingsChanged;
        }
        if (pressed & KEY_RESTART != 0) || (pressed & KEY_FIRE != 0) {
            return self.activate(cur_id, s, save_path);
        }

        // Mouse slider dragging
        if !down {
            self.dragging = None;
        } else if let Some(drag_id) = self.dragging {
            for i in 0..rows.len() {
                if rows[i] == drag_id {
                    let bar = layout.slider_bar(i);
                    let frac = ((cx - bar.x) as f32) / (bar.w.max(1) as f32);
                    if self.set_slider_frac(drag_id, frac, s) {
                        self.log_msg(&format!("drag {} -> {}", self.row_label(drag_id), self.row_value(drag_id, s)));
                        return MenuAction::SettingsChanged;
                    }
                    break;
                }
            }
            return MenuAction::None;
        }

        // Hover highlights row when pointer moves
        if mouse_moved {
            if let Some(i) = layout.row_at(cx, cy) {
                self.selected = i;
            }
        }

        if clicked {
            if let Some(i) = layout.row_at(cx, cy) {
                self.selected = i;
                let id = rows[i];
                if is_button(id) || is_text(id) || is_server(id) {
                    return self.activate(id, s, save_path);
                }
                if is_slider(id) {
                    let bar = layout.slider_bar(i);
                    if cx >= bar.x - 10 && cx <= bar.x + bar.w + 10 {
                        self.dragging = Some(id);
                        let frac = ((cx - bar.x) as f32) / (bar.w.max(1) as f32);
                        if self.set_slider_frac(id, frac, s) {
                            self.log_msg(&format!("set {} -> {}", self.row_label(id), self.row_value(id, s)));
                            return MenuAction::SettingsChanged;
                        }
                        return MenuAction::None;
                    }
                }
                if !is_slider(id) && self.step_row(id, 1, s) {
                    return MenuAction::SettingsChanged;
                }
            }
        }
        MenuAction::None
    }

    pub fn draw(&self, gpu: &mut Gpu, s: &Settings) {
        let (rows, left) = self.rows(s);
        let l = self.layout(gpu.width(), gpu.height(), s);
        let look = gpu.look_on();
        let launcher = self.kind == MenuKind::Launcher;
        if launcher {
            box_fill(gpu, look, 0, 0, l.w, l.h, GROUND, 1.0);
        } else {
            // (without the look nothing can be seen through, and only the columns are filled)
            gpu.hud_panel(0, 0, l.w, l.h, PLATE, if self.char_page { 0.35 } else { 0.25 });
        }
        if launcher || self.char_page {
            self.draw_portrait(gpu, &l, s);
        }
        box_fill(gpu, look, 0, 0, l.plate, l.h, PLATE, if launcher { 1.0 } else { 0.9 });

        let x = l.rows.first().map_or(0, |r| r.x) + (15.0 * l.u) as i32;
        let title = if self.servers_page {
            "Servers"
        } else if self.char_page {
            "Character"
        } else if self.settings_page {
            "Settings"
        } else if launcher {
            "Fang Engine"
        } else {
            "Paused"
        };
        gpu.hud_words(x, l.title_y, ink::big(l.text), WHITE, 1.0, title);
        let under = if self.servers_page {
            "Choose one, type the password if it asks for one, and join"
        } else if self.char_page && !launcher {
            // (only survival by oneself has a next life in the same game)
            if s.mode.survival() { "From your next life on" } else { "From your next game on" }
        } else if launcher {
            ""
        } else {
            &self.told
        };
        gpu.hud_words(x, l.title_y + (30.0 * l.u) as i32, l.text, GREY, 1.0, under);

        for i in 0..rows.len() {
            self.draw_row(gpu, look, &l, rows[i], i, s);
        }
        let inner = l.second + (15.0 * l.u) as i32;
        if self.page == Some(KEYS_PAGE) {
            for (i, (key, what)) in KEYS.iter().enumerate() {
                let y = ((TOP + 6.0 + 27.0 * i as f32) * l.u) as i32;
                gpu.hud_words(inner, y, l.text, WHITE, 1.0, key);
                gpu.hud_words(inner + (150.0 * l.u) as i32, y, l.text, GREY, 1.0, what);
            }
        }

        // what is said of the chosen row, or what has just happened, under its column
        let (from, n) = if self.selected < left { (0, left) } else { (left, rows.len()) };
        let foot = l.rows[from..n].last().map_or(0, |r| r.y + r.h) + (20.0 * l.u) as i32;
        let words_x = l.rows[from].x + (15.0 * l.u) as i32;
        if self.status_ttl > 0.0 && !self.status.is_empty() {
            let size = ink::fitting(gpu, l.text, &self.status, l.w - words_x);
            gpu.hud_words(words_x, foot, size, if self.status_good { WHITE } else { RED }, 1.0, &self.status);
        } else if self.selected < rows.len() {
            gpu.hud_words(words_x, foot, l.text, DIM, 1.0, self.help(rows[self.selected]));
        }

        // beside the launcher's column: what the way to play is
        let beside = l.plate + (30.0 * l.u) as i32;
        let marked = rows.get(self.selected).copied();
        if let Some(RowId::ModeAt(i)) = marked {
            let way = WAYS[(i as usize).min(WAYS.len() - 1)];
            let line = way.description();
            let end = l.w - (26.0 * l.u) as i32;
            let size = ink::fitting(gpu, l.text, line, end - beside);
            if gpu.hud_words_width(size, line) <= end - beside {
                gpu.hud_words(beside, l.h - (65.0 * l.u) as i32, size, WHITE, 1.0, line);
                let hour = if way == GameMode::Online { "The server has its own time".to_string() } else if s.time_preset == 0 { "Starts at the default time".to_string() } else { format!("Starts in the {}", s.time_preset_label().to_lowercase().replacen(' ', ", ", 1)) };
                gpu.hud_words(beside, l.h - (41.0 * l.u) as i32, size, SOFT, 1.0, &hour);
                let what = if way == GameMode::Online { "servers" } else { "play" };
                let wide = gpu.hud_words_width(size, "Enter") + 5 * size + gpu.hud_words_width(size, what);
                if beside + gpu.hud_words_width(size, &hour) + 20 * size < end - wide {
                    gpu.hud_words(end - wide, l.h - (41.0 * l.u) as i32, size, WHITE, 1.0, "Enter");
                    gpu.hud_words(end - gpu.hud_words_width(size, what), l.h - (41.0 * l.u) as i32, size, SOFT, 1.0, what);
                }
            }
        }

        // the keys, at the foot of the columns
        let keys: &[&str] = if self.servers_page {
            &["Enter", "choose", "Backspace", "remove", "Esc", "back"]
        } else if self.char_page {
            &["Left Right", "change", "Esc", "back"]
        } else if self.page == Some(KEYS_PAGE) {
            &["Esc", if launcher { "back" } else { "resume" }]
        } else if self.page.is_some() {
            &["Left Right", "change", "Tab", "other column", "Esc", if launcher { "back" } else { "resume" }]
        } else if launcher {
            &["Esc", "quit"]
        } else {
            &["Enter", "choose", "Esc", "resume"]
        };
        let mut at = x;
        for (i, words) in keys.iter().enumerate() {
            gpu.hud_words(at, l.h - (41.0 * l.u) as i32, l.text, if i % 2 == 0 { GREY } else { DIM }, 1.0, words);
            at += gpu.hud_words_width(l.text, words) + if i % 2 == 0 { 5 } else { 12 } * l.text;
        }
    }

    // A row: its name on the left, what it is set to on the right.
    fn draw_row(&self, gpu: &mut Gpu, look: bool, l: &Layout, id: RowId, i: usize, s: &Settings) {
        let r = l.rows[i];
        let chosen = i == self.selected;
        // (the page that is open stays marked while the other column has the keys)
        let open = matches!(id, RowId::Page(p) if self.page == Some(p as usize));
        if chosen || (open && self.selected >= l.left) {
            box_fill(gpu, look, r.x, r.y, r.w, r.h, if chosen { WHITE } else { Color { r: 72, g: 77, b: 82 } }, 0.95);
        }
        let (strong, soft) = if chosen { (PLATE, PLATE) } else { (WHITE, SOFT) };
        let pad = (15.0 * l.u) as i32;
        let y = r.y + (r.h - 7 * l.text) / 2;
        if let RowId::ServerAt(k) = id {
            self.draw_server(gpu, look, l, r, y, chosen, k as usize, s);
            return;
        }
        let label = self.row_label(id);
        gpu.hud_words(r.x + pad, y, l.text, if is_button(id) { strong } else { soft }, 1.0, label);
        if is_button(id) {
            return;
        }
        let right = r.x + r.w - pad;
        let mut val = self.row_value(id, s);
        let mut color = strong;
        if is_slider(id) {
            let bar = l.slider_bar(i);
            let part = ((bar.w as f32) * self.slider_frac(id, s).max(0.0).min(1.0) + 0.5) as i32;
            box_fill(gpu, look, bar.x, bar.y, bar.w, bar.h, Color { r: 128, g: 134, b: 140 }, 1.0);
            box_fill(gpu, look, bar.x, bar.y, part, bar.h, strong, 1.0);
        } else if is_text(id) {
            let writes = self.writing == Some(id);
            if id == RowId::Password && self.asks_none(s) {
                val = "None needed".to_string();
                color = if chosen { PLATE } else { DIM };
            } else if val.is_empty() && !writes {
                val = "Enter to type".to_string();
                color = if chosen { PLATE } else { DIM };
            }
            if writes {
                val.push('_');
            }
            // (the end of it, if it is longer than the row)
            let room = r.w - 3 * pad - gpu.hud_words_width(l.text, label);
            while val.chars().count() > 1 && gpu.hud_words_width(l.text, &val) > room {
                val.remove(0);
            }
        }
        let size = ink::fitting(gpu, l.text, &val, r.w - 3 * pad - gpu.hud_words_width(l.text, label));
        gpu.hud_words(right - gpu.hud_words_width(size, &val), y, size, color, 1.0, &val);
    }

    // What a row is for, where its name does not say it.
    fn help(&self, id: RowId) -> &'static str {
        match id {
            RowId::Msaa => "More is smoother, and slower",
            RowId::Scale => "Less is faster, and a little softer",
            RowId::ViewDistance => "How far you see in full",
            RowId::Ao => "Shade in corners and under things",
            RowId::Bloom => "Light spills over bright edges",
            RowId::Grade => "The colors of the picture",
            RowId::Dash => "Dials in cars and aircraft",
            RowId::DebugHud => "Frame times and places, also on Tab",
            RowId::Ballistics => "Bullets take time and drop",
            RowId::Blueprints => "Plan a house of your own and build it",
            RowId::Markers => "What you mark on the map",
            RowId::TimePreset => "The hour a new game begins",
            _ => "",
        }
    }

    // Who is chosen, beside the columns: the whole figure, and on the page of the character the head from near where there is room for both.
    fn draw_portrait(&self, gpu: &mut Gpu, l: &Layout, s: &Settings) {
        let who = match &self.portrait {
            Some(p) => p,
            None => return,
        };
        let _ = s;
        let room = l.w - l.plate;
        if room < (160.0 * l.u) as i32 || self.servers_page {
            return;
        }
        let (top, high) = ((70.0 * l.u) as i32, l.h - (190.0 * l.u) as i32);
        let both = self.char_page && room > (560.0 * l.u) as i32;
        let whole = if both { room * 45 / 100 } else { room };
        who.whole(gpu, crate::survhud::Rect { x: l.plate, y: top, w: whole, h: high });
        if both {
            who.head(gpu, crate::survhud::Rect { x: l.plate + whole, y: top, w: room - whole - (30.0 * l.u) as i32, h: high });
        }
    }

    // A server's row: its name, and on the right how it stands. The one that would be joined has a mark.
    fn draw_server(&self, gpu: &mut Gpu, look: bool, l: &Layout, r: Rect, y: i32, chosen: bool, i: usize, s: &Settings) {
        let list = s.online.servers();
        if i >= list.len() {
            return;
        }
        let url = &list[i];
        let address = url.strip_prefix("wss://").or_else(|| url.strip_prefix("ws://")).unwrap_or(url);
        let mut name = address.split('/').next().unwrap_or(address).to_string();
        let mut good = false;
        let state = match self.found(url) {
            Found::Looking => "Looking".to_string(),
            Found::There(sign) => {
                if !sign.title.is_empty() {
                    name = sign.title.clone();
                }
                if !sign.ours {
                    "Other version".to_string()
                } else if sign.players >= sign.most {
                    format!("{}, full", ink::capital(mode_word(&sign)))
                } else {
                    good = true;
                    format!("{}, {} of {}, {:.0} ms", ink::capital(mode_word(&sign)), sign.players, sign.most, sign.delay)
                }
            }
            Found::Other => "Other version".to_string(),
            Found::Nobody(_) => "Nobody answers".to_string(),
        };
        let (strong, soft) = if chosen { (PLATE, PLATE) } else { (WHITE, if good { SOFT } else { DIM }) };
        let pad = (15.0 * l.u) as i32;
        let vx = r.x + r.w - pad - gpu.hud_words_width(l.text, &state);
        gpu.hud_words(vx, y, l.text, soft, 1.0, &state);
        let dot = 3 * l.text;
        if *url == s.online.server {
            box_fill(gpu, look, r.x + pad, y + 2 * l.text, dot, dot, strong, 1.0);
        }
        let x = r.x + pad + 2 * dot;
        while gpu.hud_words_width(l.text, &name) > vx - x - pad && name.chars().count() > 3 {
            name.pop();
        }
        gpu.hud_words(x, y, l.text, strong, 1.0, &name);
    }

    pub fn draw_loading(gpu: &mut Gpu, mode_name: &str) {
        let (w, h) = (gpu.width(), gpu.height());
        let look = gpu.look_on();
        let text = crate::screen::size((h as f32) * 14.0 / 720.0);
        box_fill(gpu, look, 0, 0, w, h, PLATE, 1.0);
        let large = ink::big(text);
        gpu.hud_words((w - gpu.hud_words_width(large, mode_name)) / 2, h / 2 - 9 * large, large, WHITE, 1.0, mode_name);
        gpu.hud_words((w - gpu.hud_words_width(text, "Loading the world")) / 2, h / 2 + 4 * text, text, GREY, 1.0, "Loading the world");
    }
}

// How survival is played on a server; it may have a mode that this game does not know yet.
fn mode_word(sign: &Sign) -> &'static str {
    match mode::from_options(sign.options) {
        Some(m) => m.key,
        None => "another mode",
    }
}

fn on_off(b: bool) -> String {
    if b { "On" } else { "Off" }.to_string()
}

fn box_fill(gpu: &mut Gpu, look: bool, x: i32, y: i32, w: i32, h: i32, c: Color, alpha: f32) {
    if look {
        gpu.hud_panel(x, y, w, h, c, alpha);
    } else {
        gpu.hud_rect(x, y, w, h, c);
    }
}
