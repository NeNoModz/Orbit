//! Stage 3 Play planner. No I/O, executable, environment reads or activation.
//! Input is the canonical Play profile *after* PowerShell's Load-Settings,
//! with observations supplied by the caller. Only compare plans at this stage.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
mod picture;
mod preferences;
pub use preferences::Preferences;
pub type Fields = BTreeMap<String, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptiInstall {
    Bundled,
    Missing,
    Personal,
}

#[derive(Debug)]
pub struct Observations {
    pub generation: String,
    pub vram_gb: u32,
    pub ram_gb: u32,
    pub threads: u32,
    /// The laptop GPU name match from Get-Profile.
    pub mobile: bool,
    pub monitor: (u32, u32),
    pub windows_hdr: bool,
    pub dualsense: bool,
    pub agility_ready: bool,
    pub xess_ready: bool,
    pub ultrawide_ready: bool,
    pub anr_ready: bool,
    pub opti: OptiInstall,
}

#[derive(Debug)]
pub struct Play<'a> {
    pub root: &'a str,
    pub cache: &'a str,
    pub settings: &'a Fields,
    /// Known AURORA_* / ORBIT_* handoff only, not the host environment.
    pub switches: &'a Fields,
    pub hw: &'a Observations,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Replace the JAXE_* namespace, not the entire process environment.
    pub env: Fields,
    pub game: Fields,
    pub opti: Fields,
    pub cmd: Vec<String>,
    /// Start-Process ArgumentList tokens, including PowerShell's literal quotes.
    pub args: Vec<String>,
    pub executable: String,
    pub cwd: String,
}

fn put(m: &mut Fields, k: &str, v: &str) {
    m.insert(k.into(), v.into());
}
fn field<'a>(m: &'a Fields, k: &str) -> &'a str {
    m.get(k).map_or("", String::as_str)
}
fn flag(m: &Fields, k: &str) -> bool {
    matches!(field(m, k), "On" | "1")
}

fn budget(value: &str) -> Result<i32, &'static str> {
    let (digits, rest) = value.split_at(value.bytes().take_while(u8::is_ascii_digit).count());
    if digits.is_empty() || !(rest.is_empty() || rest.starts_with(" MB")) {
        return Ok(0);
    }
    digits.parse().map_err(|_| "Invalid stream budget")
}

fn overrides(env: &mut Fields, extra: &str) {
    for entry in extra.split(';') {
        let Some((k, v)) = entry.trim().split_once('=') else {
            continue;
        };
        let key = k.to_ascii_uppercase();
        if let Some(suffix) = key.strip_prefix("JAXE_")
            && !suffix.is_empty()
            && suffix.chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            put(env, &key, v.trim());
        }
    }
    for k in ["CARD_TIMES", "PERF_LOG", "CPU_PROFILE", "STACKS", "COOP"] {
        env.remove(&format!("JAXE_{k}"));
    }
    put(env, "JAXE_LOG", "info");
}

fn disable_ds(extra: &str) -> bool {
    let upper = extra.to_ascii_uppercase();
    ["JAXE_DS_TRIGGERS", "JAXE_DUALSENSE"].iter().any(|k| {
        upper.match_indices(k).any(|(i, _)| {
            let value = upper[i + k.len()..]
                .trim_start()
                .strip_prefix('=')
                .unwrap_or("")
                .trim_start();
            matches!(
                value
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next(),
                Some("0" | "OFF" | "FALSE" | "NO")
            )
        })
    })
}

impl Play<'_> {
    fn low(&self) -> bool {
        self.hw.mobile || self.hw.vram_gb < 10 || self.hw.ram_gb < 15
    }
    fn pick<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        match field(self.settings, key) {
            "" | "Profile" => default,
            v => v,
        }
    }

    /// Get-Launch followed by the observable plan mutations in Start-Game.
    /// Unavailable hardware files are observations, not download requests.
    pub fn plan(&self) -> Result<Plan, &'static str> {
        if !self.hw.agility_ready {
            return Err("DirectX runtime setup failed");
        }
        let game_dir = field(self.settings, "GameDir").trim_end_matches('\\');
        if game_dir.is_empty() || self.root.is_empty() || self.cache.is_empty() {
            return Err("Missing launch path");
        }
        let mut p = self.get_launch(false)?;
        if !self.hw.xess_ready
            && (field(&p.env, "JAXE_UPSCALER") == "xess"
                || !field(&p.env, "JAXE_XESS_FG").is_empty()
                || field(&p.opti, "Mode") == "xefg")
        {
            p = self.get_launch(true)?;
        }
        let root = self.root.trim_end_matches('\\');
        let bin = format!(r"{root}\bin");
        if self.hw.dualsense && !disable_ds(field(self.settings, "Extra")) {
            put(&mut p.env, "JAXE_SDL_PATH", &format!(r"{bin}\no-sdl"));
        }
        if !self.hw.ultrawide_ready {
            p.env.remove("JAXE_ULTRAWIDE_DLL");
        }
        p.fallback(self.hw);
        let mut child = Fields::new();
        put(&mut child, "JAXE_GAME_DIR", field(self.settings, "GameDir"));
        put(&mut child, "JAXE_CACHE_DIR", self.cache);
        put(&mut child, "JAXE_DATA_DIR", &format!(r"{root}\data"));
        for lib in ["fsr", "dlss", "xess"] {
            put(
                &mut child,
                &format!("JAXE_{}_PATH", lib.to_ascii_uppercase()),
                &format!(r"{bin}\{lib}"),
            );
        }
        child.append(&mut p.env);
        // Set-Item env: with an empty string on Windows PowerShell removes the key.
        child.retain(|_, v| !v.is_empty());
        p.env = child;
        p.cwd = self.root.into();
        p.executable = format!(r"{bin}\Aurora.exe");
        p.args = vec![
            "run".into(),
            format!(r#""{game_dir}\game_scarlett_master.exe""#),
            "--execute".into(),
        ];
        p.args.extend_from_slice(&p.cmd);
        p.args.push("--".into());
        if self.pick("Intro", "Skip") == "Skip" {
            p.args.push("-skipToIIS".into());
        }
        Ok(p)
    }

    fn get_launch(&self, without_xess: bool) -> Result<Plan, &'static str> {
        let mut p = Plan::default();
        let fg = self.picture(&mut p, without_xess);
        let s = self.settings;
        let hw = self.hw;
        let e = &mut p.env;
        let controls = field(s, "Controls");
        put(
            e,
            "JAXE_CONTROLS",
            match controls {
                "Mouse and keyboard" => "mnk",
                "Controller only" => "pad",
                _ => "auto",
            },
        );
        if controls == "Controller only" {
            put(e, "JAXE_MNK", "0");
        }
        match field(s, "Prompts") {
            "Keyboard" => put(e, "JAXE_PROMPTS", "keys"),
            "PlayStation" => put(e, "JAXE_PROMPTS", "playstation"),
            "Xbox" => put(e, "JAXE_PROMPTS", "xbox"),
            _ if controls == "Mouse and keyboard" => put(e, "JAXE_PROMPTS", "keys"),
            _ => {}
        }
        let generation = hw.generation.as_str();
        match self.pick("CrashFix", "Auto") {
            "Off" => put(e, "JAXE_HEAP_FIRST_LANE", "0"),
            value
                if value == "On (all AMD cards)" || (value == "Auto" && generation == "RDNA2") =>
            {
                put(e, "JAXE_HEAP_FIRST_LANE", "1");
                put(e, "JAXE_MESH_COUNTS", "exact");
            }
            _ => {}
        }
        if matches!(generation, "RDNA2" | "RDNA3" | "RDNA3.5") {
            put(e, "JAXE_BARRIER_DEDUP", "0");
        }
        if flag(self.switches, "AURORA_SHARE_POOL") {
            put(e, "JAXE_ALIAS_SHARE", "1");
        } else if hw.vram_gb >= 16 {
            put(e, "JAXE_ALIAS_SHARE", "0");
        }
        if generation == "RDNA4" {
            put(e, "JAXE_ASYNC_COMPUTE", "0");
        }
        if hw.threads >= 12 {
            put(e, "JAXE_WAIT_SPIN_US", "50");
            put(e, "JAXE_JOIN_WAKE", "1");
            put(e, "JAXE_DSTORAGE_WORKERS", "8");
        }
        if hw.ram_gb >= 23 {
            put(e, "JAXE_LAZY_COMPUTE", "0");
        }
        if hw.vram_gb < 12 {
            put(e, "JAXE_LOAD_RESET", "0");
        }
        if flag(s, "DebugMode") || flag(s, "CrashData") {
            put(e, "JAXE_D3D12_DRED", "1");
        }
        if flag(s, "Overlay") {
            put(e, "JAXE_PERF_OVERLAY", "1");
        }
        if fg != "Off" && !fg.starts_with("XeSS") {
            put(e, "JAXE_EVEN_PACING", "1");
        }
        if self.pick("Compile", "Smooth") == "Smooth" {
            put(e, "JAXE_PIPELINE_SMOOTH", "1");
        }
        for (k, v) in [
            ("MEMORY_ORPHANS", "1"),
            ("SHADER_OPT", "200959"),
            ("FEED_DIRECT", "1"),
            ("THEME_ACCENT", "#59E8C1"),
            ("THEME_BG", "#171A1F"),
            ("RELEASE", "0.24"),
        ] {
            put(e, &format!("JAXE_{k}"), v);
        }
        for (k, name) in [
            ("FirstPerson", "FIRST_PERSON"),
            ("Vignette", "VIGNETTE"),
            ("DepthOfField", "DOF"),
        ] {
            if flag(s, k) {
                put(e, &format!("JAXE_{name}"), "on");
            }
        }
        if field(s, "Ultimate") == "Off" {
            put(e, "JAXE_OWNED_ADDONS", "0");
        }
        if field(s, "Mods") == "Off" {
            put(e, "JAXE_NO_MODS", "1");
        }
        let hdr = self.pick("Hdr", "Auto");
        if hdr == "On" || (hdr == "Auto" && hw.windows_hdr) {
            put(e, "JAXE_HDR", "1");
            put(e, "JAXE_HDR_PAPER_WHITE", "200");
        }
        match field(s, "CompileThreads") {
            "Max" => put(e, "JAXE_PRELOAD_THREADS", "max"),
            "Fewer" => put(e, "JAXE_PRELOAD_THREADS", "medium"),
            "Few" => put(e, "JAXE_PRELOAD_THREADS", "low"),
            _ if self.low() && hw.threads < 12 => put(e, "JAXE_PRELOAD_THREADS", "medium"),
            _ => {}
        }
        if let width @ ("32" | "64") = field(s, "WaveWidth") {
            put(e, "JAXE_HOST_MAX_WAVE", width);
        }
        let extra = field(s, "Extra");
        overrides(e, extra);
        if flag(self.switches, "AURORA_XEFG_PAIRED_SCENE")
            && fg == "XeSS 2x"
            && field(e, "JAXE_XESS_FG") == "2"
            && !without_xess
            && !flag(s, "_Bench")
        {
            put(e, "JAXE_XEFG_PAIRED_SCENE", "1");
        }
        if field(e, "JAXE_UPSCALER") == "xess"
            && let clarity @ ("subtle" | "natural" | "crisp") =
                field(self.switches, "AURORA_XESS_CLARITY")
        {
            put(e, "JAXE_XESS_CLARITY", clarity);
        }
        let series_s = self
            .pick("Console", "Series X")
            .trim_start_matches('★')
            .trim_start()
            == "Series S";
        p.cmd = vec![
            "--console".into(),
            if series_s { "series-s" } else { "series-x" }.into(),
        ];
        let stream = self.pick("StreamBudget", "Auto");
        if stream == "Auto" && hw.vram_gb < 10 {
            put(e, "JAXE_STREAM_AUTO", "1");
            put(
                e,
                "JAXE_STREAM_FLOOR_MB",
                if series_s { "2000" } else { "3600" },
            );
        }
        let mut mb = budget(stream)?;
        if flag(self.switches, "AURORA_STREAM_LIMIT")
            && !series_s
            && field(e, "JAXE_STREAM_AUTO").is_empty()
            && (mb == 0 || mb > 5632)
        {
            mb = 5632;
        }
        if mb > 0 {
            p.cmd.extend(["--stream-budget".into(), mb.to_string()]);
        }
        let uppercase = extra.to_ascii_uppercase();
        if let Some(n) = uppercase
            .split("JAXE_CARD_BUDGET_MB=")
            .skip(1)
            .find_map(|part| {
                let digits = part.bytes().take_while(u8::is_ascii_digit).count();
                (digits > 0).then(|| &part[..digits])
            })
        {
            p.cmd.extend(["--card-budget".into(), n.into()]);
        }
        Ok(p)
    }
}
