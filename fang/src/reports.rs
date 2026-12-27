// reports - the folder in which sessions and reports are kept (docs/design/feedback.md): one for all programs and checkouts, FANG_REPORTS, else
// FangReports in the user's home. A program that keeps sessions writes into it; tools/report.sh of the FangEngine repository reads it.
//   sessions/S12/tape    what a session was given, frame by frame; the folder goes at the end of a session without a report
//   R3/report.txt        a report, with a picture and more beside it. It is written last and whole: a folder without it is none
// Making a folder is what takes its number, so two programs never share one.

pub struct Session {
    folder: String,
    pub name: String, // S12
    keep: bool,       // a report was filed or tried: the tape stays
}

// FANG_REPORT=1: sessions are written down and can be reported on.
pub fn wanted() -> bool {
    std::env::var("FANG_REPORT").map_or(false, |v| v == "1")
}

pub fn place() -> Result<String, String> {
    if let Ok(f) = std::env::var("FANG_REPORTS") {
        if f.len() > 0 {
            return Ok(f);
        }
    }
    match std::env::var("USERPROFILE").or(std::env::var("HOME")) {
        Ok(home) => Ok(format!("{}/FangReports", home)),
        Err(_) => Err("no folder: neither FANG_REPORTS nor a home is set".to_string()),
    }
}

// Makes FOLDER/<letter><n> with the first free number after the highest there is.
fn take(folder: &str, letter: char) -> Result<String, String> {
    let why = |e: std::io::Error| format!("cannot make a folder in {}: {}", folder, e);
    std::fs::create_dir_all(folder).map_err(why)?;
    let mut top: u64 = 0;
    for entry in std::fs::read_dir(folder).map_err(why)? {
        if let Ok(e) = entry {
            let name = e.file_name().to_string_lossy().to_string();
            if let Some(n) = name.strip_prefix(letter) {
                top = top.max(n.parse::<u64>().unwrap_or(0).min(999_999_999));
            }
        }
    }
    let mut last = String::new();
    for i in 1..100 {
        let name = format!("{}{}", letter, top + i);
        match std::fs::create_dir(format!("{}/{}", folder, name)) {
            Ok(()) => return Ok(name),
            Err(e) => last = why(e),
        }
    }
    Err(last)
}

impl Session {
    pub fn open(folder: &str) -> Result<Session, String> {
        let name = take(&format!("{}/sessions", folder), 'S')?;
        Ok(Session { folder: folder.to_string(), name: name, keep: false })
    }

    pub fn tape(&self) -> String {
        format!("{}/sessions/{}/tape", self.folder, self.name)
    }

    // The session has ended as it should (its tape is closed): without a report it leaves nothing, but for the copy FANG_TAPE=FILE asks for.
    pub fn close(&self) -> Result<(), String> {
        let tape = self.tape();
        if let Ok(to) = std::env::var("FANG_TAPE") {
            if to.len() > 0 {
                std::fs::read(&tape).and_then(|b| std::fs::write(&to, b)).map_err(|e| format!("{} is not copied to {}: {}", tape, to, e))?;
            }
        }
        if !self.keep && !self.named() {
            let _ = std::fs::remove_file(&tape);
            let _ = std::fs::remove_dir(format!("{}/sessions/{}", self.folder, self.name));
        }
        Ok(())
    }

    // Is there a report on this session by another way (report.sh new, while the program runs)?
    fn named(&self) -> bool {
        let line = format!("session {}", self.name);
        match self.reports() {
            Ok(all) => all.iter().any(|r| r.1.lines().any(|l| l.trim_end() == line)),
            Err(_) => true,
        }
    }

    // The name and the text of every report there is.
    pub fn reports(&self) -> Result<Vec<(String, String)>, String> {
        let mut all = Vec::new();
        for entry in std::fs::read_dir(&self.folder).map_err(|e| format!("cannot read {}: {}", self.folder, e))? {
            if let Ok(e) = entry {
                let name = e.file_name().to_string_lossy().to_string();
                if let Ok(text) = std::fs::read_to_string(self.beside(&name, "report.txt")) {
                    all.push((name, text));
                }
            }
        }
        Ok(all)
    }

    // A new report's name (R3). What goes with it is put beside it first; finish makes it one.
    pub fn begin(&mut self) -> Result<String, String> {
        self.keep = true;
        take(&self.folder, 'R')
    }

    pub fn beside(&self, report: &str, file: &str) -> String {
        format!("{}/{}/{}", self.folder, report, file)
    }

    pub fn finish(&self, report: &str, text: &str) -> Result<(), String> {
        let part = self.beside(report, "report.part");
        std::fs::write(&part, text).and_then(|_| std::fs::rename(&part, self.beside(report, "report.txt"))).map_err(|e| format!("cannot write {}: {}", part, e))
    }
}

// What the program was built from (tools/build-stamp.sh writes it beside the program).
pub fn build() -> String {
    let program = std::env::args().next().unwrap_or(String::new());
    let text = std::fs::read_to_string(format!("{}.build", program.trim_end_matches(".exe"))).unwrap_or(String::from("commit=unknown changed=unknown"));
    text.lines().next().unwrap_or("commit=unknown changed=unknown").to_string()
}

// The line of a report about the times of its last frames, in milliseconds.
pub fn times(ms: &[f64]) -> String {
    let (mut sum, mut worst, mut over) = (0.0, 0.0f64, (0, 0));
    for i in 0..ms.len() {
        sum += ms[i];
        worst = worst.max(ms[i]);
        over.0 += if ms[i] > 16.0 { 1 } else { 0 };
        over.1 += if ms[i] > 33.0 { 1 } else { 0 };
    }
    format!("times frames={} mean={:.1} worst={:.1} over16={} over33={}\n", ms.len(), sum / (ms.len().max(1) as f64), worst, over.0, over.1)
}
