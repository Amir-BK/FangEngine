// fangvk::load - how busy the machine's processors are, and with this program: what else runs is what is left. In a browser: nothing.
// (On Windows the work inside WSL counts for the machine; inside WSL only the work of the distributions is seen.)

pub struct Load {
    last: Option<[u64; 3]>,
}

impl Load {
    pub fn new() -> Load {
        Load { last: times() }
    }

    // Since the last call, in percent of all processors together: everything, and this program.
    pub fn step(&mut self) -> Option<(u32, u32)> {
        let now = times();
        let was = self.last;
        self.last = now;
        let (a, b) = (was?, now?);
        let all = b[0].saturating_sub(a[0]);
        if all == 0 {
            return None;
        }
        let share = |n: u64| ((100 * n + all / 2) / all).min(100) as u32;
        Some((share(b[1].saturating_sub(a[1])), share(b[2].saturating_sub(a[2]))))
    }
}

// The time all processors have been there, the part they were busy, and the part this program had; in one unit.
#[cfg(windows)]
fn times() -> Option<[u64; 3]> {
    use crate::win32::{GetCurrentProcess, GetProcessTimes, GetSystemTimes};
    let (mut idle, mut kernel, mut user) = (0u64, 0u64, 0u64);
    let (mut made, mut gone, mut own_kernel, mut own_user) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: a FILETIME is two u32, low part first: a u64 on x86-64; the handle is the pseudo handle of this process
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 && GetProcessTimes(GetCurrentProcess(), &mut made, &mut gone, &mut own_kernel, &mut own_user) != 0 };
    if !ok {
        return None;
    }
    let all = kernel + user; // (the kernel's has the idle time in it)
    Some([all, all.saturating_sub(idle), own_kernel + own_user])
}

#[cfg(not(any(windows, target_arch = "wasm32")))]
fn times() -> Option<[u64; 3]> {
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    let mut all: u64 = 0;
    let mut idle: u64 = 0;
    // cpu user nice system idle iowait irq softirq steal (guest: in user already)
    for (i, w) in stat.lines().next()?.split_whitespace().skip(1).take(8).enumerate() {
        let n = w.parse::<u64>().ok()?;
        all += n;
        if i == 3 || i == 4 {
            idle += n;
        }
    }
    let own = std::fs::read_to_string("/proc/self/stat").ok()?;
    let rest = &own[own.rfind(')')? + 1..]; // the name may have spaces
    let mut used: u64 = 0;
    for w in rest.split_whitespace().skip(11).take(2) {
        used += w.parse::<u64>().ok()?;
    }
    Some([all, all - idle, used])
}

#[cfg(target_arch = "wasm32")]
fn times() -> Option<[u64; 3]> {
    None
}
