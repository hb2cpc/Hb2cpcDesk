//! Privacy screen for GNOME on Wayland: an all-zero CRTC gamma table turns the monitors black,
//! while screen capture reads the framebuffer, which gamma does not touch.
//!
//! Mutter keeps a gamma table after the client that set it is gone, so a killed server must not be
//! the one to undo it. A guard process outside the service's cgroup owns the table and restores it
//! as soon as its stdin closes, whether the server closed it or died.

use super::{PrivacyMode, PrivacyModeState, INVALID_PRIVACY_MODE_CONN_ID, NO_PHYSICAL_DISPLAYS};
use dbus::{
    arg::{AppendAll, PropMap, ReadAll},
    blocking::Connection,
};
use hbb_common::{allow_err, anyhow::anyhow, bail, log, ResultType};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    process::{ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver, RecvTimeoutError},
        Arc, Mutex,
    },
    time::Duration,
};

pub(super) const PRIVACY_MODE_IMPL: &str = super::PRIVACY_MODE_IMPL_LINUX_GAMMA;

// Must not start with "--": stopping the service runs `pkill -f "rustdesk --"`.
const GUARD_ARG: &str = "privacy-screen-guard";
const GUARD_READY: &str = "ready";
const READY_TIMEOUT: Duration = Duration::from_secs(5);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
// Covers a monitor plugged in, or a table replaced by night light, while the screen is on.
const REAPPLY_INTERVAL: Duration = Duration::from_millis(500);

const DISPLAY_CONFIG: &str = "org.gnome.Mutter.DisplayConfig";
const DISPLAY_CONFIG_PATH: &str = "/org/gnome/Mutter/DisplayConfig";
const DBUS_TIMEOUT: Duration = Duration::from_secs(1);

type Gamma = (Vec<u16>, Vec<u16>, Vec<u16>);
/// id, winsys id, x, y, width, height, current mode (-1 when off), transform, transforms, properties
type Crtc = (u32, i64, i32, i32, i32, i32, i32, u32, Vec<u32>, PropMap);

fn is_black(gamma: &Gamma) -> bool {
    [&gamma.0, &gamma.1, &gamma.2].iter().all(|c| c.iter().all(|v| *v == 0))
}

fn black(gamma: &Gamma) -> Gamma {
    (vec![0; gamma.0.len()], vec![0; gamma.1.len()], vec![0; gamma.2.len()])
}

fn linear(gamma: &Gamma) -> Gamma {
    let ramp = |len: usize| {
        let last = len.saturating_sub(1).max(1);
        (0..len).map(|i| (i * 0xffff / last) as u16).collect()
    };
    (ramp(gamma.0.len()), ramp(gamma.1.len()), ramp(gamma.2.len()))
}

struct Mutter(Connection);

impl Mutter {
    fn new() -> ResultType<Self> {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            bail!("No session bus");
        }
        Ok(Self(Connection::new_session()?))
    }

    fn call<A: AppendAll, R: ReadAll + 'static>(&self, method: &str, args: A) -> ResultType<R> {
        Ok(self
            .0
            .with_proxy(DISPLAY_CONFIG, DISPLAY_CONFIG_PATH, DBUS_TIMEOUT)
            .method_call(DISPLAY_CONFIG, method, args)?)
    }

    /// The configuration serial the gamma calls must quote, and the tables of the CRTCs in use.
    fn tables(&self) -> ResultType<(u32, Vec<(u32, Gamma)>)> {
        let (serial, crtcs): (u32, Vec<Crtc>) = self.call("GetResources", ())?;
        let mut tables = Vec::new();
        for crtc in crtcs.iter().filter(|c| c.6 >= 0) {
            tables.push((crtc.0, self.call("GetCrtcGamma", (serial, crtc.0))?));
        }
        Ok((serial, tables))
    }

    fn set(&self, serial: u32, crtc: u32, gamma: Gamma) -> ResultType<()> {
        self.call("SetCrtcGamma", (serial, crtc, gamma.0, gamma.1, gamma.2))
    }

    /// Blanks every monitor in use and records the tables that were replaced.
    fn blank(&self, saved: &mut HashMap<u32, Gamma>) -> ResultType<()> {
        let (serial, tables) = self.tables()?;
        if tables.is_empty() {
            bail!(NO_PHYSICAL_DISPLAYS);
        }
        for (crtc, gamma) in tables {
            if gamma.0.is_empty() || gamma.1.is_empty() || gamma.2.is_empty() {
                bail!("The graphics driver has no gamma table");
            }
            if !is_black(&gamma) {
                self.set(serial, crtc, black(&gamma))?;
                saved.insert(crtc, gamma);
            }
        }
        Ok(())
    }

    /// Only black tables are touched, so one that something else has set since stays.
    fn restore(&self, saved: &HashMap<u32, Gamma>) -> ResultType<()> {
        let (serial, tables) = self.tables()?;
        for (crtc, gamma) in tables {
            if is_black(&gamma) {
                let original = saved.get(&crtc).filter(|s| s.0.len() == gamma.0.len());
                self.set(serial, crtc, original.cloned().unwrap_or_else(|| linear(&gamma)))?;
            }
        }
        Ok(())
    }
}

/// Retries because a monitor change between the calls invalidates the serial.
fn restore(saved: &HashMap<u32, Gamma>) -> ResultType<()> {
    let mut res = Ok(());
    for _ in 0..5 {
        res = Mutter::new().and_then(|m| m.restore(saved));
        if res.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    res
}

pub(super) fn is_supported() -> bool {
    Mutter::new().and_then(|m| m.tables()).is_ok()
}

/// Runs the guard when this process was started as one.
pub fn run_guard() -> bool {
    if std::env::args().nth(1).as_deref() != Some(GUARD_ARG) {
        return false;
    }
    let mut saved = HashMap::new();
    let started = Mutter::new().and_then(|m| {
        m.blank(&mut saved)?;
        Ok(m)
    });
    let mutter = match started {
        Ok(mutter) => mutter,
        Err(e) => {
            restore(&saved).ok();
            println!("{e}");
            return true;
        }
    };
    let (tx, rx) = channel::<()>();
    std::thread::spawn(move || {
        let _tx = tx;
        let mut buf = [0u8; 16];
        while matches!(std::io::stdin().read(&mut buf), Ok(n) if n > 0) {}
    });
    // `println!` would panic, and leave the screen black, if the server is already gone.
    let mut out = std::io::stdout();
    writeln!(out, "{GUARD_READY}").and_then(|_| out.flush()).ok();
    while let Err(RecvTimeoutError::Timeout) = rx.recv_timeout(REAPPLY_INTERVAL) {
        // Fails while the monitors are being reconfigured; the next round covers them.
        mutter.blank(&mut saved).ok();
    }
    if let Err(e) = restore(&saved) {
        eprintln!("Failed to restore the screen: {e}");
    }
    true
}

struct Guard {
    // Closing it ends the guard.
    stdin: ChildStdin,
    // The trait asks for `Sync`, which a receiver alone is not.
    exited: Mutex<Receiver<()>>,
    stopping: Arc<AtomicBool>,
}

impl Guard {
    fn start(conn_id: i32) -> ResultType<Self> {
        let bus = std::env::var("DBUS_SESSION_BUS_ADDRESS")?;
        let mut child = Command::new("systemd-run")
            .args(["--user", "--pipe", "--wait", "--collect", "--quiet"])
            .arg(format!("--setenv=DBUS_SESSION_BUS_ADDRESS={bus}"))
            .arg(std::env::current_exe()?)
            .arg(GUARD_ARG)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            bail!("The privacy screen guard has no pipes");
        };
        let (ready_tx, ready_rx) = channel();
        let (exited_tx, exited) = channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let guard = Self {
            stdin,
            exited: Mutex::new(exited),
            stopping: stopping.clone(),
        };
        std::thread::spawn(move || {
            let mut line = String::new();
            if let Err(e) = BufReader::new(stdout).read_line(&mut line) {
                line = e.to_string();
            }
            ready_tx.send(line.trim().to_owned()).ok();
            allow_err!(child.wait());
            exited_tx.send(()).ok();
            if !stopping.load(Ordering::SeqCst) {
                log::error!("The privacy screen guard stopped unexpectedly");
                if let Some(Err(e)) = super::turn_off_privacy(conn_id, None) {
                    log::error!("Failed to turn off the privacy screen: {}", e);
                }
                allow_err!(super::set_privacy_mode_state(
                    conn_id,
                    PrivacyModeState::OffUnknown,
                    PRIVACY_MODE_IMPL.to_owned(),
                    1_000
                ));
            }
        });
        let reply = ready_rx.recv_timeout(READY_TIMEOUT);
        if matches!(&reply, Ok(line) if line == GUARD_READY) {
            return Ok(guard);
        }
        guard.stop();
        match reply {
            Ok(line) if !line.is_empty() => Err(anyhow!(line)),
            _ => Err(anyhow!("The privacy screen guard did not start")),
        }
    }

    fn stop(self) {
        self.stopping.store(true, Ordering::SeqCst);
        drop(self.stdin);
        if self.exited.lock().unwrap().recv_timeout(STOP_TIMEOUT).is_err() {
            log::warn!("The privacy screen guard is slow to exit");
        }
    }
}

pub struct PrivacyModeImpl {
    impl_key: String,
    conn_id: i32,
    guard: Option<Guard>,
}

impl PrivacyModeImpl {
    pub fn new(impl_key: &str) -> Self {
        Self {
            impl_key: impl_key.to_owned(),
            conn_id: INVALID_PRIVACY_MODE_CONN_ID,
            guard: None,
        }
    }
}

impl PrivacyMode for PrivacyModeImpl {
    fn is_async_privacy_mode(&self) -> bool {
        true
    }

    fn init(&self) -> ResultType<()> {
        Ok(())
    }

    fn clear(&mut self) {
        allow_err!(self.turn_off_privacy(self.conn_id, None));
    }

    fn turn_on_privacy(&mut self, conn_id: i32) -> ResultType<bool> {
        if self.check_on_conn_id(conn_id)? {
            return Ok(true);
        }
        self.guard = Some(Guard::start(conn_id)?);
        self.conn_id = conn_id;
        Ok(true)
    }

    fn turn_off_privacy(
        &mut self,
        conn_id: i32,
        _state: Option<PrivacyModeState>,
    ) -> ResultType<()> {
        self.check_off_conn_id(conn_id)?;
        self.conn_id = INVALID_PRIVACY_MODE_CONN_ID;
        let Some(guard) = self.guard.take() else {
            return Ok(());
        };
        guard.stop();
        // Does nothing unless the guard was killed before it could restore the screen.
        restore(&HashMap::new())
    }

    fn pre_conn_id(&self) -> i32 {
        self.conn_id
    }

    fn get_impl_key(&self) -> &str {
        &self.impl_key
    }
}
