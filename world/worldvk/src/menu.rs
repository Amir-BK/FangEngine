// menu - Vulkan launcher and in-game pause/settings menu for worldvk.
// Supports both keyboard (Up/Down/Left/Right/Tab/Enter/Space/Esc) and mouse (hover, click, slider drag).
// Uses one Layout computed from frame (width, height) for both hit-testing and drawing.
// Draws cleanly on both look mode (hud_panel/hud_label) and plain mode (hud_rect/hud_text).

use fang::color::Color;
use fang::font;
use fang::host::{BUTTON_LEFT, KEY_DOWN, KEY_ESCAPE, KEY_FIRE, KEY_LEFT, KEY_RESTART, KEY_RIGHT, KEY_TAB, KEY_UP};
use fangvk::gpu::Gpu;
use fangvk::typing;
use netplay::probe::{Found, Probe, Sign};
use survival::mode;
use worldlib::people::{self, Outfit};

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
    Mode,
    Resolution,
    Fullscreen,
    VSync,
    Msaa,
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
    BtnLaunch,
    BtnResume,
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
    CharSkin,
    CharBody,
    BtnRandomChar,
    BtnCharBack,
    BtnServers,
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

const BACKDROP: Color = Color { r: 8, g: 11, b: 16 };
const PANEL_BG: Color = Color { r: 16, g: 21, b: 29 };
const PANEL_BORDER: Color = Color { r: 58, g: 72, b: 92 };
const HEADER_BG: Color = Color { r: 22, g: 30, b: 42 };
const TAB_IDLE: Color = Color { r: 24, g: 32, b: 44 };
const TAB_ACTIVE: Color = Color { r: 56, g: 108, b: 168 };
const ROW_SEL: Color = Color { r: 36, g: 52, b: 74 };
const ROW_IDLE: Color = Color { r: 20, g: 26, b: 36 };
const BTN_PRIMARY: Color = Color { r: 46, g: 116, b: 178 };
const BTN_PRIMARY_SEL: Color = Color { r: 66, g: 142, b: 210 };
const BTN_DANGER: Color = Color { r: 110, g: 46, b: 44 };
const BTN_DANGER_SEL: Color = Color { r: 152, g: 60, b: 56 };
const TRACK_BG: Color = Color { r: 12, g: 16, b: 22 };
const TRACK_FILL: Color = Color { r: 78, g: 156, b: 224 };
const TEXT_WHITE: Color = Color { r: 240, g: 244, b: 248 };
const TEXT_GREY: Color = Color { r: 166, g: 178, b: 194 };
const TEXT_DIM: Color = Color { r: 118, g: 132, b: 150 };
const TEXT_ACCENT: Color = Color { r: 130, g: 196, b: 255 };
const TEXT_GOOD: Color = Color { r: 122, g: 222, b: 148 };

const LAUNCHER_PLAY: [RowId; 7] = [
    RowId::Mode,
    RowId::Resolution,
    RowId::Fullscreen,
    RowId::Volume,
    RowId::TimePreset,
    RowId::BtnLaunch,
    RowId::BtnQuit,
];

// playing with others: the server, and the password for it, are on a page of their own
const LAUNCHER_ONLINE: [RowId; 7] = [
    RowId::Mode,
    RowId::Name,
    RowId::Resolution,
    RowId::Fullscreen,
    RowId::Volume,
    RowId::BtnServers,
    RowId::BtnQuit,
];

const LAUNCHER_GFX: [RowId; 9] = [
    RowId::Resolution,
    RowId::Fullscreen,
    RowId::VSync,
    RowId::Msaa,
    RowId::ViewDistance,
    RowId::Clouds,
    RowId::Ao,
    RowId::Bloom,
    RowId::Grade,
];

const LAUNCHER_AUDIO: [RowId; 11] = [
    RowId::Sound,
    RowId::Volume,
    RowId::Sensitivity,
    RowId::Dash,
    RowId::DebugHud,
    RowId::Ballistics,
    RowId::Blueprints,
    RowId::Markers,
    RowId::BtnSave,
    RowId::BtnReset,
    RowId::BtnCharacter,
];

const PAUSE_MAIN: [RowId; 9] = [
    RowId::BtnResume,
    RowId::Resolution,
    RowId::Fullscreen,
    RowId::VSync,
    RowId::Volume,
    RowId::Sensitivity,
    RowId::ViewDistance,
    RowId::BtnToLauncher,
    RowId::BtnQuit,
];

const PAUSE_GFX: [RowId; 9] = [
    RowId::Resolution,
    RowId::Fullscreen,
    RowId::VSync,
    RowId::ViewDistance,
    RowId::Ao,
    RowId::Bloom,
    RowId::Grade,
    RowId::Msaa,
    RowId::Clouds,
];

const PAUSE_AUDIO: [RowId; 11] = [
    RowId::Sound,
    RowId::Volume,
    RowId::Sensitivity,
    RowId::Dash,
    RowId::DebugHud,
    RowId::Ballistics,
    RowId::Blueprints,
    RowId::Markers,
    RowId::BtnSave,
    RowId::BtnReset,
    RowId::BtnCharacter,
];

const CHAR_ROWS: [RowId; 12] = [
    RowId::CharBody,
    RowId::CharTop,
    RowId::CharTopColor,
    RowId::CharPants,
    RowId::CharPack,
    RowId::CharHat,
    RowId::CharHair,
    RowId::CharBeard,
    RowId::CharHairColor,
    RowId::CharSkin,
    RowId::BtnRandomChar,
    RowId::BtnCharBack,
];

fn rows_for(kind: MenuKind, tab: usize, mode: GameMode) -> &'static [RowId] {
    match kind {
        MenuKind::Launcher => match tab {
            0 if mode == GameMode::Online => &LAUNCHER_ONLINE,
            0 => &LAUNCHER_PLAY,
            1 => &LAUNCHER_GFX,
            _ => &LAUNCHER_AUDIO,
        },
        MenuKind::Pause => match tab {
            0 => &PAUSE_MAIN,
            1 => &PAUSE_GFX,
            _ => &PAUSE_AUDIO,
        },
    }
}

fn tab_names(kind: MenuKind) -> [&'static str; 3] {
    match kind {
        MenuKind::Launcher => ["PLAY", "GRAPHICS", "AUDIO & HUD"],
        MenuKind::Pause => ["MENU", "GRAPHICS", "AUDIO & HUD"],
    }
}

fn is_button(id: RowId) -> bool {
    match id {
        RowId::BtnLaunch | RowId::BtnResume | RowId::BtnSave | RowId::BtnReset | RowId::BtnCharacter | RowId::BtnToLauncher | RowId::BtnQuit | RowId::BtnRandomChar | RowId::BtnCharBack | RowId::BtnServers | RowId::BtnJoin | RowId::BtnServersBack => true,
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
    small: i32,
    title_scale: i32,
    panel: Rect,
    header_h: i32,
    tabs_y: i32,
    tabs_h: i32,
    rows_y: i32,
    row_h: i32,
    row_gap: i32,
    pad: i32,
    ctrl_x: i32,
    ctrl_w: i32,
    bar_w: i32,
    rows_count: usize,
}

impl Layout {
    fn new_docked(w: i32, h: i32, rows_count: usize, docked_left: bool) -> Layout {
        let u = ((h as f32) / 720.0).min((w as f32) / 1000.0).max(0.6);
        let text = ((14.0 * u) / 7.0 + 0.5).max(1.0) as i32;
        let small = ((11.0 * u) / 7.0 + 0.5).max(1.0) as i32;
        let title_scale = ((24.0 * u) / 7.0 + 0.5).max(2.0) as i32;
        let pad = (22.0 * u) as i32;
        let header_h = (74.0 * u) as i32;
        let tabs_h = if docked_left { 0 } else { (32.0 * u) as i32 };
        let row_h = (32.0 * u) as i32;
        let row_gap = (5.0 * u) as i32;
        let footer_h = (54.0 * u) as i32;

        let max_rows = rows_count.max(7) as i32;
        let base_w = if docked_left { 480.0 } else { 680.0 };
        let pw = ((base_w * u) as i32).min(w - 24).max(300);
        let needed_h = header_h + tabs_h + (18.0 * u) as i32 + max_rows * (row_h + row_gap) + footer_h;
        let ph = needed_h.min(h - 20);
        let px = if docked_left { (24.0 * u) as i32 } else { (w - pw) / 2 };
        let py = (h - ph) / 2;
        let tabs_y = py + header_h + (8.0 * u) as i32;
        let rows_y = if docked_left { py + header_h + (14.0 * u) as i32 } else { tabs_y + tabs_h + (12.0 * u) as i32 };
        let ctrl_w = ((pw - 2 * pad) * 46 / 100).max(140);
        let ctrl_x = px + pw - pad - ctrl_w;
        let bar_w = (ctrl_w * 64 / 100).max(70);
        Layout {
            w: w,
            h: h,
            u: u,
            text: text,
            small: small,
            title_scale: title_scale,
            panel: Rect { x: px, y: py, w: pw, h: ph },
            header_h: header_h,
            tabs_y: tabs_y,
            tabs_h: tabs_h,
            rows_y: rows_y,
            row_h: row_h,
            row_gap: row_gap,
            pad: pad,
            ctrl_x: ctrl_x,
            ctrl_w: ctrl_w,
            bar_w: bar_w,
            rows_count: rows_count,
        }
    }

    fn new(w: i32, h: i32, rows_count: usize) -> Layout {
        Layout::new_docked(w, h, rows_count, false)
    }

    // The page of servers has no tabs, and its rows may be many: they shrink until they fit, in a small frame the header too.
    fn new_list(w: i32, h: i32, rows_count: usize) -> Layout {
        let mut l = Layout::new(w, h, rows_count);
        let n = rows_count as i32;
        let footer_h = (30.0 * l.u) as i32;
        let top = (12.0 * l.u) as i32;
        if l.header_h + top + n * (l.row_h + l.row_gap) + footer_h > h - 8 {
            l.header_h = (h * 17 / 100).min(l.header_h).max(34); // (the title and the line under it need 34)
            let each = (h - 8 - l.header_h - top - footer_h) / n;
            l.row_gap = (each / 8).max(1);
            l.row_h = (each - l.row_gap).min(l.row_h);
        }
        l.panel.h = l.header_h + top + n * (l.row_h + l.row_gap) + footer_h;
        l.panel.y = (h - l.panel.h) / 2;
        l.rows_y = l.panel.y + l.header_h + top;
        l
    }

    fn tab_rect(&self, i: usize) -> Rect {
        let gap = (8.0 * self.u) as i32;
        let inner = self.panel.w - 2 * self.pad;
        let tw = (inner - 2 * gap) / 3;
        Rect { x: self.panel.x + self.pad + (i as i32) * (tw + gap), y: self.tabs_y, w: tw, h: self.tabs_h }
    }

    fn row_rect(&self, i: usize) -> Rect {
        Rect {
            x: self.panel.x + self.pad,
            y: self.rows_y + (i as i32) * (self.row_h + self.row_gap),
            w: self.panel.w - 2 * self.pad,
            h: self.row_h,
        }
    }

    fn slider_bar(&self, row_i: usize) -> Rect {
        let r = self.row_rect(row_i);
        let bh = (10.0 * self.u) as i32;
        Rect { x: self.ctrl_x, y: r.y + (r.h - bh) / 2, w: self.bar_w, h: bh.max(6) }
    }

    fn tab_at(&self, x: i32, y: i32) -> Option<usize> {
        for i in 0..3 {
            if self.tab_rect(i).has(x, y) {
                return Some(i);
            }
        }
        None
    }

    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        for i in 0..self.rows_count {
            if self.row_rect(i).has(x, y) {
                return Some(i);
            }
        }
        None
    }
}

pub struct Menu {
    pub kind: MenuKind,
    pub open: bool,
    pub tab: usize,
    pub selected: usize,
    pub char_page: bool,
    servers_page: bool,
    probes: Vec<(Probe, String)>, // one a server while the page is open, and what was last logged of it
    home: Option<Probe>,          // looks for a server on this machine, as long as the list has none there
    adding: String,               // the address being typed
    entered: Option<RowId>,       // a typed row that Enter has just ended
    portrait: Option<Portrait>, // of who is chosen, while the character page is open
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
            tab: 0,
            selected: 0,
            char_page: false,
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
        self.prev_keys = keys;
        self.prev_buttons = buttons;
        self.dragging = None;
    }

    fn log_msg(&self, msg: &str) {
        if self.log {
            eprintln!("worldvk: menu: {}", msg);
        }
    }

    // The rows of what is shown now.
    fn rows(&self, s: &Settings) -> Vec<RowId> {
        if self.char_page {
            return CHAR_ROWS.to_vec();
        }
        if !self.servers_page {
            return rows_for(self.kind, self.tab, s.mode).to_vec();
        }
        let mut rows: Vec<RowId> = (0..s.online.servers().len()).map(|i| RowId::ServerAt(i as u8)).collect();
        rows.push(RowId::Password);
        rows.push(RowId::BtnJoin);
        #[cfg(not(target_arch = "wasm32"))]
        rows.push(RowId::AddServer);
        rows.push(RowId::BtnServersBack);
        rows
    }

    fn layout(&self, w: i32, h: i32, rows_count: usize) -> Layout {
        if self.servers_page {
            Layout::new_list(w, h, rows_count)
        } else if self.char_page {
            Layout::new_docked(w, h, rows_count, true)
        } else {
            Layout::new(w, h, rows_count)
        }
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

    fn close_servers(&mut self) {
        self.servers_page = false;
        self.probes.clear();
        self.home = None;
        self.writing = None;
        self.entered = None;
        self.status_ttl = 0.0;
        self.tab = 0;
        self.selected = LAUNCHER_ONLINE.iter().position(|r| *r == RowId::BtnServers).unwrap_or(0);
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
                self.selected = list.len(); // the row after the list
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
            RowId::Mode => "Game Mode",
            RowId::Resolution => "Resolution",
            RowId::Fullscreen => "Display Mode",
            RowId::VSync => "VSync",
            RowId::Msaa => if pause { "MSAA (Restart)" } else { "MSAA" },
            RowId::Sound => "Sound",
            RowId::Volume => "Master Volume",
            RowId::Sensitivity => "Mouse Sensitivity",
            RowId::ViewDistance => "View Distance",
            RowId::Clouds => if pause { "Clouds (Restart)" } else { "Volumetric Clouds" },
            RowId::Ao => "Ambient Occlusion",
            RowId::Bloom => "Bloom",
            RowId::Grade => "Color Grade",
            RowId::TimePreset => "Start Time",
            RowId::Dash => "HUD Instruments",
            RowId::DebugHud => "Debug Overlay",
            RowId::Ballistics => "Advanced Ballistics",
            RowId::Blueprints => "Blueprint Building",
            RowId::Markers => "Markers in World",
            RowId::BtnLaunch => "LAUNCH GAME",
            RowId::BtnResume => "RESUME GAME",
            RowId::BtnSave => "SAVE SETTINGS",
            RowId::BtnReset => "RESET DEFAULTS",
            RowId::BtnCharacter => "CHARACTER CUSTOMIZATION",
            RowId::BtnToLauncher => "RETURN TO LAUNCHER",
            RowId::BtnQuit => if pause { "QUIT TO DESKTOP" } else { "QUIT" },
            RowId::CharTop => "Top",
            RowId::CharTopColor => "Top Color",
            RowId::CharPants => "Pants",
            RowId::CharPack => "Backpack",
            RowId::CharHat => "Headwear",
            RowId::CharHair => "Hair Style",
            RowId::CharBeard => "Facial Hair",
            RowId::CharHairColor => "Hair Color",
            RowId::CharSkin => "Skin Tone",
            RowId::CharBody => "Body",
            RowId::BtnRandomChar => "RANDOMIZE",
            RowId::BtnCharBack => "BACK",
            RowId::Name => "Your Name",
            RowId::Password => "Password",
            RowId::AddServer => "Add a Server",
            RowId::BtnServers => "CHOOSE A SERVER",
            RowId::ServerAt(_) => "Server",
            RowId::BtnJoin => "JOIN",
            RowId::BtnServersBack => "BACK",
        }
    }

    fn row_value(&self, id: RowId, s: &Settings) -> String {
        let o = s.outfit.clamped();
        match id {
            RowId::Mode => s.mode.name().to_string(),
            RowId::Resolution => s.res_label(),
            RowId::Fullscreen => if s.fullscreen { "Fullscreen".to_string() } else { "Windowed".to_string() },
            RowId::VSync => on_off(s.vsync),
            RowId::Msaa => format!("{}x", s.msaa),
            RowId::Sound => on_off(s.sound),
            RowId::Volume => format!("{}%", s.volume),
            RowId::Sensitivity => format!("{}%", s.sensitivity),
            RowId::ViewDistance => format!("{} ch", s.view_distance),
            RowId::Clouds => on_off(s.clouds),
            RowId::Ao => on_off(s.ao),
            RowId::Bloom => on_off(s.bloom),
            RowId::Grade => on_off(s.grade),
            RowId::TimePreset => s.time_preset_label().to_string(),
            RowId::Dash => on_off(s.dash),
            RowId::DebugHud => on_off(s.debug_hud),
            RowId::Ballistics => match s.ballistics {
                Some(on) => on_off(on),
                None => "In Hardcore".to_string(),
            },
            RowId::Blueprints => on_off(s.blueprints),
            RowId::Markers => on_off(s.markers_shown()),
            // (all that is drawn on the planar bodies yet)
            RowId::CharTop if o.body != people::BODY_CLASSIC => people::TOP_NAMES[people::TOP_TEE as usize].to_string(),
            RowId::CharPack | RowId::CharHat if o.body != people::BODY_CLASSIC => "-".to_string(),
            RowId::CharTop => people::TOP_NAMES[o.top as usize].to_string(),
            RowId::CharTopColor => people::TOP_COLOR_NAMES[o.top_color as usize].to_string(),
            RowId::CharPants => people::PANTS_NAMES[o.pants as usize].to_string(),
            RowId::CharPack => people::PACK_NAMES[o.pack as usize].to_string(),
            RowId::CharHat => people::HAT_NAMES[o.hat as usize].to_string(),
            RowId::CharHair => people::HAIR_NAMES[o.hair as usize].to_string(),
            RowId::CharBeard => if o.body == people::BODY_CLASSIC { "-".to_string() } else { people::BEARD_NAMES[o.beard as usize].to_string() },
            RowId::CharHairColor => people::HAIR_COLOR_NAMES[o.hair_color as usize].to_string(),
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
            RowId::Mode => s.mode = s.mode.step(dir),
            RowId::Resolution => s.step_resolution(dir),
            RowId::Fullscreen => s.fullscreen = !s.fullscreen,
            RowId::VSync => s.vsync = !s.vsync,
            RowId::Msaa => {
                s.step_msaa(dir);
                if pause {
                    self.set_status("MSAA applies on next launch (save settings)", true);
                }
            }
            RowId::Sound => s.sound = !s.sound,
            RowId::Volume => s.volume = (s.volume + dir * 5).max(0).min(100),
            RowId::Sensitivity => s.sensitivity = (s.sensitivity + dir * 5).max(25).min(250),
            RowId::ViewDistance => s.view_distance = (s.view_distance + dir * 2).max(4).min(self.max_view),
            RowId::Clouds => {
                s.clouds = !s.clouds;
                if pause {
                    self.set_status("Clouds apply on next launch", true);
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
            RowId::BtnLaunch => self.launch(s, save_path),
            RowId::BtnServers => {
                self.open_servers(s);
                MenuAction::None
            }
            RowId::ServerAt(i) => {
                self.choose(i as usize, s);
                MenuAction::None
            }
            RowId::BtnJoin => self.join(s, save_path),
            RowId::BtnServersBack => {
                self.close_servers();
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
                    None => self.set_status("Saving disabled (FANG_SETTINGS=none)", false),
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
                self.set_status("Randomized look", true);
                self.log_msg(&format!("random outfit {}", s.outfit.summary()));
                MenuAction::SettingsChanged
            }
            RowId::BtnCharBack => {
                self.char_page = false;
                self.tab = 2;
                self.selected = 7;
                self.dragging = None;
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
        if !self.char_page {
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
        let rows = self.rows(s);
        if self.selected >= rows.len() {
            self.selected = 0;
        }
        let layout = self.layout(frame_w, frame_h, rows.len());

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
                self.close_servers();
                return MenuAction::None;
            }
            if self.char_page {
                self.char_page = false;
                self.tab = 2;
                self.selected = 7;
                self.dragging = None;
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
        if pressed & KEY_TAB != 0 && !self.char_page && !self.servers_page {
            self.tab = (self.tab + 1) % 3;
            self.selected = 0;
            self.dragging = None;
            self.log_msg(&format!("tab {}", tab_names(self.kind)[self.tab]));
            return MenuAction::None;
        }
        if pressed & KEY_UP != 0 {
            self.selected = if self.selected == 0 { rows.len() - 1 } else { self.selected - 1 };
        }
        if pressed & KEY_DOWN != 0 {
            self.selected = (self.selected + 1) % rows.len();
        }
        let cur_id = rows[self.selected];
        if pressed & KEY_LEFT != 0 && self.step_row(cur_id, -1, s) {
            return MenuAction::SettingsChanged;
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
            if !self.char_page && !self.servers_page {
                if let Some(t) = layout.tab_at(cx, cy) {
                    if t != self.tab {
                        self.tab = t;
                        self.selected = 0;
                        self.dragging = None;
                        self.log_msg(&format!("tab {}", tab_names(self.kind)[self.tab]));
                    }
                    return MenuAction::None;
                }
            }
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
                let dir = if cx < layout.ctrl_x + layout.ctrl_w / 2 && cx >= layout.ctrl_x { -1 } else { 1 };
                if self.step_row(id, dir, s) {
                    return MenuAction::SettingsChanged;
                }
            }
        }
        MenuAction::None
    }

    pub fn draw(&self, gpu: &mut Gpu, s: &Settings) {
        let rows = self.rows(s);
        let docked = self.char_page && self.kind == MenuKind::Pause;
        let l = self.layout(gpu.width(), gpu.height(), rows.len());
        let look = gpu.look_on();

        // Backdrop
        let dim = if self.kind == MenuKind::Launcher { 1.0 } else if docked { 0.22 } else { 0.58 };
        box_fill(gpu, look, 0, 0, l.w, l.h, BACKDROP, dim);
        if self.kind == MenuKind::Launcher && !look {
            // Subtle horizontal bands on the launcher canvas
            box_fill(gpu, look, 0, 0, l.w, l.h / 3, Color::rgb(12, 18, 26), 1.0);
            box_fill(gpu, look, 0, l.h * 2 / 3, l.w, l.h - l.h * 2 / 3, Color::rgb(6, 9, 13), 1.0);
        }

        // Main panel + border + header
        box_fill(gpu, look, l.panel.x, l.panel.y, l.panel.w, l.panel.h, PANEL_BG, 0.92);
        box_outline(gpu, look, l.panel, PANEL_BORDER, 2);
        box_fill(gpu, look, l.panel.x + 2, l.panel.y + 2, l.panel.w - 4, l.header_h - 2, HEADER_BG, 0.95);
        box_fill(gpu, look, l.panel.x, l.panel.y + l.header_h, l.panel.w, 2, TAB_ACTIVE, 0.9);

        let title = if self.servers_page {
            "SERVERS"
        } else if self.char_page {
            "CHARACTER"
        } else if self.kind == MenuKind::Launcher {
            "FANG ENGINE"
        } else {
            "PAUSED"
        };
        let subtitle = if self.servers_page {
            "CHOOSE ONE, THE PASSWORD, JOIN"
        } else if self.char_page {
            "OUTFIT, BACKPACK, APPEARANCE"
        } else if self.kind == MenuKind::Launcher {
            s.mode.description()
        } else {
            "SETTINGS & CONTROLS"
        };
        // (the list's header may be lower than the others')
        let (title_y, subtitle_y) = if self.servers_page { (l.header_h * 14 / 74, l.header_h * 48 / 74) } else { ((14.0 * l.u) as i32, (48.0 * l.u) as i32) };
        draw_centered(gpu, look, l.panel.x + l.panel.w / 2, l.panel.y + title_y, l.title_scale, TEXT_WHITE, title);
        draw_centered(gpu, look, l.panel.x + l.panel.w / 2, l.panel.y + subtitle_y, l.small, TEXT_ACCENT, subtitle);

        // Tabs
        if !self.char_page && !self.servers_page {
            let names = tab_names(self.kind);
            for i in 0..3 {
                let tr = l.tab_rect(i);
                let active = i == self.tab;
                box_fill(gpu, look, tr.x, tr.y, tr.w, tr.h, if active { TAB_ACTIVE } else { TAB_IDLE }, 0.95);
                if active {
                    box_fill(gpu, look, tr.x, tr.y + tr.h - 2, tr.w, 2, TEXT_ACCENT, 1.0);
                }
                let ty = tr.y + (tr.h - 7 * l.text) / 2;
                draw_centered(gpu, look, tr.x + tr.w / 2, ty, l.text, if active { TEXT_WHITE } else { TEXT_GREY }, names[i]);
            }
        }

        if self.char_page {
            self.draw_portrait(gpu, look, &l, s);
        }

        // Rows
        for i in 0..rows.len() {
            let id = rows[i];
            let r = l.row_rect(i);
            let sel = i == self.selected;
            let ty = r.y + (r.h - 7 * l.text) / 2;
            if is_button(id) {
                let is_primary = id == RowId::BtnLaunch || id == RowId::BtnResume || id == RowId::BtnServers || id == RowId::BtnJoin;
                let is_danger = id == RowId::BtnQuit;
                let bg = if is_primary {
                    if sel { BTN_PRIMARY_SEL } else { BTN_PRIMARY }
                } else if is_danger {
                    if sel { BTN_DANGER_SEL } else { BTN_DANGER }
                } else if sel {
                    ROW_SEL
                } else {
                    TAB_IDLE
                };
                box_fill(gpu, look, r.x, r.y, r.w, r.h, bg, 0.95);
                if sel {
                    box_outline(gpu, look, r, TEXT_WHITE, 1);
                }
                draw_centered(gpu, look, r.x + r.w / 2, ty, l.text, TEXT_WHITE, self.row_label(id));
                continue;
            }
            box_fill(gpu, look, r.x, r.y, r.w, r.h, if sel { ROW_SEL } else { ROW_IDLE }, if sel { 0.92 } else { 0.72 });
            if sel {
                box_fill(gpu, look, r.x, r.y, 3, r.h, TEXT_ACCENT, 1.0);
            }
            if let RowId::ServerAt(i) = id {
                self.draw_server(gpu, look, &l, r, ty, sel, i as usize, s);
                continue;
            }
            let label = self.row_label(id);
            draw_text(gpu, look, r.x + (12.0 * l.u) as i32, ty, l.text, if sel { TEXT_WHITE } else { TEXT_GREY }, label);

            if is_slider(id) {
                let bar = l.slider_bar(i);
                let frac = self.slider_frac(id, s).max(0.0).min(1.0);
                box_fill(gpu, look, bar.x, bar.y, bar.w, bar.h, TRACK_BG, 1.0);
                let fw = ((bar.w as f32) * frac + 0.5) as i32;
                if fw > 0 {
                    box_fill(gpu, look, bar.x, bar.y, fw, bar.h, TRACK_FILL, 1.0);
                }
                box_outline(gpu, look, bar, if sel { TEXT_ACCENT } else { PANEL_BORDER }, 1);
                let val = self.row_value(id, s);
                let vx = bar.x + bar.w + (10.0 * l.u) as i32;
                draw_text(gpu, look, vx, ty, l.text, if sel { TEXT_WHITE } else { TEXT_ACCENT }, &val);
            } else if is_text(id) {
                // the end of it, if it is longer than the row
                let writes = self.writing == Some(id);
                let mut val = self.row_value(id, s);
                if id == RowId::Password && self.asks_none(s) {
                    val = "(none needed)".to_string();
                } else if val.is_empty() && !writes {
                    val = "(Enter to type)".to_string();
                }
                if writes {
                    val.push('_');
                }
                let room = l.panel.w - 2 * l.pad - font::text_width(label, l.text) - (40.0 * l.u) as i32;
                while font::text_width(&val, l.text) > room && val.len() > 1 {
                    val.remove(0);
                }
                let vx = r.x + r.w - (12.0 * l.u) as i32 - font::text_width(&val, l.text);
                draw_text(gpu, look, vx, ty, l.text, if sel || writes { TEXT_WHITE } else { TEXT_ACCENT }, &val);
            } else {
                let val = format!("< {} >", self.row_value(id, s));
                let vw = font::text_width(&val, l.text);
                let vx = r.x + r.w - (12.0 * l.u) as i32 - vw;
                draw_text(gpu, look, vx, ty, l.text, if sel { TEXT_WHITE } else { TEXT_ACCENT }, &val);
            }
        }

        if self.servers_page {
            // one line under the rows: what went wrong, or else the keys
            let y = l.panel.y + l.panel.h - (15.0 * l.u) as i32 - 4 * l.small;
            let cx = l.panel.x + l.panel.w / 2;
            if self.status_ttl > 0.0 && !self.status.is_empty() {
                draw_centered(gpu, look, cx, y, l.small, if self.status_good { TEXT_GOOD } else { Color::rgb(255, 110, 90) }, &self.status);
            } else {
                draw_centered(gpu, look, cx, y, l.small, TEXT_DIM, "UP/DOWN SELECT   ENTER CHOOSE   ESC BACK");
            }
            return;
        }

        // Status message + footer hints
        let foot_y = l.panel.y + l.panel.h - (36.0 * l.u) as i32;
        if self.status_ttl > 0.0 && !self.status.is_empty() {
            draw_centered(gpu, look, l.panel.x + l.panel.w / 2, foot_y - (16.0 * l.u) as i32, l.small, if self.status_good { TEXT_GOOD } else { Color::rgb(255, 110, 90) }, &self.status);
        }
        let hint = if self.char_page {
            "UP/DN   LEFT/RIGHT   ESC BACK"
        } else if self.kind == MenuKind::Launcher && self.tab == 0 && s.mode == GameMode::Online {
            "UP/DOWN SELECT   LEFT/RIGHT ADJUST   TAB SECTION   ENTER SELECT   ESC QUIT"
        } else if self.kind == MenuKind::Launcher {
            "UP/DOWN SELECT   LEFT/RIGHT ADJUST   TAB SECTION   ENTER LAUNCH   ESC QUIT"
        } else {
            "UP/DOWN SELECT   LEFT/RIGHT ADJUST   TAB SECTION   ESC RESUME"
        };
        draw_centered(gpu, look, l.panel.x + l.panel.w / 2, foot_y + (8.0 * l.u) as i32, l.small, TEXT_DIM, hint);
    }

    // Who is chosen, beside the page: the whole figure, and the head from near where there is room for both.
    fn draw_portrait(&self, gpu: &mut Gpu, look: bool, l: &Layout, s: &Settings) {
        let gap = (16.0 * l.u) as i32;
        let x = l.panel.x + l.panel.w + gap;
        let room = l.w - x - (24.0 * l.u) as i32;
        let who = match &self.portrait {
            Some(p) if room > (120.0 * l.u) as i32 => p,
            _ => return,
        };
        let box_ = Rect { x: x, y: l.panel.y, w: room.min((720.0 * l.u) as i32), h: l.panel.h };
        box_fill(gpu, look, box_.x, box_.y, box_.w, box_.h, Color::rgb(62, 72, 82), 0.95);
        box_outline(gpu, look, box_, PANEL_BORDER, 2);
        let foot = 7 * l.small + 2 * gap;
        let both = box_.w > (460.0 * l.u) as i32;
        let whole = if both { box_.w * 40 / 100 } else { box_.w };
        let inner = |x: i32, w: i32| crate::survhud::Rect { x: x + gap, y: box_.y + gap, w: w - 2 * gap, h: box_.h - gap - foot };
        who.whole(gpu, inner(box_.x, whole));
        if both {
            who.head(gpu, inner(box_.x + whole, box_.w - whole));
        }
        if self.kind == MenuKind::Pause {
            // (only survival by oneself has a next life in the same game)
            let lives = s.mode.survival();
            draw_centered(gpu, look, box_.x + box_.w / 2, box_.y + box_.h - gap - 7 * l.small, l.small, TEXT_ACCENT, if lives { "FROM YOUR NEXT LIFE ON" } else { "FROM YOUR NEXT GAME ON" });
        }
    }

    // A server's row: its name, and on the right how it stands. The chosen one has a frame and an arrow.
    fn draw_server(&self, gpu: &mut Gpu, look: bool, l: &Layout, r: Rect, ty: i32, sel: bool, i: usize, s: &Settings) {
        let list = s.online.servers();
        if i >= list.len() {
            return;
        }
        let url = &list[i];
        let chosen = *url == s.online.server;
        if chosen {
            box_outline(gpu, look, r, TEXT_GOOD, 1);
        }
        let address = url.strip_prefix("wss://").or_else(|| url.strip_prefix("ws://")).unwrap_or(url);
        let mut name = address.split('/').next().unwrap_or(address).to_string();
        let (state, color) = match self.found(url) {
            Found::Looking => ("looking ...".to_string(), TEXT_DIM),
            Found::There(sign) => {
                if !sign.title.is_empty() {
                    name = sign.title.clone();
                }
                if !sign.ours {
                    ("other version".to_string(), TEXT_DIM)
                } else if sign.players >= sign.most {
                    (format!("{}   {}/{}   full", mode_word(&sign), sign.players, sign.most), TEXT_DIM)
                } else {
                    (format!("{}   {}/{}   {:.0} ms", mode_word(&sign), sign.players, sign.most, sign.delay), TEXT_ACCENT)
                }
            }
            Found::Other => ("other version".to_string(), TEXT_DIM),
            Found::Nobody(_) => ("nobody answers".to_string(), TEXT_DIM),
        };
        let pad = (12.0 * l.u) as i32;
        let vx = r.x + r.w - pad - font::text_width(&state, l.text);
        draw_text(gpu, look, vx, ty, l.text, color, &state);
        let mut shown = format!("{}{}", if chosen { "> " } else { "  " }, name);
        while font::text_width(&shown, l.text) > vx - r.x - 2 * pad && shown.len() > 3 {
            shown.pop();
        }
        draw_text(gpu, look, r.x + pad, ty, l.text, if sel || chosen { TEXT_WHITE } else { TEXT_GREY }, &shown);
    }

    pub fn draw_loading(gpu: &mut Gpu, mode_name: &str) {
        let w = gpu.width();
        let h = gpu.height();
        let look = gpu.look_on();
        let scale = ((h as f32) / 360.0 + 0.5).max(2.0) as i32;
        let sub = ((h as f32) / 540.0 + 0.5).max(1.0) as i32;
        box_fill(gpu, look, 0, 0, w, h, BACKDROP, 1.0);
        draw_centered(gpu, look, w / 2, h / 2 - 14 * scale, scale, TEXT_WHITE, "LOADING WORLD...");
        draw_centered(gpu, look, w / 2, h / 2 + 4 * scale, sub, TEXT_ACCENT, mode_name);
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
    if b { "ON".to_string() } else { "OFF".to_string() }
}

fn box_fill(gpu: &mut Gpu, look: bool, x: i32, y: i32, w: i32, h: i32, c: Color, alpha: f32) {
    if look {
        gpu.hud_panel(x, y, w, h, c, alpha);
    } else {
        gpu.hud_rect(x, y, w, h, c);
    }
}

fn box_outline(gpu: &mut Gpu, look: bool, r: Rect, c: Color, t: i32) {
    box_fill(gpu, look, r.x, r.y, r.w, t, c, 1.0);
    box_fill(gpu, look, r.x, r.y + r.h - t, r.w, t, c, 1.0);
    box_fill(gpu, look, r.x, r.y, t, r.h, c, 1.0);
    box_fill(gpu, look, r.x + r.w - t, r.y, t, r.h, c, 1.0);
}

fn draw_text(gpu: &mut Gpu, look: bool, x: i32, y: i32, scale: i32, c: Color, text: &str) {
    if look {
        gpu.hud_label(x, y, scale, c, 1.0, text);
    } else {
        gpu.hud_text(x, y, scale, c, text);
    }
}

fn draw_centered(gpu: &mut Gpu, look: bool, cx: i32, y: i32, scale: i32, c: Color, text: &str) {
    let w = font::text_width(text, scale);
    draw_text(gpu, look, cx - w / 2, y, scale, c, text);
}
