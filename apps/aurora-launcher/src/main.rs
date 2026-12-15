//! The prepared compatibility process sends exactly one private frame.
//! It may launch instead only on definite pre-spawn failure.
#![forbid(unsafe_code)]

use orbit_launch::{Fields, Observations, OptiInstall, Plan, Play};
use std::env;
use std::fs::OpenOptions;
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

#[derive(Default)]
struct Request {
    data: Fields,
    settings: Fields,
    switches: Fields,
    expected: Plan,
}

fn decode(input: &str) -> Option<String> {
    if !input.len().is_multiple_of(2) || !input.is_ascii() {
        return None;
    }
    let bytes = (0..input.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&input[i..i + 2], 16).ok())
        .collect::<Option<Vec<_>>>()?;
    let value = String::from_utf8(bytes).ok()?;
    (!value.contains('\0')).then_some(value)
}

impl Request {
    fn add(&mut self, line: &str) -> Option<()> {
        let (tag, rest) = line.split_once(':')?;
        let (key, value) = rest.split_once(':')?;
        let key = decode(key)?;
        let value = decode(value)?;
        let fields = match tag {
            "data" => &mut self.data,
            "cfg" => &mut self.settings,
            "sw" => &mut self.switches,
            "env" => &mut self.expected.env,
            "game" => &mut self.expected.game,
            "opti" => &mut self.expected.opti,
            "arg" | "cmd" if key.is_empty() => {
                if tag == "arg" {
                    self.expected.args.push(value)
                } else {
                    self.expected.cmd.push(value)
                }
                return Some(());
            }
            _ => return None,
        };
        fields.insert(key, value).is_none().then_some(())
    }

    fn validated(mut self, root: &str) -> Option<(Plan, String)> {
        let read = |key: &str| self.data.get(key).map(String::as_str);
        let num = |key: &str| read(key)?.parse::<u32>().ok();
        let yes = |key: &str| match read(key)? {
            "True" => Some(true),
            "False" => Some(false),
            _ => None,
        };
        let hw = Observations {
            generation: read("Gen")?.into(),
            vram_gb: num("VramGB")?,
            ram_gb: num("RamGB")?,
            threads: num("Threads")?,
            mobile: yes("Mobile")?,
            monitor: (num("Width")?, num("Height")?),
            windows_hdr: yes("Hdr")?,
            dualsense: yes("Dualsense")?,
            agility_ready: true,
            xess_ready: yes("Xess")?,
            ultrawide_ready: yes("Wide")?,
            anr_ready: yes("Anr")?,
            opti: match read("Opti")? {
                "Bundled" => OptiInstall::Bundled,
                "Missing" => OptiInstall::Missing,
                "Personal" => OptiInstall::Personal,
                _ => return None,
            },
        };
        self.expected.executable = read("Exe")?.into();
        self.expected.cwd = read("Root")?.into();
        let plan = Play {
            root,
            cache: read("Cache")?,
            settings: &self.settings,
            switches: &self.switches,
            hw: &hw,
        }
        .plan()
        .ok()?;
        if plan != self.expected {
            return None;
        }
        let stamp = read("Stamp")?;
        if stamp.len() != 15
            || !stamp.bytes().enumerate().all(|(i, b)| {
                if i == 8 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            })
        {
            return None;
        }
        Some((plan, stamp.into()))
    }
}

fn start(plan: &Plan, stamp: &str) -> io::Result<()> {
    let mut game = Command::new(&plan.executable);
    game.current_dir(&plan.cwd);
    for (key, _) in env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("JAXE_")
        {
            game.env_remove(key);
        }
    }
    game.envs(&plan.env);
    // Start-Process joins tokens into one Windows command line; Command
    // accepts the unquoted path and handles quoting itself. No shell.
    for (i, arg) in plan.args.iter().enumerate() {
        if i == 1 {
            let path = arg
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .filter(|s| !s.contains('"'))
                .ok_or_else(|| io::Error::other("invalid game path"))?;
            game.arg(path);
        } else {
            game.arg(arg);
        }
    }
    let logs = Path::new(&plan.cwd).join("logs");
    let log = |suffix: &str| {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(logs.join(format!("run-{stamp}.log{suffix}")))
    };
    game.stdin(Stdio::null())
        .stdout(log("")?)
        .stderr(log(".err")?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        game.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    game.spawn().map(|_| ())
}

// Only these explicit rejection codes allow the caller to launch instead.
// No logging, printing or other fallible work after a successful spawn.
const INVALID: u8 = 20;
const MISMATCH: u8 = 21;
const SPAWN_FAILED: u8 = 22;

fn request(input: impl Read) -> Option<Request> {
    const MAX: u64 = 2 * 1024 * 1024;
    let mut frame = String::new();
    input.take(MAX + 1).read_to_string(&mut frame).ok()?;
    if frame.len() as u64 > MAX {
        return None;
    }
    let mut lines = frame.lines();
    if lines.next()? != "AURORA_PLAN_V2" || lines.next_back()? != "AURORA_READY" {
        return None;
    }
    let mut fields = Request::default();
    for line in lines {
        fields.add(line)?;
    }
    Some(fields)
}

fn main() -> ExitCode {
    if env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--play")) {
        eprintln!("Open Aurora.cmd --native and select Play.");
        #[cfg(windows)]
        if let Some(system) = env::var_os("SystemRoot") {
            let _ = Command::new(Path::new(&system).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
                .args(["-NoProfile", "-Command", "Add-Type -AssemblyName System.Windows.Forms; [void][Windows.Forms.MessageBox]::Show('Open Aurora.cmd --native and select Play. This helper is not the window.', 'Aurora')"])
                .status();
        }
        return ExitCode::FAILURE;
    }
    let Some(fields) = request(io::stdin().lock()) else {
        return ExitCode::from(INVALID);
    };
    let plan = env::current_exe()
        .ok()
        .and_then(|exe| fields.validated(exe.parent()?.to_str()?));
    let Some((plan, stamp)) = plan else {
        return ExitCode::from(MISMATCH);
    };
    match start(&plan, &stamp) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(SPAWN_FAILED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_complete_private_frames_are_accepted() {
        let valid = b"AURORA_PLAN_V2\r\ncfg:41:42\r\nAURORA_READY\r\n";
        assert_eq!(request(&valid[..]).unwrap().settings["A"], "B");
        assert!(request(&valid[..20]).is_none());
        assert!(request(&b"noise\nAURORA_PLAN_V2\nAURORA_READY"[..]).is_none());
        assert!(request(&b"AURORA_PLAN_V2\nAURORA_READY\nextra"[..]).is_none());
    }
    #[test]
    fn framing_rejects_duplicates_and_malformed_fields() {
        let mut r = Request::default();
        assert_eq!(decode("e4b8ad").as_deref(), Some("中"));
        for invalid in ["0", "ff", "00", "zz", "aš"] {
            assert!(decode(invalid).is_none());
        }
        assert!(r.add("env:41:31").is_some());
        assert!(r.add("env:41:32").is_none());
        assert!(r.add("unknown:41:32").is_none());
        assert!(r.validated("missing").is_none());
    }
}
