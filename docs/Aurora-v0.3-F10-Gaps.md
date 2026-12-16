# Aurora v0.3 F10 compatibility review

Compared Bogdy engine v2.4.0 (c04aca807b4d06e7c4804273bcea3725d55d1eba), primarily `crates/bogdy-game/src/settings.rs` and `crates/bogdy-hle/src/settings/menu.rs`, against Orbit's pre2 engine. Launcher source reference: 1.7.3 (8fbff64).

This is a feature audit, not a performance comparison. Keep existing Orbit presets, graphics quality, frame pacing and XeSS FG. No renderer replacement or automatically reduced quality.

## Available through existing backends

| Controls | Integration |
|---|---|
| Display, Upscaling & FG, Performance, Image, Ray tracing, Textures, Game, Controls, Pad, HUD, Advanced | Categorized settings menu; retained keyboard and pad navigation, per-page selection and scroll. Existing translation keys or English fallback. The three visible category tabs and options are clickable; wheel navigates or changes an active edit. Hit testing uses the actual recorded panel generation and pixel layout. Windows pointer behavior still requires playtesting. |
| HDR10, host ray tracing, vignette, depth of field, weather fix, DLSS preset | Persisted startup choices. Launcher must pass the chosen option to the existing JAXE_HDR, JAXE_RT, JAXE_VIGNETTE, JAXE_DOF, JAXE_WEATHER_FIX, JAXE_DLSS_PRESET backend respectively. Absent/default leaves launcher presets intact. |
| Window mode, render resolution, upscaling, render scale, sharpening, FG, Anti-Lag, Reflex, texture detail, first-person, language | Existing Orbit controls. Keep unified FG line supporting XeSS and FSR. |
| RT quality and texture LOD fields | Existing title settings with existing offsets and effect timing; grouped into RT and Textures categories. Their host effect remains unverified. |
| Controller remapping, vibration, dead zone, HUD items | Existing Pad and HUD pages retained. |
| Menu mouse, sensitivity, bindings | Existing MnK controls for title UI/gameplay, independent from the new F10 pointer navigation. |

## Remaining behavior gaps

| Bogdy feature | Required work before exposing an operational control |
|---|---|
| Full F10 sidebar and graphical neon scene | Pointer navigation now works with the existing compact grid tabs and rows. A full persistent sidebar and a visually separate scene would require broader overlay rendering/layout work. |
| Two-second held-input swallow | Review close-input source identities in Orbit hub; do not leak still-held closing key/button into title. |
| Vendor filtered settings and Expert-only advanced | Filter by actual selected adapter/backend and maintain reachable pages for saved cursor/index state; not merely vendor string heuristics. |
| Picture mode / startup preset bundles | Map to Orbit's launcher profile system and avoid replacing its validated graphics, output and FG switches. |
| Host VSync | Implement explicit swap-chain/present interval policy compatible with XeSS/FSR FG supplier pacing. Existing title sync_interval is not host VSync. |
| AMD Anti-Lag 2 cap | Confirm SDK/driver cap interface and integrate with frame pacing; existing Anti-Lag toggle retained. |
| Selectable sharpening algorithm | Implemented optional JAXE_SHARPENER=rcas/cas with existing NIS default, current copy/barriers and HDR/SDR variant compile tests. Hardware picture quality still requires validation. |
| DLSS Ray Reconstruction / Neural Rendering / neural rendering scale | New supported NVIDIA SDK integration and compatible denoiser/feature inputs; vendor-specific testing. |
| FSR HUDless switch | Verify FSR consumes the correctly phased HUDless resource; existing DLSS HUDless capture does not imply equivalent FSR usage. |
| NVAPI CPU-visible VRAM | Implemented optional JAXE_CVV=1 for selected NVIDIA adapter with expanded BAR and sufficient free aperture, only when native GPU upload heaps are unsupported. Existing fallback and direct-feed heap untouched. Hardware validation pending. |
| Reflex 2 Frame Warp | New SDK and camera/HUD-separated warp pipeline with swap-chain lifecycle and frame-generation incompatibility handling. |
| FPS mode | Explicit opt-in quality/traffic/shadow preset, compose settings without silently overriding individual choices. No FPS claim. |
| First person FOV | Validated title camera hook/offset and aspect ratio behavior. |
| Aim vignette, dark edges, heat haze | Verify independent title/shader effects and safe shader cache variants; no guessed toggles. |
| Discord presence, skip intro | Existing launch/gameplay hooks must support these semantics or implement opt-in behavior and correct lifecycle. |
| Draw distance scale | Composite title fields with per-field overrides, normal-value restore and settings manager ordering; independent LOD settings already available. |
| Crowd and traffic density | Title-version-specific verified population hooks and safe default 100% restore. |
| F9 performance overlay size | Real text-grid layout scale and fit-to-output support, preserve existing selectable HUD items. |
| Anisotropic filtering | Sampler creation override preserving non-anisotropic samplers and cache identity. |
| VRAM target / kept mips / inflate cache readouts | Display actual Orbit runtime configuration values, not borrowed Bogdy values. |
| Title RT preset Off/Lite/Full | Composite shadow and BVH fields with explicit reduced-quality disclosure. Host RT Off is a different option and already exposed. |
| DS triggers/haptics/lightbar/left-right strength | Existing master DualSense effects control and live/configured lightbar/combined trigger-strength internals; per-effect settings and distinct trigger-side overrides need mapped backend support. |

No unimplemented option is shown as functional. No new gameplay benchmarking was performed for this audit.
