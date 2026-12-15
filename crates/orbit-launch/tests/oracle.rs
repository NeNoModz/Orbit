//! Only the Windows test process invokes PowerShell. The library has no I/O.
use orbit_launch::*;
use std::process::Command;

#[test]
#[cfg_attr(not(windows), ignore = "Windows PowerShell 5.1 oracle")]
fn powershell_play_matches_native_plan() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let result = Command::new("powershell.exe")
        .current_dir(root)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-File",
            "crates/orbit-launch/tests/oracle.ps1",
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let output = String::from_utf8(result.stdout).unwrap();
    let mut count = 0;
    for block in output.split("CASE:").skip(1) {
        let mut lines = block.lines();
        let name = lines.next().unwrap();
        let mut expected = Plan::default();
        let mut settings = Fields::new();
        let mut profile = Fields::new();
        let mut controls = Preferences::default();
        let mut switches = Fields::new();
        let mut data = Fields::new();
        for line in lines {
            let (kind, kv) = line.split_once(':').unwrap();
            if kind == "cmd" {
                expected.cmd.push(kv.into());
                continue;
            }
            if kind == "arg" {
                expected.args.push(kv.into());
                continue;
            }
            let (k, v) = kv.split_once('=').unwrap();
            let map = match kind {
                "cfg" => &mut settings,
                "prof" => &mut profile,
                "sw" => &mut switches,
                "env" => &mut expected.env,
                "game" => &mut expected.game,
                "opti" => &mut expected.opti,
                "data" => &mut data,
                "idx" => {
                    controls.indices.insert(k.into(), v.parse().unwrap());
                    continue;
                }
                "flag" => {
                    if v == "True" {
                        controls.flags.insert(k.into());
                    }
                    continue;
                }
                _ => panic!("Unexpected fixture: {line}"),
            };
            assert!(
                map.insert(k.into(), v.into()).is_none(),
                "{name}: duplicate {kind} {k}"
            );
        }
        expected.cwd = data["Root"].clone();
        expected.executable = data["Exe"].clone();
        let boolean = |k: &str| data[k] == "True";
        let number = |k: &str| data[k].parse().unwrap();
        let hw = Observations {
            generation: data["Gen"].clone(),
            vram_gb: number("VramGB"),
            ram_gb: number("RamGB"),
            threads: number("Threads"),
            mobile: boolean("Mobile"),
            monitor: (number("Width"), number("Height")),
            windows_hdr: boolean("Hdr"),
            dualsense: boolean("Dualsense"),
            agility_ready: true,
            xess_ready: boolean("Xess"),
            ultrawide_ready: boolean("Wide"),
            anr_ready: boolean("Anr"),
            opti: match data["Opti"].as_str() {
                "Bundled" => OptiInstall::Bundled,
                "Personal" => OptiInstall::Personal,
                "Missing" => OptiInstall::Missing,
                _ => panic!("invalid fixture"),
            },
        };
        assert_eq!(
            controls.profile(&data["Root"], &settings["GameDir"]),
            profile,
            "{name}: profile"
        );
        let actual = controls.switches(boolean("Benchmark"));
        assert_eq!(actual, switches, "{name}: experiment handoff");
        let plan = Play {
            root: &data["Root"],
            cache: &settings["CacheDir"],
            settings: &settings,
            switches: &actual,
            hw: &hw,
        }
        .plan()
        .unwrap();
        assert_eq!(plan.env, expected.env, "{name}: child env");
        assert_eq!(plan.args, expected.args, "{name}: arguments");
        assert_eq!(plan.game, expected.game, "{name}: F10 settings");
        assert_eq!(plan, expected, "{name}: remaining plan");
        count += 1;
    }
    assert!(
        count >= 220,
        "Incomplete oracle output ({count}): {}",
        &output[..output.len().min(100)]
    );
    println!("Matched {count} synthetic Windows PowerShell Play plans");
}
