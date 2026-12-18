//! Keep Aurora's persisted indices distinct from the compatibility INI.
//! Do not deserialize, rewrite or reorder any existing file here.
use super::*;

#[derive(Default)]
pub struct Preferences {
    pub indices: BTreeMap<String, usize>,
    pub flags: std::collections::BTreeSet<String>,
}

impl Preferences {
    fn index(&self, k: &str, count: usize) -> usize {
        self.indices
            .get(k)
            .copied()
            .filter(|v| *v < count)
            .unwrap_or(0)
    }
    /// Only keys owned by Save-Profile. Other lines remain the host's responsibility.
    pub fn profile(&self, root: &str, game: &str) -> Fields {
        let mut s = Fields::new();
        for (k, v) in [
            ("GameDir", game),
            ("SmoothOnce", "5"),
            ("Profile", "High end"),
            ("Compile", "Smooth"),
            ("FsrVersion", "3.1 (FSR 3)"),
            (
                "Console",
                ["Series X", "Series S"][self.index("console", 2)],
            ),
            ("Upscaler", ["FSR", "XeSS"][self.index("up", 2)]),
            (
                "FrameGen",
                ["Off", "XeSS 2x", "FSR 2x"][self.index("fg", 3)],
            ),
            ("FrameRate", ["30", "60", "Uncapped"][self.index("rate", 3)]),
            (
                "Resolution",
                ["4K", "1440p", "1080p", "936p", "720p"][self.index("resolution", 5)],
            ),
            (
                "UpscaleQuality",
                [
                    "Native",
                    "Ultra Quality",
                    "Quality",
                    "Balanced",
                    "Performance",
                    "Ultra Performance",
                ][self.index("mode", 6)],
            ),
            ("D_lod_scale", ["Profile", "1.5"][self.index("distance", 2)]),
            (
                "D_reflection_quality",
                ["Profile", "high"][self.index("reflection", 2)],
            ),
            (
                "D_upscaler_sharpening",
                if self.index("up", 2) == 0 {
                    ["0.3", "0.4", "0.2", "off"][self.index("clarity", 4)]
                } else {
                    "Profile"
                },
            ),
            (
                "AntiLag",
                if self.index("fg", 3) == 1 {
                    "Off"
                } else {
                    "On"
                },
            ),
        ] {
            put(&mut s, k, v);
        }
        for k in [
            "ModMenu",
            "Mods",
            "Multiplayer",
            "Kerosene",
            "CrashReports",
            "Ultrawide",
            "Overlay",
        ] {
            put(&mut s, k, "Off");
        }
        put(
            &mut s,
            "Mods",
            if self.flags.contains("modMenu") {
                "On"
            } else {
                "Off"
            },
        );
        put(
            &mut s,
            "CacheDir",
            &format!(r"{}\shader-cache", root.trim_end_matches('\\')),
        );
        s
    }

    pub fn switches(&self, benchmark: bool) -> Fields {
        let mut e = Fields::new();
        let enabled = |k: &str| !benchmark && self.flags.contains(k);
        let xess = !benchmark && self.index("up", 2) == 1;
        let clarity = if xess { self.index("xeClarity", 5) } else { 0 };
        put(
            &mut e,
            "ORBIT_RENDERER",
            if enabled("orbitRenderer") {
                "orbit"
            } else {
                "jaxe"
            },
        );
        put(
            &mut e,
            "AURORA_XESS_CLARITY",
            ["off", "subtle", "natural", "crisp", "natural"][clarity],
        );
        put(
            &mut e,
            "AURORA_OUTPUT",
            if !benchmark && self.index("outputMode", 2) == 1 {
                "highlights"
            } else {
                "original"
            },
        );
        put(
            &mut e,
            "AURORA_AF",
            if benchmark {
                "1"
            } else {
                ["1", "8", "16", "4"][self.index("af", 4)]
            },
        );
        for (k, on) in [
            ("AURORA_XESS_DIRECTIONAL", clarity == 4),
            (
                "AURORA_XEFG_PAIRED_SCENE",
                enabled("pairedScene") && self.index("fg", 3) == 1,
            ),
            ("AURORA_TRACE_GPU", false),
            (
                "AURORA_STREAM_LIMIT",
                enabled("streamLimit") && self.index("console", 2) == 0,
            ),
            ("AURORA_RT_REUSE", enabled("rtReuse")),
            ("AURORA_SHARE_POOL", enabled("shareTargets")),
            ("AURORA_COMPACT", enabled("compact")),
            ("AURORA_VRAM", enabled("vram")),
            ("AURORA_PRELOAD", enabled("preload")),
            ("AURORA_XCL_COMPILE", enabled("xclCompile")),
            ("ORBIT_GATHER3_SINK_HANDLES", enabled("gatherExp")),
            ("ORBIT_GATHER3_SINK_INTEGER", enabled("gatherExp")),
            ("ORBIT_XESS_CLARITY_SHARED", enabled("xessShared")),
            ("AURORA_DXIL_COMPACT", enabled("dxilCompact")),
            ("AURORA_PACING", enabled("pacing")),
            (
                "AURORA_FSR_CADENCE",
                enabled("cadence") && self.index("fg", 3) == 2,
            ),
            ("AURORA_DETAIL", enabled("detail")),
        ] {
            put(&mut e, k, if on { "1" } else { "0" });
        }
        e
    }
}
