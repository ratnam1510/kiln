//! Keeping a laptop running with its lid closed, while the website is on.
//!
//! Closing the lid puts a Mac to sleep no matter what `caffeinate` says. The kernel can be told not to
//! (the same switch macOS uses when an external display is attached). It needs no password, does not
//! survive a restart, and reports back whether closing the lid would still cause sleep, so kiln checks
//! instead of assuming.
//!
//! The switch is held by a small guard process that watches its pipe to kiln. However kiln ends, even
//! killed, the pipe closes and the guard puts the lid back to normal. It also lets go by itself when the
//! battery is low, when the computer is hot, or on battery with nothing to do.

use std::io::{BufRead, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// No lid to close.
    NoLid,
    /// Held off idle sleep only; the lid does what it always did.
    Open,
    Held,
    /// On battery with nobody using it and no agent working.
    Resting,
    LowBattery,
    Hot,
    /// The system did not accept it: closing the lid still means sleep.
    Refused,
}

impl Hold {
    const ALL: [(Hold, &'static str); 7] = [(Hold::NoLid, "nolid"), (Hold::Open, "open"), (Hold::Held, "held"), (Hold::Resting, "resting"), (Hold::LowBattery, "battery"), (Hold::Hot, "hot"), (Hold::Refused, "refused")];
    pub fn word(self) -> &'static str {
        Self::ALL.iter().find(|(h, _)| *h == self).map_or("", |(_, w)| w)
    }
    fn parse(s: &str) -> Option<Hold> {
        Self::ALL.iter().find(|(_, w)| *w == s.trim()).map(|(h, _)| *h)
    }
    /// What this means for you.
    pub fn says(self) -> &'static str {
        match self {
            Hold::NoLid => "This computer stays awake while kiln runs",
            Hold::Open => "Stays awake while the lid is open",
            Hold::Held => "Keeps working with the lid closed",
            Hold::Resting => "On battery with nothing to do, so closing the lid lets it sleep",
            Hold::LowBattery => "Battery is low, so closing the lid lets it sleep",
            Hold::Hot => "Running hot, so closing the lid lets it sleep",
            Hold::Refused => "This computer still sleeps when its lid closes",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Facts {
    /// You said yes to working with the lid closed.
    wanted: bool,
    lid: bool,
    plugged: bool,
    /// Percent; 100 without a battery.
    charge: u8,
    /// 0 normal, 1 warm, 2 and up: the system is slowing itself down.
    heat: u8,
    busy: bool,
}

/// Whether to hold, given how things are and how they were: a limit that was hit has to clear by a margin.
fn decide(f: Facts, was: Hold) -> Hold {
    if f.lid && !f.wanted {
        Hold::Open
    } else if f.heat >= 2 || (was == Hold::Hot && f.heat > 0) {
        Hold::Hot
    } else if !f.plugged && (f.charge <= 20 || (was == Hold::LowBattery && f.charge < 25)) {
        Hold::LowBattery
    } else if !f.lid {
        Hold::NoLid
    } else if !f.plugged && !f.busy {
        Hold::Resting
    } else {
        Hold::Held
    }
}

pub struct Awake {
    child: Child,
    pipe: Option<ChildStdin>,
    state: Arc<Mutex<Option<Hold>>>,
    told: Option<(Instant, u64)>,
}

impl Awake {
    /// `lid`: keep working with the lid closed too, which only you can decide.
    pub fn start(lid: bool, changed: impl Fn() + Send + 'static) -> std::io::Result<Awake> {
        let mut c = Command::new(std::env::current_exe()?);
        c.args(["__awake", if lid { "lid" } else { "open" }]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // Its own group: Ctrl-C in the terminal must not take the guard before it can let go.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut c, 0);
        let mut child = c.spawn()?;
        let (pipe, words) = (child.stdin.take(), child.stdout.take());
        let state = Arc::new(Mutex::new(None));
        let s = state.clone();
        std::thread::spawn(move || {
            for l in std::io::BufReader::new(words.expect("piped")).lines().map_while(Result::ok) {
                *s.lock().unwrap() = Hold::parse(&l);
                changed();
            }
            *s.lock().unwrap() = None;
        });
        Ok(Awake { child, pipe, state, told: None })
    }

    pub fn state(&self) -> Option<Hold> {
        *self.state.lock().unwrap()
    }

    /// There is work, or someone here, for at least this long. Cheap to call often.
    pub fn busy_for(&mut self, secs: u64) {
        if self.told.is_some_and(|(t, s)| t.elapsed() < Duration::from_secs(30) && s.abs_diff(secs) < 120) {
            return;
        }
        self.told = Some((Instant::now(), secs));
        if let Some(p) = &mut self.pipe {
            let _ = writeln!(p, "{secs}").and_then(|()| p.flush());
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.pipe = None;
        let end = Instant::now() + Duration::from_secs(2);
        while Instant::now() < end {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        system::hold(false);
    }
}

/// `kiln __awake`: the guard. Reads how long there is work for; ends when its input does.
pub fn guard(wanted: bool) {
    let until = Arc::new(Mutex::new(Instant::now() + Duration::from_secs(1800)));
    let (tx, rx) = std::sync::mpsc::channel();
    let u = until.clone();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(n) = l.trim().parse::<u64>() {
                *u.lock().unwrap() = Instant::now() + Duration::from_secs(n.min(86400));
            }
            let _ = tx.send(true);
        }
        let _ = tx.send(false);
    });
    #[cfg(unix)]
    system::steady();
    let _idle = system::Idle::hold();
    let (mut was, mut said) = (Hold::Resting, None);
    let mut power = (Instant::now(), system::power());
    loop {
        if power.0.elapsed() > Duration::from_secs(20) {
            power = (Instant::now(), system::power());
        }
        let (plugged, charge) = power.1;
        let busy = *until.lock().unwrap() > Instant::now();
        let mut now = decide(Facts { wanted, lid: system::lid().is_some(), plugged, charge, heat: system::heat(), busy }, was);
        was = now;
        // Said again every round: the system resets it when displays or power come and go.
        system::hold(now == Hold::Held);
        if now == Hold::Held && system::lid_sleeps() == Some(true) {
            now = Hold::Refused;
        }
        if said != Some(now) {
            said = Some(now);
            if writeln!(std::io::stdout(), "{}", now.word()).is_err() {
                break;
            }
        }
        match rx.recv_timeout(Duration::from_secs(4)) {
            Ok(false) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
    }
    system::hold(false);
}

/// Whether there is a lid to ask about.
pub fn has_lid() -> bool {
    system::lid().is_some()
}

/// `kiln lid`: find out on this very computer whether it keeps working with the lid closed.
pub fn test() -> anyhow::Result<()> {
    let Some(closed) = system::lid() else {
        println!("This computer has no lid. It stays awake as long as kiln runs, so there is nothing to test.");
        return Ok(());
    };
    let mut a = Awake::start(true, || {})?;
    a.busy_for(3600);
    let end = Instant::now() + Duration::from_secs(5);
    while a.state().is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    match a.state() {
        Some(Hold::Held) => {}
        Some(h) => {
            println!("{}.", h.says());
            return Ok(());
        }
        None => anyhow::bail!("the guard did not start"),
    }
    println!("{}", if closed { "The lid is closed. Open it, then close it for a minute." } else { "Close the lid, wait a minute, then open it. Ctrl-C stops the test." });
    let (mut shut, mut lost) = (None::<SystemTime>, Duration::ZERO);
    let (mut reached, mut tried) = (0, 0);
    let mut last = SystemTime::now();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let gap = last.elapsed().unwrap_or_default();
        last = SystemTime::now();
        match (system::lid(), shut) {
            (Some(true), None) => shut = Some(SystemTime::now()),
            (Some(true), Some(t)) => {
                lost += gap.saturating_sub(Duration::from_secs(8)).min(gap);
                if gap > Duration::from_secs(8) {
                    continue;
                }
                if t.elapsed().unwrap_or_default().as_secs() / 10 >= tried {
                    tried += 1;
                    let there = std::net::TcpStream::connect_timeout(&([1, 1, 1, 1], 443).into(), Duration::from_secs(5)).is_ok();
                    reached += u64::from(there);
                }
            }
            (_, Some(t)) => {
                if gap > Duration::from_secs(8) {
                    lost += gap;
                }
                let s = t.elapsed().unwrap_or_default().as_secs();
                if s < 20 {
                    println!("That was {s} seconds. Keep it closed for a minute.");
                    (shut, lost, reached, tried) = (None, Duration::ZERO, 0, 0);
                    continue;
                }
                println!("The lid was closed for {s} seconds.");
                if lost.is_zero() {
                    println!("It kept working the whole time, and reached the internet {reached} of {tried} times.");
                    println!("{}", if reached == tried { "kiln will keep going with the lid closed." } else { "It stayed awake but lost its network at times. Try Wi-Fi closer by, or a cable." });
                } else {
                    println!("It slept for about {} seconds. This Mac does not stay awake with the lid closed.\nMessages you send will wait and arrive when it wakes. For work that must go on, run kiln on a desktop.", lost.as_secs());
                }
                return Ok(());
            }
            _ => {}
        }
    }
}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::process::Command;

    type Obj = *const c_void;
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOServiceMatching(name: *const c_char) -> Obj;
        fn IOServiceGetMatchingService(port: u32, matching: Obj) -> u32;
        fn IOServiceOpen(service: u32, task: u32, kind: u32, connect: *mut u32) -> c_int;
        fn IOServiceClose(connect: u32) -> c_int;
        fn IOObjectRelease(o: u32) -> c_int;
        fn IOConnectCallScalarMethod(connect: u32, selector: u32, input: *const u64, inputs: u32, output: *mut u64, outputs: *mut u32) -> c_int;
        fn IORegistryEntryCreateCFProperty(entry: u32, key: Obj, allocator: Obj, options: u32) -> Obj;
        fn IOPMAssertionCreateWithName(kind: Obj, level: u32, name: Obj, id: *mut u32) -> c_int;
        fn IOPMAssertionRelease(id: u32) -> c_int;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(allocator: Obj, s: *const c_char, encoding: u32) -> Obj;
        fn CFBooleanGetValue(b: Obj) -> u8;
        fn CFGetTypeID(o: Obj) -> usize;
        fn CFBooleanGetTypeID() -> usize;
        fn CFRelease(o: Obj);
    }
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn notify_register_check(name: *const c_char, token: *mut c_int) -> u32;
        fn notify_get_state(token: c_int, state: *mut u64) -> u32;
        fn signal(n: c_int, handler: usize) -> usize;
    }
    /// `kPMSetClamshellSleepState` in IOKit/pwr_mgt/IOPMLibDefs.h. Its neighbours restart the computer: check there before changing it.
    const CLAMSHELL: u32 = 12;

    fn text(s: &str) -> Obj {
        let c = CString::new(s).unwrap();
        unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), 0x0800_0100) }
    }
    fn root<T>(f: impl FnOnce(u32) -> T) -> Option<T> {
        let name = CString::new("IOPMrootDomain").unwrap();
        unsafe {
            let s = IOServiceGetMatchingService(0, IOServiceMatching(name.as_ptr()));
            (s != 0).then(|| {
                let v = f(s);
                IOObjectRelease(s);
                v
            })
        }
    }
    fn flag(key: &str) -> Option<bool> {
        root(|s| unsafe {
            let k = text(key);
            let v = IORegistryEntryCreateCFProperty(s, k, std::ptr::null(), 0);
            CFRelease(k);
            if v.is_null() {
                return None;
            }
            let b = (CFGetTypeID(v) == CFBooleanGetTypeID()).then(|| CFBooleanGetValue(v) != 0);
            CFRelease(v);
            b
        })?
    }

    /// Closed or open; `None` without a lid.
    pub fn lid() -> Option<bool> {
        flag("AppleClamshellState")
    }
    /// Whether closing the lid would put this computer to sleep as things stand.
    pub fn lid_sleeps() -> Option<bool> {
        flag("AppleClamshellCausesSleep")
    }
    pub fn hold(on: bool) {
        root(|s| unsafe {
            let mut c = 0;
            if IOServiceOpen(s, mach_task_self_, 0, &mut c) == 0 {
                let v = u64::from(on);
                IOConnectCallScalarMethod(c, CLAMSHELL, &v, 1, std::ptr::null_mut(), std::ptr::null_mut());
                IOServiceClose(c);
            }
        });
    }
    pub fn heat() -> u8 {
        static TOKEN: std::sync::OnceLock<Option<c_int>> = std::sync::OnceLock::new();
        let t = TOKEN.get_or_init(|| {
            let (name, mut t) = (CString::new("com.apple.system.thermalpressurelevel").unwrap(), 0);
            (unsafe { notify_register_check(name.as_ptr(), &mut t) } == 0).then_some(t)
        });
        let mut v = 0;
        t.filter(|t| unsafe { notify_get_state(*t, &mut v) } == 0).map_or(0, |_| v.min(9) as u8)
    }
    /// Plugged in, and charge in percent.
    pub fn power() -> (bool, u8) {
        let out = Command::new("/usr/bin/pmset").args(["-g", "batt"]).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        super::pmset(&out)
    }
    /// Only the pipe ends the guard, so it always gets to put the lid back.
    pub fn steady() {
        for n in [1, 2, 15] {
            unsafe { signal(n, 1) };
        }
    }

    /// Holds off idle sleep. The system drops it by itself if this process dies.
    pub struct Idle(u32);
    impl Idle {
        pub fn hold() -> Idle {
            let (kind, name, mut id) = (text("PreventUserIdleSystemSleep"), text("kiln is open to your browser"), 0);
            unsafe {
                IOPMAssertionCreateWithName(kind, 255, name, &mut id);
                CFRelease(kind);
                CFRelease(name);
            }
            Idle(id)
        }
    }
    impl Drop for Idle {
        fn drop(&mut self) {
            unsafe { IOPMAssertionRelease(self.0) };
        }
    }
}

/// "Now drawing from 'Battery Power' … 57%; discharging".
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn pmset(out: &str) -> (bool, u8) {
    let charge = out.split('%').next().filter(|_| out.contains('%')).and_then(|s| s.rsplit(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).unwrap_or(100);
    (!out.contains("'Battery Power'"), charge)
}

#[cfg(not(target_os = "macos"))]
mod system {
    use std::process::{Child, Command, Stdio};
    use std::sync::Mutex;

    /// systemd's lock on the lid switch, held for as long as this child lives.
    static LOCK: Mutex<Option<Child>> = Mutex::new(None);

    fn inhibit(what: &str) -> Option<Child> {
        Command::new("systemd-inhibit").args([&format!("--what={what}"), "--who=kiln", "--why=kiln is open to your browser", "--mode=block", "sleep", "infinity"])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
    }
    pub fn lid() -> Option<bool> {
        let d = std::fs::read_dir("/proc/acpi/button/lid").ok()?.flatten().next()?;
        Some(std::fs::read_to_string(d.path().join("state")).ok()?.contains("closed"))
    }
    pub fn lid_sleeps() -> Option<bool> {
        let mut l = LOCK.lock().unwrap();
        Some(!l.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))))
    }
    pub fn hold(on: bool) {
        let mut l = LOCK.lock().unwrap();
        if on && !l.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
            *l = inhibit("handle-lid-switch:sleep");
        } else if let Some(mut c) = l.take_if(|_| !on) {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    pub fn heat() -> u8 {
        0
    }
    pub fn power() -> (bool, u8) {
        let read = |p: &std::path::Path, f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default().trim().to_string();
        let bat = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path()).find(|p| read(p, "type") == "Battery");
        bat.map_or((true, 100), |b| (read(&b, "status") != "Discharging", read(&b, "capacity").parse().unwrap_or(100)))
    }
    #[cfg(unix)]
    pub fn steady() {
        unsafe extern "C" {
            fn signal(n: i32, handler: usize) -> usize;
        }
        for n in [1, 2, 15] {
            unsafe { signal(n, 1) };
        }
    }
    pub struct Idle(Option<Child>);
    impl Idle {
        pub fn hold() -> Idle {
            Idle(inhibit("idle"))
        }
    }
    impl Drop for Idle {
        fn drop(&mut self) {
            if let Some(c) = &mut self.0 {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FINE: Facts = Facts { wanted: true, lid: true, plugged: true, charge: 80, heat: 0, busy: false };

    #[test]
    fn holds_when_it_should_and_lets_go_when_it_must() {
        let d = |f: Facts| decide(f, Hold::Held);
        assert_eq!(d(FINE), Hold::Held, "plugged in: always reachable");
        assert_eq!(d(Facts { plugged: false, busy: true, ..FINE }), Hold::Held);
        assert_eq!(d(Facts { plugged: false, ..FINE }), Hold::Resting, "no draining the battery for nobody");
        assert_eq!(d(Facts { plugged: false, busy: true, charge: 20, ..FINE }), Hold::LowBattery);
        assert_eq!(d(Facts { charge: 5, ..FINE }), Hold::Held, "charging from low is fine");
        assert_eq!(d(Facts { heat: 2, busy: true, ..FINE }), Hold::Hot);
        assert_eq!(d(Facts { lid: false, ..FINE }), Hold::NoLid);
        assert_eq!(d(Facts { wanted: false, busy: true, ..FINE }), Hold::Open, "never without a yes");
    }

    #[test]
    fn limits_clear_by_a_margin() {
        let low = Facts { plugged: false, busy: true, charge: 22, ..FINE };
        assert_eq!((decide(low, Hold::LowBattery), decide(low, Hold::Held)), (Hold::LowBattery, Hold::Held));
        assert_eq!(decide(Facts { charge: 25, ..low }, Hold::LowBattery), Hold::Held);
        assert_eq!(decide(Facts { heat: 1, ..FINE }, Hold::Hot), Hold::Hot);
        assert_eq!(decide(FINE, Hold::Hot), Hold::Held);
    }

    #[test]
    fn reads_what_macos_says_about_power() {
        assert_eq!(pmset("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t57%; discharging; 4:10 remaining"), (false, 57));
        assert_eq!(pmset("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t100%; charged"), (true, 100));
        assert_eq!(pmset("Now drawing from 'AC Power'\n"), (true, 100));
        for (h, w) in Hold::ALL {
            assert_eq!(Hold::parse(w), Some(h));
        }
    }
}
