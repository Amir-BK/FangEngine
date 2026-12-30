// settings - persistent configuration for worldvk's launcher and in-game settings menu.
// Saved as plain key=value lines in fang-settings.txt (or FANG_SETTINGS=path; "none" disables).
// Explicit environment variables (FANG_VK_SIZE, FANG_VK_VSYNC, FANG_SOUND_VOLUME, etc.) always override file values, for that run
// only: a save writes what the user changed, and for every other key what the file already holds. In a session started from the
// launcher FANG_RELIEF, FANG_HOUSES and FANG_CARS also win over the mode (main.rs). FANG_SURVIVAL and FANG_HARDCORE do not: there the player
// picks the mode, and the mode says whether it is survival, and which.

use fangvk::gpu::GpuOptions;
use survival::mode;
use worldlib::people::Outfit;
use worldlib::world;

use crate::online::Wishes;

pub const DEFAULT_SETTINGS_FILE: &str = "fang-settings.txt";
pub const WINDOW_MOUSE_SENS: f32 = 0.0025; // base radians per window pixel at 100% sensitivity

pub const RESOLUTIONS: [(i32, i32, &str); 7] = [
    (0, 0, "Native"),
    (800, 600, "800x600"),
    (1280, 720, "1280x720"),
    (1600, 900, "1600x900"),
    (1920, 1080, "1920x1080"),
    (2560, 1440, "2560x1440"),
    (3840, 2160, "3840x2160"),
];

pub const MSAA_LEVELS: [u32; 4] = [1, 2, 4, 8];
pub const RENDER_SCALES: [i32; 5] = [100, 85, 75, 67, 50]; // hundredths of the frame's width and height the scene is drawn at

pub const TIME_PRESETS: [(&str, &str); 5] = [
    ("Default", ""),
    ("Morning 08:00", "08:00"),
    ("Noon 12:00", "12:00"),
    ("Dusk 19:30", "19:30"),
    ("Night 22:30", "22:30"),
];

#[derive(Clone, Copy, PartialEq)]
pub enum GameMode {
    Survival, // arcade (survival's mode.rs)
    Hardcore,
    Airlift,
    Squad,
    Flight,
    Sandbox,
    Onslaught,
    Online,
    TestMap, // worldlib's testmap.rs
    Royale,  // worldlib's royale.rs
    ZombieRoyale, // the same with zombies
}

impl GameMode {
    pub fn name(&self) -> &'static str {
        match self {
            GameMode::Survival => mode::ARCADE.name,
            GameMode::Hardcore => mode::HARDCORE.name,
            GameMode::Airlift => "Airlift",
            GameMode::Squad => "Squad",
            GameMode::Flight => "Flight",
            GameMode::Sandbox => "Sandbox",
            GameMode::Onslaught => "Onslaught",
            GameMode::Online => "Online",
            GameMode::TestMap => "Test Map",
            GameMode::Royale => mode::ROYALE.name,
            GameMode::ZombieRoyale => mode::ZOMBIE_ROYALE.name,
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            GameMode::Survival => "Hordes, brutes, supply crates, a pack every night",
            GameMode::Hardcore => "Slow and quiet: they come for what they see and hear",
            GameMode::Airlift => "Fly supplies between walled colonies on little fuel",
            GameMode::Squad => "Four against a walled base, in turns: bring the captive out",
            GameMode::Flight => "Airfield start beside the An-2 with air traffic",
            GameMode::Sandbox => "Open procedural world with cars, houses, and birds",
            GameMode::Onslaught => "A gun, cards at every level, and a horde that breaks houses",
            GameMode::Online => "Walk the island together with other players",
            GameMode::TestMap => "A small island with every vehicle and item, no zombies",
            GameMode::Royale => "Jump over an island with 19 bots: the last one alive wins",
            GameMode::ZombieRoyale => "Battle Royale among the dead: every shot calls them",
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            GameMode::Survival => "survival",
            GameMode::Hardcore => mode::HARDCORE.key,
            GameMode::Airlift => "airlift",
            GameMode::Squad => mode::SQUAD.key,
            GameMode::Flight => "flight",
            GameMode::Sandbox => "sandbox",
            GameMode::Onslaught => "onslaught",
            GameMode::Online => "online",
            GameMode::TestMap => "testmap",
            GameMode::Royale => mode::ROYALE.key,
            GameMode::ZombieRoyale => mode::ZOMBIE_ROYALE.key,
        }
    }

    // One of the ways to play the survival game?
    pub fn survival(&self) -> bool {
        *self == GameMode::Survival || *self == GameMode::Hardcore || *self == GameMode::Airlift || *self == GameMode::Squad || *self == GameMode::TestMap || self.royale()
    }

    // Rounds of last one standing?
    pub fn royale(&self) -> bool {
        *self == GameMode::Royale || *self == GameMode::ZombieRoyale
    }

    pub fn from_key(s: &str) -> Option<GameMode> {
        let t = s.trim();
        if t == "survival" {
            Some(GameMode::Survival)
        } else if t == mode::HARDCORE.key {
            Some(GameMode::Hardcore)
        } else if t == "airlift" {
            Some(GameMode::Airlift)
        } else if t == mode::SQUAD.key {
            Some(GameMode::Squad)
        } else if t == "flight" {
            Some(GameMode::Flight)
        } else if t == "sandbox" {
            Some(GameMode::Sandbox)
        } else if t == "onslaught" {
            Some(GameMode::Onslaught)
        } else if t == "online" {
            Some(GameMode::Online)
        } else if t == "testmap" {
            Some(GameMode::TestMap)
        } else if t == mode::ROYALE.key {
            Some(GameMode::Royale)
        } else if t == mode::ZOMBIE_ROYALE.key {
            Some(GameMode::ZombieRoyale)
        } else {
            None
        }
    }
}

#[derive(Clone)]
pub struct Settings {
    pub mode: GameMode,
    pub width: i32,  // 0 means native / follow window
    pub height: i32, // 0 means native / follow window
    pub fullscreen: bool,
    pub vsync: bool,
    pub msaa: u32,
    pub scale: i32, // Gpu::set_render_scale
    pub sound: bool,
    pub volume: i32,        // 0..=100
    pub sensitivity: i32,   // 25..=250 (percent of WINDOW_MOUSE_SENS)
    pub view_distance: i32, // 4..=48 chunks
    pub look: bool,
    pub clouds: bool,
    pub ao: bool,
    pub bloom: bool,
    pub grade: bool,
    pub far_terrain: bool,
    pub old_organic: bool, // only read, from the line of a session recorded while towns were a choice (tape::old_towns)
    pub dash: bool,
    pub debug_hud: bool,
    pub time_preset: usize,
    pub ballistics: Option<bool>, // on or off; None: as the way to play has it (survival's mode.rs)
    pub markers: Option<bool>, // the map's markers in the world too, on or off; None: as the way to play has it (mode.rs)
    pub blueprints: bool, // houses are made fast with blueprints (mode.rs, blueprint_build), in every way to play
    pub from_launcher: bool,
    pub outfit: Outfit,
    file: Vec<String>,  // the lines the settings file holds (the launcher's default where it has none)
    start: Vec<String>, // the lines of the values as the session, or the last save, began
    pub online: Wishes, // in a file of its own, and not in line(): a tape or a report must not have the player's key
}

fn env_is_one(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => v.trim() == "1",
        Err(_) => false,
    }
}

// What the full game has, on unless its switch is 0. No way to play sets these: they are for checks, which look at one thing at a time, and
// FANG_PLAIN=1 turns off all that are not set to 1: the small plain world the first pictures were made of. A tape has all of them (tape.rs).
pub const FULL: [&str; 15] = ["FANG_ARMS", "FANG_BIKES", "FANG_CARS", "FANG_FLOW", "FANG_HOUSES", "FANG_LARGE_TOWNS", "FANG_NPCS", "FANG_RELIEF", "FANG_RIVERS", "FANG_ROADS", "FANG_SEA", "FANG_SIGHTS", "FANG_VK_CLOUDS", "FANG_VK_FAR", "FANG_VK_LOOK"];

// Is this one of FULL on? `before`: what it was without its switch when they were off by default. A tape of that time does not have it.
pub fn full(name: &str, before: bool) -> bool {
    if let Ok(v) = std::env::var(name) {
        if let Some(on) = parse_bool(&v) {
            return on;
        }
    }
    if env_is_one("FANG_PLAIN") {
        false
    } else if std::env::var("FANG_TAPE_PLAY").is_ok() {
        before
    } else {
        true
    }
}

// Whether bullets fly, where the setting and the mode have no say: FANG_BALLISTICS=0|1; and not on a tape of the time before they could, which has
// no FANG_SIGHTS either (every tape since has it, 1 or 0).
pub fn ballistics_told() -> Option<bool> {
    if let Ok(v) = std::env::var("FANG_BALLISTICS") {
        if let Some(on) = parse_bool(&v) {
            return Some(on);
        }
    }
    if std::env::var("FANG_TAPE_PLAY").is_ok() && std::env::var("FANG_SIGHTS").is_err() {
        return Some(false);
    }
    None
}

// FANG_WEATHER, or `auto` where the full game has its weather: not with FANG_PLAIN=1, and not on a tape that does not say so (one from before).
pub fn weather() -> Option<String> {
    if let Ok(v) = std::env::var("FANG_WEATHER") {
        return Some(v.trim().to_string());
    }
    if env_is_one("FANG_PLAIN") || std::env::var("FANG_TAPE_PLAY").is_ok() {
        return None;
    }
    Some(crate::weather::AUTO.to_string())
}

// Whether blueprints build, where the setting has no say: FANG_BLUEPRINT_BUILD=0|1.
pub fn blueprints_told() -> Option<bool> {
    std::env::var("FANG_BLUEPRINT_BUILD").ok().and_then(|v| parse_bool(&v))
}

pub fn parse_bool(v: &str) -> Option<bool> {
    let t = v.trim();
    if t == "1" || t == "true" || t == "on" || t == "yes" {
        Some(true)
    } else if t == "0" || t == "false" || t == "off" || t == "no" {
        Some(false)
    } else {
        None
    }
}

fn parse_resolution(v: &str) -> Option<(i32, i32)> {
    let t = v.trim();
    if t == "native" || t == "Native" || t == "0x0" {
        return Some((0, 0));
    }
    let parts: Vec<&str> = t.split('x').collect();
    if parts.len() == 2 {
        if let (Ok(w), Ok(h)) = (parts[0].trim().parse::<i32>(), parts[1].trim().parse::<i32>()) {
            if w >= 64 && h >= 64 && w <= 4096 && h <= 4096 {
                return Some((w, h));
            }
        }
    }
    None
}

fn clamp_msaa(m: u32) -> u32 {
    if m <= 1 {
        1
    } else if m <= 2 {
        2
    } else if m <= 4 {
        4
    } else {
        8
    }
}

pub fn settings_path(interactive: bool) -> Option<String> {
    if let Ok(v) = std::env::var("FANG_SETTINGS") {
        let t = v.trim();
        if t.is_empty() || t == "none" || t == "0" {
            return None;
        }
        return Some(t.to_string());
    }
    if interactive {
        Some(DEFAULT_SETTINGS_FILE.to_string())
    } else {
        None
    }
}

impl Settings {
    // Both baselines are the defaults too, so after "Reset defaults" a save writes the default for every key.
    pub fn launcher_defaults() -> Settings {
        let mut s = Settings {
            mode: GameMode::Survival,
            width: 1280,
            height: 720,
            fullscreen: false,
            vsync: true,
            msaa: 4,
            scale: 100,
            sound: true,
            volume: 80,
            sensitivity: 100,
            view_distance: 24,
            look: true,
            clouds: true,
            ao: true,
            bloom: true,
            grade: true,
            far_terrain: true,
            old_organic: false,
            dash: true,
            debug_hud: false,
            time_preset: 0,
            ballistics: None,
            blueprints: true,
            markers: None,
            from_launcher: true,
            outfit: Outfit::default(),
            file: Vec::new(),
            start: Vec::new(),
            online: Wishes::new(),
        };
        s.file = s.lines();
        s.start = s.lines();
        s
    }

    pub fn for_launcher(interactive: bool) -> Settings {
        let mut s = Settings::launcher_defaults();
        if let Some(path) = settings_path(interactive) {
            s.load(&path);
        }
        s.file = s.lines();
        s.from_launcher = true;
        s.look = full("FANG_VK_LOOK", true);
        s.far_terrain = full("FANG_VK_FAR", true);
        s.apply_env_overrides(false);
        s.start = s.lines();
        s
    }

    // Straight into a shared world, with what the launcher would have (FANG_ONLINE=1).
    pub fn for_online(interactive: bool) -> Settings {
        let mut s = Settings::for_launcher(interactive);
        s.mode = GameMode::Online;
        s
    }

    pub fn shared(&self) -> bool {
        self.from_launcher && self.mode == GameMode::Online
    }

    pub fn for_window(width: i32, height: i32, explicit_size: bool, interactive: bool) -> Settings {
        let far = full("FANG_VK_FAR", false);
        let mut s = Settings {
            mode: GameMode::Sandbox,
            width: if explicit_size { width } else { 0 },
            height: if explicit_size { height } else { 0 },
            fullscreen: false,
            vsync: true,
            msaa: 4,
            scale: 100,
            sound: env_is_one("FANG_VK_SOUND"),
            volume: 100,
            sensitivity: 100,
            view_distance: if far { 24 } else { 8 },
            look: full("FANG_VK_LOOK", false),
            clouds: full("FANG_VK_CLOUDS", false),
            ao: true,
            bloom: true,
            grade: true,
            far_terrain: far,
            old_organic: false,
            dash: true,
            debug_hud: false,
            time_preset: 0,
            ballistics: None,
            blueprints: true,
            markers: None,
            from_launcher: false,
            outfit: Outfit::default(),
            file: Vec::new(),
            start: Vec::new(),
            online: Wishes::new(),
        };
        let mut file = Settings::launcher_defaults();
        if let Some(path) = settings_path(interactive) {
            file.load(&path);
            let mut loaded = s.clone();
            if loaded.load(&path) {
                if !explicit_size {
                    s.width = loaded.width;
                    s.height = loaded.height;
                }
                s.fullscreen = loaded.fullscreen;
                s.vsync = loaded.vsync;
                s.msaa = loaded.msaa;
                s.scale = loaded.scale;
                s.volume = loaded.volume;
                s.sensitivity = loaded.sensitivity;
                s.dash = loaded.dash;
                s.ao = loaded.ao;
                s.bloom = loaded.bloom;
                s.grade = loaded.grade;
                s.debug_hud = loaded.debug_hud;
                s.ballistics = loaded.ballistics;
                s.blueprints = loaded.blueprints;
                s.markers = loaded.markers;
                s.outfit = loaded.outfit;
            }
        }
        s.file = file.lines();
        s.from_launcher = false;
        s.apply_env_overrides(explicit_size);
        s.start = s.lines();
        s
    }

    pub fn apply_env_overrides(&mut self, explicit_size: bool) {
        self.online.from_env();
        if explicit_size || std::env::var("FANG_VK_SIZE").is_ok() {
            if let Ok(v) = std::env::var("FANG_VK_SIZE") {
                if let Some((w, h)) = parse_resolution(&v) {
                    self.width = w;
                    self.height = h;
                }
            }
        }
        if let Ok(v) = std::env::var("FANG_VK_VSYNC") {
            if let Some(b) = parse_bool(&v) {
                self.vsync = b;
            }
        }
        if let Ok(v) = std::env::var("FANG_VK_MSAA") {
            if let Ok(m) = v.trim().parse::<u32>() {
                self.msaa = clamp_msaa(m);
            }
        }
        if let Ok(v) = std::env::var("FANG_VK_SCALE") {
            if let Ok(k) = v.trim().parse::<i32>() {
                self.scale = k.max(50).min(100);
            }
        }
        if let Ok(v) = std::env::var("FANG_VK_SOUND") {
            if let Some(b) = parse_bool(&v) {
                self.sound = b;
            }
        }
        if let Ok(v) = std::env::var("FANG_SOUND") {
            if v.trim() == "0" {
                self.sound = false;
            }
        }
        if let Ok(v) = std::env::var("FANG_SOUND_VOLUME") {
            if let Ok(f) = v.trim().parse::<f32>() {
                if f >= 0.0 {
                    self.volume = (f.min(1.0) * 100.0 + 0.5) as i32;
                }
            }
        }
        if let Ok(v) = std::env::var("FANG_VK_VIEW") {
            if let Ok(n) = v.trim().parse::<i32>() {
                self.view_distance = n.max(world::R_MIN).min(world::R_LIMIT);
            }
        }
        if let Ok(v) = std::env::var("FANG_VK_CLOUDS") {
            if let Some(b) = parse_bool(&v) {
                self.clouds = b;
            }
        }
    }

    pub fn load(&mut self, path: &str) -> bool {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(_) => {
                self.online.load(path);
                return false;
            }
        };
        self.online.load(path);
        // rows of the menu once: a file may still turn them off, which nobody could undo now
        let (look, far) = (self.look, self.far_terrain);
        self.read(&text);
        self.look = look;
        self.far_terrain = far;
        true
    }

    // All of them in one line, for a tape (tape.rs); read() takes it.
    pub fn line(&self) -> String {
        let one = |on: bool| if on { 1 } else { 0 };
        format!("launcher={};look={};far_terrain={};{}", one(self.from_launcher), one(self.look), one(self.far_terrain), self.text().replace("\n", ";"))
    }

    // Lines, or a line with semicolons between them.
    pub fn read(&mut self, text: &str) {
        for raw in text.split(|c: char| c == '\n' || c == ';') {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let eq = match line.find('=') {
                Some(i) => i,
                None => continue,
            };
            let key = line[..eq].trim();
            let val = line[(eq + 1)..].trim();
            if key == "mode" {
                if let Some(m) = GameMode::from_key(val) {
                    self.mode = m;
                }
            } else if key == "resolution" {
                if let Some((w, h)) = parse_resolution(val) {
                    self.width = w;
                    self.height = h;
                }
            } else if key == "fullscreen" {
                if let Some(b) = parse_bool(val) {
                    self.fullscreen = b;
                }
            } else if key == "vsync" {
                if let Some(b) = parse_bool(val) {
                    self.vsync = b;
                }
            } else if key == "msaa" {
                if let Ok(m) = val.parse::<u32>() {
                    self.msaa = clamp_msaa(m);
                }
            } else if key == "render_scale" {
                if let Ok(k) = val.parse::<i32>() {
                    self.scale = k.max(50).min(100);
                }
            } else if key == "sound" {
                if let Some(b) = parse_bool(val) {
                    self.sound = b;
                }
            } else if key == "volume" {
                if let Ok(n) = val.parse::<i32>() {
                    self.volume = n.max(0).min(100);
                }
            } else if key == "sensitivity" {
                if let Ok(n) = val.parse::<i32>() {
                    self.sensitivity = n.max(25).min(250);
                }
            } else if key == "view_distance" {
                if let Ok(n) = val.parse::<i32>() {
                    self.view_distance = n.max(4).min(48);
                }
            } else if key == "look" {
                if let Some(b) = parse_bool(val) {
                    self.look = b;
                }
            } else if key == "clouds" {
                if let Some(b) = parse_bool(val) {
                    self.clouds = b;
                }
            } else if key == "ao" {
                if let Some(b) = parse_bool(val) {
                    self.ao = b;
                }
            } else if key == "bloom" {
                if let Some(b) = parse_bool(val) {
                    self.bloom = b;
                }
            } else if key == "grade" {
                if let Some(b) = parse_bool(val) {
                    self.grade = b;
                }
            } else if key == "far_terrain" {
                if let Some(b) = parse_bool(val) {
                    self.far_terrain = b;
                }
            } else if key == "organic" {
                if let Some(b) = parse_bool(val) {
                    self.old_organic = b;
                }
            } else if key == "dash" {
                if let Some(b) = parse_bool(val) {
                    self.dash = b;
                }
            } else if key == "debug_hud" {
                if let Some(b) = parse_bool(val) {
                    self.debug_hud = b;
                }
            } else if key == "launcher" {
                self.from_launcher = val == "1"; // on a tape only
            } else if key == "time_preset" {
                if let Ok(n) = val.parse::<usize>() {
                    if n < TIME_PRESETS.len() {
                        self.time_preset = n;
                    }
                }
            } else if key == "ballistics" {
                if val == "mode" {
                    self.ballistics = None;
                } else if let Some(b) = parse_bool(val) {
                    self.ballistics = Some(b);
                }
            } else if key == "markers" {
                if val == "mode" {
                    self.markers = None;
                } else if let Some(b) = parse_bool(val) {
                    self.markers = Some(b);
                }
            } else if key == "blueprints" {
                if let Some(b) = parse_bool(val) {
                    self.blueprints = b;
                }
            } else if key == "outfit_top" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.top = n % worldlib::people::TOP_CHOICES; // the launcher has no "None"
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_color" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.top_color = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_pants" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.pants = n % worldlib::people::PANTS_CHOICES;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_pack" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.pack = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_hat" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.hat = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_hair" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.hair = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_hair_color" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.hair_color = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_skin" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.skin = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_body" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.body = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_beard" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.beard = n;
                    self.outfit = self.outfit.clamped();
                }
            } else if key == "outfit_eye_color" {
                if let Ok(n) = val.parse::<u8>() {
                    self.outfit.eye_color = n;
                    self.outfit = self.outfit.clamped();
                }
            }
        }
    }

    // The file's lines, one per key: a line is what a save compares and writes (the window size is one of them).
    fn lines(&self) -> Vec<String> {
        vec![
            format!("mode={}", self.mode.key()),
            format!("resolution={}", if self.width == 0 || self.height == 0 { "native".to_string() } else { format!("{}x{}", self.width, self.height) }),
            format!("fullscreen={}", if self.fullscreen { 1 } else { 0 }),
            format!("vsync={}", if self.vsync { 1 } else { 0 }),
            format!("msaa={}", self.msaa),
            format!("render_scale={}", self.scale),
            format!("sound={}", if self.sound { 1 } else { 0 }),
            format!("volume={}", self.volume),
            format!("sensitivity={}", self.sensitivity),
            format!("view_distance={}", self.view_distance),
            format!("clouds={}", if self.clouds { 1 } else { 0 }),
            format!("ao={}", if self.ao { 1 } else { 0 }),
            format!("bloom={}", if self.bloom { 1 } else { 0 }),
            format!("grade={}", if self.grade { 1 } else { 0 }),
            format!("dash={}", if self.dash { 1 } else { 0 }),
            format!("debug_hud={}", if self.debug_hud { 1 } else { 0 }),
            format!("time_preset={}", self.time_preset),
            format!("ballistics={}", match self.ballistics {
                Some(true) => "on",
                Some(false) => "off",
                None => "mode",
            }),
            format!("blueprints={}", if self.blueprints { 1 } else { 0 }),
            format!("markers={}", match self.markers {
                Some(true) => "on",
                Some(false) => "off",
                None => "mode",
            }),
            format!("outfit_top={}", self.outfit.top),
            format!("outfit_color={}", self.outfit.top_color),
            format!("outfit_pants={}", self.outfit.pants),
            format!("outfit_pack={}", self.outfit.pack),
            format!("outfit_hat={}", self.outfit.hat),
            format!("outfit_hair={}", self.outfit.hair),
            format!("outfit_hair_color={}", self.outfit.hair_color),
            format!("outfit_skin={}", self.outfit.skin),
            format!("outfit_body={}", self.outfit.body),
            format!("outfit_beard={}", self.outfit.beard),
            format!("outfit_eye_color={}", self.outfit.eye_color),
        ]
    }

    // The program is about to show the world's view radius. It differs from what was asked for either because the user changed it
    // with the keys, which counts, or only because the world holds no more, which does not.
    pub fn sync_view(&mut self, radius: i32, rmax: i32) {
        if radius != self.view_distance.max(world::R_MIN).min(rmax) {
            self.view_distance = radius;
            return;
        }
        let old = format!("view_distance={}", self.view_distance);
        self.view_distance = radius;
        for i in 0..self.start.len() {
            if self.start[i] == old {
                self.start[i] = format!("view_distance={}", radius);
            }
        }
    }

    // All the values as they are, a line each.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for line in self.lines() {
            out.push_str(&line);
            out.push_str("\n");
        }
        out
    }

    // Writes the keys the user changed since the start, and leaves the others as the file had them.
    pub fn save(&mut self, path: &str) -> Result<(), String> {
        let now = self.lines();
        let mut written: Vec<String> = Vec::new();
        let mut out = "# FangEngine settings\n".to_string();
        for i in 0..now.len() {
            let line = if now[i] != self.start[i] { now[i].clone() } else { self.file[i].clone() };
            out.push_str(&line);
            out.push_str("\n");
            written.push(line);
        }
        match std::fs::write(path, out) {
            Ok(()) => {
                self.file = written;
                self.start = now;
                self.online.save(path)
            }
            Err(e) => Err(format!("cannot write {}: {}", path, e)),
        }
    }

    // Writes only whether the window fills the screen, into the file as it is: what else was changed or reset since the last save stays unsaved.
    pub fn save_fullscreen(&mut self, path: &str, full: bool) -> Result<(), String> {
        let line = format!("fullscreen={}", if full { 1 } else { 0 });
        for i in 0..self.file.len() {
            if self.file[i].starts_with("fullscreen=") {
                self.file[i] = line.clone();
                self.start[i] = line.clone();
            }
        }
        let old = std::fs::read_to_string(path).unwrap_or_else(|_| format!("# FangEngine settings\n{}\n", self.file.join("\n")));
        let mut out = String::new();
        for kept in old.lines() {
            if !kept.trim().starts_with("fullscreen=") {
                out.push_str(kept);
                out.push_str("\n");
            }
        }
        out.push_str(&line);
        out.push_str("\n");
        std::fs::write(path, out).map_err(|e| format!("cannot write {}: {}", path, e))
    }

    pub fn gpu_options(&self) -> GpuOptions {
        GpuOptions {
            look: Some(self.look),
            clouds: Some(self.clouds),
            msaa: Some(self.msaa),
            ao: Some(self.ao),
            bloom: Some(self.bloom),
            grade: Some(self.grade),
            scale: Some(self.scale),
            reserve_blocks: None,
        }
    }

    pub fn volume_f32(&self) -> f32 {
        (self.volume.max(0).min(100) as f32) / 100.0
    }

    pub fn mouse_sens(&self) -> f32 {
        WINDOW_MOUSE_SENS * (self.sensitivity.max(25).min(250) as f32) / 100.0
    }

    pub fn window_size(&self) -> (i32, i32) {
        if self.width >= 64 && self.height >= 64 {
            (self.width, self.height)
        } else {
            (1280, 720)
        }
    }

    pub fn res_label(&self) -> String {
        if self.width == 0 || self.height == 0 {
            "Native".to_string()
        } else {
            format!("{}x{}", self.width, self.height)
        }
    }

    pub fn step_resolution(&mut self, dir: i32) {
        let mut idx: i32 = 2; // 1280x720 fallback if custom size
        for i in 0..RESOLUTIONS.len() {
            if RESOLUTIONS[i].0 == self.width && RESOLUTIONS[i].1 == self.height {
                idx = i as i32;
                break;
            }
        }
        let n = RESOLUTIONS.len() as i32;
        let next = ((idx + dir) % n + n) % n;
        self.width = RESOLUTIONS[next as usize].0;
        self.height = RESOLUTIONS[next as usize].1;
    }

    pub fn step_msaa(&mut self, dir: i32) {
        let mut idx: i32 = 2;
        for i in 0..MSAA_LEVELS.len() {
            if MSAA_LEVELS[i] == self.msaa {
                idx = i as i32;
                break;
            }
        }
        let n = MSAA_LEVELS.len() as i32;
        let next = ((idx + dir) % n + n) % n;
        self.msaa = MSAA_LEVELS[next as usize];
    }

    pub fn step_scale(&mut self, dir: i32) {
        let n = RENDER_SCALES.len() as i32;
        let at = RENDER_SCALES.iter().position(|k| *k <= self.scale).unwrap_or(0) as i32;
        self.scale = RENDER_SCALES[(((at + dir) % n + n) % n) as usize];
    }

    pub fn step_time_preset(&mut self, dir: i32) {
        let n = TIME_PRESETS.len() as i32;
        let next = (((self.time_preset as i32) + dir) % n + n) % n;
        self.time_preset = next as usize;
    }

    // (every way to play has them, so what nobody has touched reads as on, and there are two steps, not three)
    pub fn markers_shown(&self) -> bool {
        self.markers.unwrap_or(true)
    }

    pub fn step_ballistics(&mut self, dir: i32) {
        let at = match self.ballistics {
            None => 0,
            Some(true) => 1,
            Some(false) => 2,
        };
        self.ballistics = match (at + dir + 3) % 3 {
            0 => None,
            1 => Some(true),
            _ => Some(false),
        };
    }

    // What this session has: ballistics_told, else the setting; None: as the mode has it.
    pub fn ballistics_now(&self) -> Option<bool> {
        ballistics_told().or(self.ballistics)
    }

    pub fn blueprints_now(&self) -> bool {
        blueprints_told().unwrap_or(self.blueprints)
    }

    pub fn time_preset_value(&self) -> &'static str {
        TIME_PRESETS[self.time_preset.min(TIME_PRESETS.len() - 1)].1
    }

    pub fn time_preset_label(&self) -> &'static str {
        TIME_PRESETS[self.time_preset.min(TIME_PRESETS.len() - 1)].0
    }

    pub fn summary(&self) -> String {
        format!(
            "mode={} res={} fs={} vsync={} msaa={} scale={} sound={} vol={} sens={} view={} look={} clouds={} ao={} bloom={} grade={} far={} dash={}",
            self.mode.key(),
            self.res_label(),
            if self.fullscreen { 1 } else { 0 },
            if self.vsync { 1 } else { 0 },
            self.msaa,
            self.scale,
            if self.sound { 1 } else { 0 },
            self.volume,
            self.sensitivity,
            self.view_distance,
            if self.look { 1 } else { 0 },
            if self.clouds { 1 } else { 0 },
            if self.ao { 1 } else { 0 },
            if self.bloom { 1 } else { 0 },
            if self.grade { 1 } else { 0 },
            if self.far_terrain { 1 } else { 0 },
            if self.dash { 1 } else { 0 }
        )
    }
}
