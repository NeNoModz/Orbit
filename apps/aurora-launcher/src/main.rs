//! The compatibility adapter owns the single preparation pass. It blocks
//! before spawning. Only an explicit "fallback" permits it to start a child.
//! A broken pipe after a successful native spawn must never start a second game.
#![forbid(unsafe_code)]

use orbit_launch::{Fields, Observations, OptiInstall, Plan, Play};
use std::env;
use std::fs::OpenOptions;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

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

fn run(root: &Path, powershell: &Path) -> io::Result<()> {
    let mut prep = Command::new(powershell)
        .current_dir(root)
        .args([
            "-NoProfile",
            "-File",
            r".\jaxe.ps1",
            "-NoGui",
            "-AuroraPrepare",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut output = BufReader::new(prep.stdout.take().unwrap());
    let mut input = prep.stdin.take().unwrap();
    let mut request = None;
    let mut size = 0_usize;
    let mut began = false;
    let mut finished = false;
    let mut native = false;
    // Drain through EOF, including messages emitted after the fallback.
    // Do not copy profile data, paths or environment values to the console.
    for line in (&mut output).lines() {
        let line = line?;
        if finished {
            continue;
        }
        if !began {
            if line == "AURORA_PLAN_V1" {
                began = true;
                request = Some(Request::default());
            }
            continue;
        }
        if line == "AURORA_READY" {
            finished = true;
            if let Some((plan, stamp)) = request.take().and_then(|r| r.validated(root.to_str()?)) {
                native = start(&plan, &stamp).is_ok();
            }
            writeln!(input, "{}", if native { "started" } else { "fallback" })?;
            input.flush()?;
        } else {
            size = size.saturating_add(line.len());
            if size > 2 * 1024 * 1024 || request.as_mut().and_then(|r| r.add(&line)).is_none() {
                request = None;
            }
        }
    }
    if !prep.wait()?.success() || !finished {
        return Err(io::Error::other("Aurora preparation did not complete"));
    }
    println!(
        "Aurora launch owner: {}",
        if native { "native" } else { "PowerShell" }
    );
    Ok(())
}

fn main() -> io::Result<()> {
    if env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--play")) {
        return Err(io::Error::other("Open Aurora.cmd --native and select Play"));
    }
    let launcher = env::current_exe()?;
    let powershell =
        env::var_os("SystemRoot").ok_or_else(|| io::Error::other("Windows required"))?;
    run(
        launcher.parent().unwrap(),
        &Path::new(&powershell).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
