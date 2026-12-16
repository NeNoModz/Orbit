# Aurora v0.3 F10 compatibility review

Compared Bogdy engine v2.4.0 (c04aca807b4d06e7c4804273bcea3725d55d1eba), primarily `crates/bogdy-game/src/settings.rs` and `crates/bogdy-hle/src/settings/menu.rs`, against Orbit's pre2 engine. Launcher source reference: 1.7.3 (8fbff64).

This is a feature audit, not a performance comparison. Keep existing Orbit presets, graphics quality, frame pacing and XeSS FG. Pre2 defaults remain unchanged. Explicit FPS presets reduce selected graphics quality, crowd and traffic; they are optional and make no measured FPS claim.

## Available through existing backends

| Controls | Integration |
|---|---|
| Display, Upscaling & FG, Performance, Image, Ray tracing, Textures, Game, Controls, Pad, HUD, Advanced | Categorized settings menu; retained keyboard and pad navigation, per-page selection and scroll. Existing translation keys or English fallback. The full persistent category sidebar, previous/next header tabs and options are clickable; wheel navigates or changes an active edit. Hit testing uses the actual recorded panel generation and pixel layout. Windows pointer behavior still requires playtesting. |
| HDR10, host ray tracing, vignette, depth of field, weather fix, DLSS preset | Persisted startup choices. Launcher must pass the chosen option to the existing JAXE_HDR, JAXE_RT, JAXE_VIGNETTE, JAXE_DOF, JAXE_WEATHER_FIX, JAXE_DLSS_PRESET backend respectively. Absent/default leaves launcher presets intact. |
| Window mode, render resolution, upscaling, render scale, sharpening, FG, Anti-Lag, Reflex, texture detail, first-person, language | Existing Orbit controls. Keep unified FG line supporting XeSS and FSR. |
| RT quality and texture LOD fields | Existing title settings with existing offsets and effect timing; grouped into RT and Textures categories. Their host effect remains unverified. |
| Controller remapping, vibration, dead zone, HUD items | Existing Pad and HUD pages retained. |
| Menu mouse, sensitivity, bindings | Existing MnK controls for title UI/gameplay, independent from the new F10 pointer navigation. |

## Remaining behavior gaps

| Bogdy feature | Required work before exposing an operational control |
|---|---|
| Full F10 sidebar and graphical neon scene | Persistent sidebar implemented across settings, controls, pad and HUD pages, with shared raster geometry and click mapping. Existing theme/text renderer retained; Bogdy's separate graphical neon scene is not copied. Windows pointer/UI validation pending. |
| Held input after closing F10 | Retained Orbit's existing per-pad/button and keyboard hold-until-release masks. Sticks/triggers resume immediately; no arbitrary two-second delay added. |
| Vendor filtered settings and Expert-only advanced | Native vendor filtering uses actual selected adapter; launcher filters only unambiguous hardware. Explicit Advanced visibility control skips its tab in both directions, while saved settings keep applying. Default visible preserved; broader backend capability filtering remains. |
| Picture mode / startup preset bundles | Map to Orbit's launcher profile system and avoid replacing its validated graphics, output and FG switches. |
| Host VSync | Implemented startup JAXE_VSYNC with interval/tearing pairing; default unchanged. FG-provider and Radeon pacing need playtesting. |
| AMD Anti-Lag 2 cap | Startup cap mapped to existing SDK ApiDataV1.max_fps on every mode transition. Zero remains uncapped; existing XeSS FG disable guard retained. Driver pacing validation pending. |
| Selectable sharpening algorithm | Implemented optional JAXE_SHARPENER=rcas/cas with existing NIS default, current copy/barriers and HDR/SDR variant compile tests. Hardware picture quality still requires validation. |
| DLSS Ray Reconstruction / Neural Rendering / neural rendering scale | Source ports integrated with NVIDIA/capability/signed-model gates, SR/original fallback and retained GPU resources. Compile/tests and vendor hardware validation pending. Not available on Radeon. |
| FSR HUDless switch | Verified pre2 capture is already passed to FSR Configure.hudless after its interface composite and consumed by present. Added independent startup switch to omit this optional FSR input. Default remains on; DLSS/XeSS unchanged. Four-slot reservations now retain recording and FG-reader loans until their GPU work completes; reset/drop cancels unsubmitted metadata, busy/resize falls back without waiting. GPU stress validation pending. |
| NVAPI CPU-visible VRAM | Implemented optional JAXE_CVV=1 for selected NVIDIA adapter with expanded BAR and sufficient free aperture, only when native GPU upload heaps are unsupported. Existing fallback and direct-feed heap untouched. Hardware validation pending. |
| Reflex 2 Frame Warp | Initial NVIDIA signed-model native full-size path ported with separate interface-plane requirement. Embedded HUD compositions are refused to avoid warping text/UI. FG, scaled/HDR and embedded-HUD replay remain; input locks and missed-frame resets integrated. Not feature complete. |
| FPS mode | Runtime-only low local-shadow/reflection/mirror and small-object-cull overrides plus population multipliers. Explicit rows win; effective low values never serialize to settings.ini. Generated profile fields return on disabling. Compile/gameplay validation pending. |
| First person FOV | Ported exact-title-hash and prologue-checked optional startup hook, range 80–120 degrees. Compile and aspect/gameplay validation pending. |
| Heat haze | Opt-in no-haze path for named PS/CS programs with a unique verified instruction guard and branch target. Existing replacement/code rules preserved; per-program rule cache discriminator. Compile/image validation pending. |
| Aim and speed vignette | Exact full-build hash and both complete native guard sequences checked before a two-branch patch. Failed second write rolls back the first; failed rollback aborts startup. Off also suppresses associated spot-meter exposure changes; default code unchanged. Compile/gameplay validation pending. |
| Dark edges | Not ported. Current final-composite replacement variants consume gradient constants; stripping only exposure-grid gradient can introduce visible exposure blocks. Requires original native shader containers and coordinated replacement verification. |
| Discord presence | Not ported; requires an Aurora-owned application identity and correct opt-in activity lifecycle. |
| Skip intro | Not ported: donor matches video shape/frame count without proven content identity. Such a heuristic cannot guarantee similarly shaped TV/phone/cutscene clips remain untouched. Needs verified boot-video identity. |
| Draw distance scale | Restart-only 20–150% composite, using original captured object/grass/culling baselines without repeated-apply compounding. Explicit fields win; FPS culling is applied afterward. Launcher clears only generated profile values and respects final Extra overrides. Compile/gameplay validation pending. |
| Crowd and traffic density | Optional exact-title-hash/prologue-checked getter hooks. Failed groups retain 100% scale; default installs no hooks. Compile and gameplay validation pending. |
| F9 performance overlay size | Optional 50–200% startup scale applied only to the performance corner panel, retains DPI scaling and fits to the output. F10 and loading panels unchanged; default unchanged. Compile/UI validation pending. |
| Anisotropic filtering | F10 startup setting mapped to existing AURORA_AF backend (4x/8x/16x). Only eligible existing anisotropic samplers change; comparison/reduction/non-anisotropic samplers preserved. Default unchanged. |
| VRAM target / kept mips / inflate cache readouts | Textures page shows cached live Orbit used/budget/target and the actual kept-mip ceiling policy. No copied Bogdy budget or fictitious RAM inflate cache. Inflate-cache parity remains unported. |
| Title RT preset Off/Lite/Full | Runtime-only title-field preset with explicit individual choices taking precedence; launcher profile defaults restored when cleared. Off means lowest title shadow/BVH settings, not disabling host tracing. Does not yet port Bogdy's every-other-frame BVH refit policy. Compile/gameplay validation pending. |
| DS triggers/haptics/lightbar/left-right strength | Added independent adaptive-trigger/notch gate and L/R strength with legacy/live master precedence. F10 startup rows also map existing haptics and color backends. Default shared strength retained on both sides; ordinary motor output preserved. Compile/physical-controller validation pending. |

No unimplemented option is shown as functional. No new gameplay benchmarking was performed for this audit.
