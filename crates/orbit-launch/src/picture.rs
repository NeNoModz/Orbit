use super::*;

const GAME_KEYS: &str = "texture_detail lod_scale grass_lod small_cull_threshold volumetrics_quality directional_shadow_quality reflection_quality particle_quality hair_gpu_memory_budget texture_streaming_quality rt_directional_shadows rt_local_shadows rt_lod_light_shadows rt_dynamic_shadows bvh_quality global_illumination_quality motion_blur upscaler_sharpening taa";

impl Play<'_> {
    fn detail(&self, g: &mut Fields) {
        for k in GAME_KEYS.split_whitespace() {
            put(g, k, "default");
        }
        if self.low() {
            for (key, v) in [
                ("texture_detail", "1 level down"),
                ("lod_scale", "0.75"),
                ("grass_lod", "0.5"),
                ("volumetrics_quality", "medium"),
                ("directional_shadow_quality", "medium"),
                ("reflection_quality", "medium"),
                ("hair_gpu_memory_budget", "low"),
                ("texture_streaming_quality", "low"),
                ("global_illumination_quality", "medium"),
            ] {
                put(g, key, v);
            }
        }
        put(g, "motion_blur", "off");
        put(g, "upscaler_sharpening", "0.3");
        if matches!(self.hw.generation.as_str(), "RDNA2" | "RDNA3" | "RDNA3.5") {
            put(g, "directional_shadow_quality", "medium");
        }
        for (k, v) in self.settings {
            if let Some(detail) = k.strip_prefix("D_")
                && !v.is_empty()
                && v != "Profile"
            {
                put(g, detail, v.trim_start_matches('★').trim_start());
            }
        }
    }

    fn display(&self, p: &mut Plan) {
        let (w, h) = self.hw.monitor;
        let wide = self.pick("Ultrawide", "Off");
        let uw = match wide {
            "Auto (this monitor)" => "auto",
            "2560x1080 (21:9)" | "3440x1440 (21:9)" | "3840x1600 (21:9)" | "5120x2160 (21:9)"
            | "3840x1080 (32:9)" | "5120x1440 (32:9)" => wide.split_once(' ').unwrap().0,
            _ => "off",
        };
        put(&mut p.game, "ultrawide", uw);
        if wide != "Off" && (!wide.starts_with("Auto") || u64::from(w) * 100 > u64::from(h) * 185) {
            put(
                &mut p.env,
                "JAXE_ULTRAWIDE_DLL",
                &format!(
                    r"{}\ultrawide\ultrawide-mod.dll",
                    self.root.trim_end_matches('\\')
                ),
            );
        } else {
            let resolution = match self.pick("Resolution", "Monitor") {
                "Monitor" if h >= 2160 => "default",
                "Monitor" if h >= 1440 => "2560x1440",
                "Monitor" | "1080p" => "1920x1080",
                "4K" => "3840x2160",
                "1440p" => "2560x1440",
                "936p" => "1664x936",
                "720p" => "1280x720",
                _ => "default",
            };
            put(&mut p.game, "resolution", resolution);
        }
        let window = self.pick("Window", "Borderless");
        let mode = window.to_ascii_lowercase();
        if window.starts_with("Borderless (") {
            put(&mut p.env, "JAXE_DISPLAY_MODE", "borderless");
            put(&mut p.env, "JAXE_BORDERLESS_SHORT", "1");
            put(&mut p.env, "JAXE_NO_TEARING", "1");
        } else {
            put(&mut p.env, "JAXE_DISPLAY_MODE", &mode);
        }
        put(
            &mut p.game,
            "display_mode",
            match window {
                "Windowed" | "Fullscreen" => &mode,
                _ => "borderless",
            },
        );
    }

    pub(super) fn picture(&self, p: &mut Plan, without_xess: bool) -> &str {
        self.detail(&mut p.game);
        self.display(p);
        let rate = self.pick("FrameRate", "60");
        let mut fg = self.pick("FrameGen", "Off");
        let mut up = self.pick("Upscaler", "FSR");
        let mut quality = self.pick("UpscaleQuality", "Native");
        let fsr = self.pick("FsrVersion", "Auto");
        if rate == "30 game, 60 shown" && fg == "Off" {
            fg = "XeSS 2x";
        }
        if without_xess {
            if up == "XeSS" {
                up = "FSR";
            }
            if fg.starts_with("XeSS") {
                fg = "FSR 2x";
            }
        }
        put(
            &mut p.game,
            "frame_rate",
            match rate {
                "Uncapped" => "0",
                "30 game, 60 shown" => "30",
                v => v,
            },
        );
        put(
            &mut p.game,
            "scaling_mode",
            if up == "Off" { "1/1" } else { "default" },
        );
        put(&mut p.game, "taa", "default");
        if fg != "Off" && !matches!(up, "FSR" | "XeSS") {
            if up == "Off" {
                quality = "Native";
            }
            up = "FSR";
        }
        let scale = match up {
            "FSR" => "fsr",
            "XeSS" => "xess",
            _ => "off",
        };
        put(&mut p.env, "JAXE_UPSCALER", scale);
        if fg == "Off" || fg.starts_with("XeSS") {
            put(&mut p.game, "frame_generation", "off");
        }
        if fg == "FSR 2x" {
            p.fsr(self.hw);
            if let Some(v) = fsr.get(..3)
                && matches!(v.as_bytes(), [b'0'..=b'9', b'.', b'0'..=b'9'])
            {
                put(&mut p.env, "JAXE_FSR_FG_VERSION", v);
            }
        } else {
            let opti = fg.strip_suffix(" (OptiScaler)");
            if let Some((name, count)) = opti.unwrap_or(fg).split_once(' ')
                && let Some(n) = count.strip_suffix('x')
                && matches!(n.as_bytes(), [b'0'..=b'9'])
                && (name == "XeSS" || (name == "ANR" && opti.is_some()))
            {
                if name == "XeSS" {
                    put(&mut p.env, "JAXE_XESS_FG", n);
                    if opti.is_some() {
                        put(&mut p.env, "JAXE_XESS_FG_UNCAPPED", "1");
                    }
                } else {
                    put(&mut p.env, "JAXE_FRAME_GENERATOR", "dlss");
                    put(&mut p.env, "JAXE_FRAME_GENERATION", count);
                    put(&mut p.game, "frame_generator", "dlss");
                    put(&mut p.game, "frame_generation", count);
                    put(&mut p.env, "JAXE_REFLEX", "off");
                    put(&mut p.env, "JAXE_FG_LABEL", "ANR");
                }
                if opti.is_some() {
                    put(
                        &mut p.opti,
                        "Mode",
                        if name == "XeSS" { "xefg" } else { "anr" },
                    );
                    put(&mut p.opti, "Count", n);
                    put(&mut p.opti, "Upscaler", scale);
                    put(
                        &mut p.opti,
                        "Fsr31",
                        if fsr.starts_with("3.1") && self.hw.generation == "RDNA4" {
                            "True"
                        } else {
                            "False"
                        },
                    );
                }
            }
        }
        let mode = match quality {
            "Native" | "Ultra Quality" | "Quality" | "Balanced" | "Performance"
            | "Ultra Performance" => quality.to_ascii_lowercase(),
            _ => "default".into(),
        };
        put(&mut p.game, "upscaler_mode", &mode);
        let version = match up {
            "Game" | "Off" => "off",
            "FSR" => match fsr {
                "Auto" | "4.1 (FSR 4)" => "4.1",
                "3.1 (FSR 3)" => "3.1",
                _ => "default",
            },
            _ => "default",
        };
        put(&mut p.game, "fsr_version", version);
        let lag = self.pick("AntiLag", "On") == "On" && matches!(fg, "Off" | "FSR 2x");
        if lag {
            put(&mut p.env, "JAXE_ANTILAG2", "1");
        }
        put(&mut p.game, "anti_lag", if lag { "on" } else { "off" });
        fg
    }
}

impl Plan {
    fn fsr(&mut self, hw: &Observations) {
        put(&mut self.env, "JAXE_FRAME_GENERATION", "2x");
        put(&mut self.env, "JAXE_FRAME_GENERATOR", "fsr");
        put(&mut self.game, "frame_generation", "2x");
        put(&mut self.game, "frame_generator", "fsr");
        if hw.generation != "RDNA4" {
            put(&mut self.env, "JAXE_FSR_FG_VERSION", "3.1");
        }
    }
    pub(super) fn fallback(&mut self, hw: &Observations) {
        if field(&self.opti, "Mode") == "anr" && !hw.anr_ready {
            self.opti.clear();
            self.fsr(hw);
        }
        // A missing bundle or personal installation keeps Opti non-null in
        // the script; Set-FrameGenKey therefore reports "default", not "off".
        if !self.opti.is_empty() {
            match hw.opti {
                OptiInstall::Personal => {
                    for key in [
                        "JAXE_XESS_FG",
                        "JAXE_XESS_FG_UNCAPPED",
                        "JAXE_FRAME_GENERATION",
                        "JAXE_FRAME_GENERATOR",
                    ] {
                        self.env.remove(key);
                    }
                    put(&mut self.game, "frame_generation", "off");
                }
                OptiInstall::Missing if field(&self.opti, "Mode") == "xefg" => {
                    put(&mut self.env, "JAXE_XESS_FG", "2")
                }
                OptiInstall::Missing => self.fsr(hw),
                OptiInstall::Bundled => {}
            }
        }
        let xe = field(&self.env, "JAXE_XESS_FG");
        let fg = field(&self.env, "JAXE_FRAME_GENERATION");
        let key = if !self.opti.is_empty() {
            "default"
        } else if xe == "2" {
            "xess 2x"
        } else if !xe.is_empty() {
            "default"
        } else if field(&self.env, "JAXE_FRAME_GENERATOR") == "fsr" && fg == "2x" {
            "fsr 3.1 2x"
        } else if !fg.is_empty() {
            "default"
        } else {
            "off"
        };
        put(&mut self.game, "frame_gen", key);
    }
}
