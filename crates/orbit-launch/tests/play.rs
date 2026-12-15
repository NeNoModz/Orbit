use orbit_launch::*;
fn hw() -> Observations {
    Observations {
        generation: "RDNA4".into(),
        vram_gb: 16,
        ram_gb: 32,
        threads: 16,
        mobile: false,
        monitor: (3840, 2160),
        windows_hdr: true,
        dualsense: false,
        agility_ready: true,
        xess_ready: true,
        ultrawide_ready: true,
        anr_ready: true,
        opti: OptiInstall::Bundled,
    }
}
fn profile() -> Fields {
    [
        ("GameDir", r"D:\My Game"),
        ("Upscaler", "XeSS"),
        ("FrameGen", "XeSS 2x"),
        ("Resolution", "4K"),
        ("UpscaleQuality", "Quality"),
        ("FsrVersion", "3.1 (FSR 3)"),
        ("Mods", "Off"),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect()
}
fn plan(h: &Observations, s: &Fields) -> Result<Plan, &'static str> {
    let switches = ["AURORA_XEFG_PAIRED_SCENE", "AURORA_STREAM_LIMIT"]
        .into_iter()
        .map(|k| (k.into(), "1".into()))
        .collect();
    Play {
        root: r"C:\Aurora",
        cache: r"C:\Aurora\shader-cache",
        settings: s,
        switches: &switches,
        hw: h,
    }
    .plan()
}
#[test]
fn ordered_arguments_and_override_precedence() {
    let mut s = profile();
    s.insert("Extra".into(),"JAXE_CARD_BUDGET_MB=6400; JAXE_LOG=debug; JAXE_CARD_TIMES=1; JAXE_COOP=1; OTHER=1; JAXE_CACHE_DIR=custom".into());
    let p = plan(&hw(), &s).unwrap();
    assert_eq!(
        p.args,
        [
            "run",
            r#""D:\My Game\game_scarlett_master.exe""#,
            "--execute",
            "--console",
            "series-x",
            "--stream-budget",
            "5632",
            "--card-budget",
            "6400",
            "--",
            "-skipToIIS"
        ]
    );
    assert_eq!(p.env["JAXE_LOG"], "info");
    assert_eq!(p.env["JAXE_CACHE_DIR"], "custom");
    for key in ["OTHER", "JAXE_CARD_TIMES", "JAXE_COOP"] {
        assert!(!p.env.contains_key(key));
    }
}
#[test]
fn fallback_is_per_launch() {
    let mut h = hw();
    let s = profile();
    let p = plan(&h, &s).unwrap();
    assert_eq!(p.game["frame_gen"], "xess 2x");
    assert_eq!(p.env["JAXE_XEFG_PAIRED_SCENE"], "1");
    h.xess_ready = false;
    let q = plan(&h, &s).unwrap();
    assert_eq!(q.game["frame_gen"], "fsr 3.1 2x");
    assert!(!q.env.contains_key("JAXE_XEFG_PAIRED_SCENE"));
    assert_eq!(q.env["JAXE_EVEN_PACING"], "1");
    h.xess_ready = true;
    assert_eq!(p, plan(&h, &s).unwrap());
    h.agility_ready = false;
    assert!(plan(&h, &s).is_err());
}
#[test]
fn low_memory_and_explicit_budget() {
    let mut h = hw();
    h.vram_gb = 8;
    let mut s = profile();
    let p = plan(&h, &s).unwrap();
    assert_eq!(p.cmd, ["--console", "series-x"]);
    assert_eq!(p.env["JAXE_STREAM_FLOOR_MB"], "3600");
    assert_eq!(p.game["lod_scale"], "0.75");
    s.insert("Console".into(), "Series S".into());
    assert_eq!(plan(&h, &s).unwrap().env["JAXE_STREAM_FLOOR_MB"], "2000");
    s.insert("StreamBudget".into(), "6500 MB".into());
    assert_eq!(
        plan(&h, &s).unwrap().cmd,
        ["--console", "series-s", "--stream-budget", "6500"]
    );
}
#[test]
fn personal_opti_and_missing_anr_differ() {
    let mut h = hw();
    h.opti = OptiInstall::Personal;
    let mut s = profile();
    s.insert("FrameGen".into(), "ANR 3x (OptiScaler)".into());
    let p = plan(&h, &s).unwrap();
    assert_eq!(p.game["frame_generation"], "off");
    assert_eq!(p.game["frame_gen"], "default");
    h.anr_ready = false;
    let q = plan(&h, &s).unwrap();
    assert!(q.opti.is_empty());
    assert_eq!(q.game["frame_gen"], "fsr 3.1 2x");
}
