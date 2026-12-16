# jaxe

An Xbox Series compatibility layer for Windows, tuned for AMD Radeon cards (RX 6000 and newer).

**Download:** [latest release](https://git.gtahub.st/MrEikka/jaxe/releases/latest). Unpack into a new folder, run
`jaxe Launcher.cmd`, pick your own copy's folder, choose your graphics card's profile (yours is marked) and press Play. The first start compiles
shaders once (a progress bar shows it).

No game files are included. Licensed under the GNU General Public License v3.0 or later (see LICENSE); a modified
version of GPL-3.0 code. Bundled third-party parts keep their own licences (Intel XeSS, AMD FidelityFX, OptiScaler, the mod menu).


## Bogdy launcher and F10 review

Aurora v0.3.0 adapts categorized F10 navigation and restart-setting ideas from
ByBogdy/victory-bogdy engine v2.4.0 (c04aca807b4d06e7c4804273bcea3725d55d1eba),
and management-feature ideas from launcher 1.7.3
(8fbff64e3f27ea65d22941468564532bd80ece9d), GPL-3.0/GPL-3.0-or-later.
https://git.gtahub.st/ByBogdy/victory-bogdy
Original upstream notices and authorship remain with that project and the
projects credited in its NOTICE. Aurora keeps its own engine, assets, branding,
normal launch route and dependency licenses. See docs-F10-compatibility.md for
backend-dependent features that are not claimed as implemented.

The optional heat-haze pattern port follows Bogdy's attribution to Darner /
VIda (TrustNo1, GPL-3.0 / GPL-3.0-or-later, release v2026.12.04.01).
NVIDIA model files are not added by these source ports; vendor SDK/runtime
components keep their own licenses and capability requirements.
