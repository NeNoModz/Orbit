//! Window policy and synthetic SDR composition. No window, input polling or Present.
//! The adapter owns menu navigation, persistence and rasterizing panel text.

/// The host supplies actual support and the user's override. This policy
/// covers windowed/borderless flip-discard at interval zero only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowFlip {
    pub buffers: u32,
    pub tearing: bool,
}

impl WindowFlip {
    pub fn plan(size: [u32; 2], supported: bool, disabled: bool) -> Option<Self> {
        if size.contains(&0) {
            return None;
        }
        Some(Self {
            buffers: 3,
            tearing: supported && !disabled,
        })
    }
}

#[test]
fn window_policy_preserves_override_and_rejects_implicit_sizes() {
    for supported in [true, false] {
        for disabled in [true, false] {
            let plan = WindowFlip::plan([1920, 1080], supported, disabled).unwrap();
            assert_eq!(plan.buffers, 3);
            assert_eq!(plan.tearing, (supported, disabled) == (true, false));
            for size in [[0, 0], [4, 0], [0, 1]] {
                assert_eq!(WindowFlip::plan(size, supported, disabled), None);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Performance {
    #[default]
    Hidden,
    Compact,
    Full,
    FpsOnly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hud {
    pub mode: Performance,
    pub items: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Focus {
    #[default]
    Game,
    Settings,
    WaitForRelease,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Panels {
    focus: Focus,
    hud: Hud,
}

impl Panels {
    pub fn f10(&mut self) {
        self.focus = if self.settings_visible() {
            Focus::WaitForRelease
        } else {
            Focus::Settings
        };
    }

    /// The adapter reports release only when keyboard and controller are idle.
    pub fn all_released(&mut self) {
        if self.focus == Focus::WaitForRelease {
            self.focus = Focus::Game;
        }
    }

    pub fn settings_visible(&self) -> bool {
        self.focus == Focus::Settings
    }
    pub fn blocks_game_input(&self) -> bool {
        self.focus != Focus::Game
    }

    pub fn f9(&mut self) {
        use Performance::*;
        self.hud.mode = match self.hud.mode {
            Hidden => Compact,
            Compact => Full,
            Full => FpsOnly,
            FpsOnly => Hidden,
        };
    }

    pub fn hud(&self) -> Hud {
        self.hud
    }

    /// Shared by the F10 HUD editor and persistence adapter.
    pub fn set_hud(&mut self, hud: Hud) {
        self.hud = hud;
    }
}

/// Plane handles or immutable, already rasterized input pixels for one show.
/// The caller snapshots each separately before the title reuses its resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot<T> {
    pub frame: u64,
    pub scene: T,
    pub interface: T,
    pub settings: Option<T>,
    pub performance: Option<T>,
}

impl Panels {
    pub fn snapshot<T>(
        &self,
        frame: u64,
        scene: T,
        interface: T,
        settings: T,
        performance: T,
    ) -> Snapshot<T> {
        Snapshot {
            frame,
            scene,
            interface,
            settings: self.settings_visible().then_some(settings),
            performance: (self.hud.mode != Performance::Hidden).then_some(performance),
        }
    }
}

/// One straight-alpha RGBA8 texel. Integer rounding is part of this fixture's
/// contract only; not a color-space policy for the title or HDR paths.
pub type Pixel = [u8; 4];

impl Snapshot<Pixel> {
    /// Scene-only, diagnostic capture, settings, final user screenshot.
    pub fn checkpoints(&self) -> [Pixel; 4] {
        fn over(base: Pixel, layer: Pixel) -> Pixel {
            let alpha = u32::from(layer[3]);
            let mut result = base;
            for channel in 0..3 {
                result[channel] = ((u32::from(layer[channel]) * alpha
                    + u32::from(base[channel]) * (255 - alpha)
                    + 127)
                    / 255) as u8;
            }
            result[3] = 255;
            result
        }
        let scene = [self.scene[0], self.scene[1], self.scene[2], 255];
        let diagnostic = over(scene, self.interface);
        let settings = self.settings.map_or(diagnostic, |s| over(diagnostic, s));
        let screenshot = self.performance.map_or(settings, |p| over(settings, p));
        [scene, diagnostic, settings, screenshot]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_hud_state_and_release_latch() {
        let mut panels = Panels::default();
        panels.f10();
        panels.all_released();
        assert!(panels.settings_visible() && panels.blocks_game_input());
        panels.set_hud(Hud {
            mode: Performance::Full,
            items: 0x1357,
        });
        for mode in [
            Performance::FpsOnly,
            Performance::Hidden,
            Performance::Compact,
            Performance::Full,
        ] {
            panels.f9();
            assert_eq!(
                panels.hud(),
                Hud {
                    mode,
                    items: 0x1357
                }
            );
        }
        panels.f10();
        assert!(!panels.settings_visible() && panels.blocks_game_input());
        panels.all_released();
        assert!(!panels.blocks_game_input());
    }

    #[test]
    fn snapshots_are_independent_and_user_capture_includes_overlays_in_order() {
        let mut panels = Panels::default();
        let capture = |p: &Panels| {
            p.snapshot(
                4,
                [0, 0, 255, 255],
                [255, 0, 0, 128],
                [0, 255, 0, 255],
                [255, 255, 255, 128],
            )
        };
        let old = capture(&panels);
        panels.f10();
        panels.f9();
        let current = capture(&panels);
        assert_eq!(old.checkpoints()[3], [128, 0, 127, 255]);
        assert_eq!(
            current.checkpoints(),
            [
                [0, 0, 255, 255],
                [128, 0, 127, 255],
                [0, 255, 0, 255],
                [128, 255, 128, 255]
            ]
        );
        assert_eq!(old.checkpoints()[1], current.checkpoints()[1]);
    }
}
