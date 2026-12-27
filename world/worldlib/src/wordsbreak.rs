// wordsbreak - the console's words that make things come down or break: a tree (`fell`), a house (`raze`), its roof (`hole`), a car (`wreck`).

use fang::math::{cos, sin};
use survival::{breaking, collapse, timber};

use crate::game::Game;
use crate::roofs::{may_open, RoofHole};
use crate::ruins::{stuff_of, LANDED};
use crate::town;

impl Game {
    // The console's word `hole`: one in the roof over X Y, or in the middle of that of the house one looks at.
    pub fn hole_word(&mut self, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let say = "hole X Y (turn D, long L, wide W)".to_string();
        let mut at: Vec<f64> = Vec::new();
        let (mut turn, mut long, mut wide) = (0.0, 90.0, 28.0);
        let mut w = arg.split_whitespace();
        while let Some(word) = w.next() {
            let named = word == "turn" || word == "long" || word == "wide";
            let v = match if named { w.next().unwrap_or("") } else { word }.parse::<f64>() {
                Ok(v) => v,
                Err(_) => return say,
            };
            match word {
                "turn" => turn = v,
                "long" => long = v,
                "wide" => wide = v,
                _ => at.push(v),
            }
        }
        let house = if at.len() == 2 { self.world.house_near(at[0], at[1], 900.0) } else { self.world.house_met(eye, dir, 4000.0) };
        let s = match house {
            Some(s) => s,
            None => return "no house there".to_string(),
        };
        let (x, y) = if at.len() == 2 { (at[0], at[1]) } else { town::house_centre(&s) };
        if !may_open(&s) {
            return "that roof holds".to_string();
        }
        let t = (turn * 0.017453292519943295) as f32;
        if self.world.open_roof(&s, RoofHole::new(&s, x, y, sin(t) as f64, -cos(t) as f64, long, wide)) {
            "a hole in the roof".to_string()
        } else {
            "not there".to_string()
        }
    }

    // The console's word `fell`: the tree one looks at (from `eye` the way `dir`), or the nearest to X Y; it falls away from the eye, or to the compass
    // bearing after `turn`. For pictures: `notch P` only takes P hundredths of its strength (in survival); with `less K ...` it lies at once, without its
    // lengths K (from 0), and with `breaks K ...` it lies at once and is broken before them; with `snaps K` it breaks before K when it comes down (0: not
    // at all).
    pub fn fell_word(&mut self, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let usage = "fell, fell X Y, fell X Y turn DEGREES (notch PERCENT, less LENGTH ..., breaks LENGTH ..., snaps LENGTH, burnt)".to_string();
        let mut at: Vec<f64> = Vec::new();
        let mut turn: Vec<f64> = Vec::new();
        let mut notch: Vec<f64> = Vec::new();
        let mut less: Vec<f64> = Vec::new();
        let mut breaks: Vec<f64> = Vec::new();
        let mut snaps: Vec<f64> = Vec::new();
        let mut lies = false;
        let mut burnt = false; // it has burnt: black and bare, as after a fire
        let mut group = 0;
        for w in arg.split_whitespace() {
            match w {
                "burnt" => burnt = true,
                "turn" => group = 1,
                "notch" => group = 2,
                "less" => {
                    group = 3;
                    lies = true;
                }
                "breaks" => {
                    group = 4;
                    lies = true;
                }
                "snaps" => group = 5,
                _ => {
                    let v = match w.parse::<f64>() {
                        Ok(v) => v,
                        Err(_) => return usage,
                    };
                    match group {
                        0 => at.push(v),
                        1 => turn.push(v),
                        2 => notch.push(v),
                        3 => less.push(v),
                        4 => breaks.push(v),
                        _ => snaps.push(v),
                    }
                }
            }
        }
        if at.len() == 1 || at.len() > 2 || turn.len() > 1 || notch.len() > 1 || snaps.len() > 1 {
            return usage;
        }
        let tree = if at.len() == 2 { self.world.tree_near(at[0], at[1], 400.0) } else { self.world.tree_met(eye, dir, 3000.0) };
        let o = match tree {
            Some(o) => o,
            None => return "no tree there".to_string(),
        };
        let way = if turn.len() == 1 {
            let a = (turn[0] * 0.017453292519943295) as f32;
            (sin(a) as f64, -(cos(a) as f64))
        } else {
            let (dx, dy) = (o.x - eye[0], o.y - eye[1]);
            let far = (dx * dx + dy * dy).sqrt().max(1.0e-6);
            (dx / far, dy / far)
        };
        if notch.len() == 1 {
            return match self.survival.as_mut() {
                Some(s) => {
                    s.notch(&o, way, 20.0, 1.0 - (notch[0] * 0.01).max(0.0).min(0.99));
                    "it has a notch".to_string()
                }
                None => "only in survival".to_string(),
            };
        }
        if !self.world.fell_tree(&o, way, 20.0, (eye[0], eye[1])) {
            return "this world takes no more changes".to_string();
        }
        let last = self.world.logs.list.len() - 1;
        let l = &mut self.world.logs.list[last];
        l.burnt = burnt;
        // (the lengths a word names are those a tree of this height has)
        if snaps.len() == 1 || lies {
            l.snaps = 0;
            l.n = timber::lengths(l.high);
            l.end = l.n;
        }
        let is_length = |k: f64| k >= 0.0 && k < l.n as f64;
        if snaps.len() == 1 && is_length(snaps[0]) {
            l.snaps = snaps[0] as u8;
        }
        if lies {
            for k in less.iter().filter(|k| is_length(**k)) {
                l.gone |= 1 << (*k as u16);
            }
            breaks.retain(|k| is_length(*k));
            l.snaps = 0;
            self.world.lay_down(last);
            for k in breaks {
                let i = self.world.logs.list.len() - 1;
                if self.world.break_log(i, k as u8) {
                    self.world.logs.list[i + 1].snaps = 0;
                    self.world.lay_down(i);
                    self.world.lay_down(i + 1);
                }
            }
            self.world.logs.touch();
        }
        format!("a tree of {} m falls", ((o.crown_top.max(o.top) - o.z0) * 0.03).round() as i64)
    }

    // The console's word `raze`: the house one looks at (from `eye` the way `dir`), or the nearest to X Y, comes down. `cracks`: with its seconds of warning.
    // `lies`: it is rubble at once.
    pub fn raze_word(&mut self, arg: &str, eye: [f64; 3], dir: [f64; 3]) -> String {
        let mut at: Vec<f64> = Vec::new();
        let (mut cracks, mut lies) = (false, false);
        let mut burnt: Option<f64> = None; // how much of it has burnt
        let mut told = false; // the next number is that
        for w in arg.split_whitespace() {
            match w {
                "cracks" => cracks = true,
                "lies" => lies = true,
                "burnt" => {
                    burnt = Some(1.0);
                    told = true;
                }
                _ => match w.parse::<f64>() {
                    Ok(v) if told => {
                        burnt = Some(v.max(0.0).min(1.0));
                        told = false;
                    }
                    Ok(v) => at.push(v),
                    Err(_) => return "raze, raze X Y (cracks, lies, burnt SHARE)".to_string(),
                },
            }
        }
        let house = if at.len() == 2 { self.world.house_near(at[0], at[1], 900.0) } else { self.world.house_met(eye, dir, 4000.0) };
        let s = match house {
            Some(s) => s,
            None => return "no house there".to_string(),
        };
        if stuff_of(&s).is_none() {
            return "that one stands for good".to_string();
        }
        if cracks {
            return if self.world.crack(&s, collapse::CRACKS) { "it cracks".to_string() } else { "this world takes no more changes".to_string() };
        }
        if !self.world.raze(&s, (eye[0], eye[1])) {
            return "this world takes no more changes".to_string();
        }
        if let Some(share) = burnt {
            let last = self.world.ruins.list.len() - 1;
            self.world.ruins.list[last].burnt = share;
        }
        if lies {
            let last = self.world.ruins.list.len() - 1;
            self.world.ruins.list[last].age = collapse::TAKES;
            self.world.ruins.list[last].told = LANDED;
        }
        let what = if stuff_of(&s) == Some(breaking::SIDING) { "wooden " } else { "" };
        format!("a {}house of {} x {} m comes down", what, (s.w * 0.03).round() as i64, (s.d * 0.03).round() as i64)
    }

    // The console's word `wreck`: the standing car nearest to X Y, or without them the driven one, is PERCENT whole; at 0, SECONDS after
    // its engine died.
    pub fn wreck_word(&mut self, arg: &str) -> String {
        const SAYS: &str = "wreck PERCENT, or wreck X Y PERCENT (and at 0: the seconds it has burnt)";
        let mut v: Vec<f64> = Vec::new();
        for w in arg.split_whitespace() {
            match w.parse::<f64>() {
                Ok(n) => v.push(n),
                Err(_) => return SAYS.to_string(),
            }
        }
        let cars = match self.cars.as_mut() {
            Some(c) => c,
            None => return "no cars here".to_string(),
        };
        let driven = cars.driven.map(|d| (d.state.x, d.state.y));
        let (at, part, dead) = match (v.len(), driven) {
            (1, Some(at)) => (Some(at), v[0], 0.0),
            (3, _) | (4, _) => (cars.nearest(v[0], v[1]), v[2], if v.len() == 4 { v[3] } else { 0.0 }),
            _ => return SAYS.to_string(),
        };
        match at {
            Some(at) if cars.set_whole(&mut self.world, at.0, at.1, part / 100.0, dead) => format!("the car at {} {} is {} of 100 whole", at.0 as i64, at.1 as i64, part as i64),
            _ => "no car there that can be harmed".to_string(),
        }
    }

    // `dive [heli] X Y HEADING [UP] [SPEED] [FROM]`: the aeroplane comes flying at (x, y) from so many metres off, `up` metres over the ground, with nobody in it but the
    // player who is aboard.
    pub fn dive_word(&mut self, arg: &str) -> String {
        let v: Vec<f64> = arg.split_whitespace().filter_map(|w| w.parse::<f64>().ok()).collect();
        let rotor = arg.starts_with("heli");
        if v.len() < 3 || self.survival.is_none() || self.led.is_some() {
            return "dive [heli] X Y HEADING [METRES UP] [METRES A SECOND] [FROM METRES OFF] (only in survival)".to_string();
        }
        let ground = self.world.footing(v[0], v[1]);
        let up = v.get(3).copied().unwrap_or(4.0);
        let speed = v.get(4).copied().unwrap_or(42.0).max(20.0).min(75.0);
        match self.flight.as_mut() {
            Some(f) => {
                f.sent(rotor, v[0], v[1], ground, v[2].to_radians() as f32, up, v.get(5).copied().unwrap_or(90.0), speed as f32);
                "it comes".to_string()
            }
            None => "no aircraft here".to_string(),
        }
    }
}
