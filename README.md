# Orbit
Ultra performance and ultra graphical compatibility layer 

## Aurora 0.3 • Experimental Windows x64 build

Orbit hosts an experimental fork of [Jaxe](https://git.gtahub.st/MrEikka/jaxe).
See [build instructions and test plan](AURORA.md) and [upstream notes](UPSTREAM.md).
The changes cover frame scheduling, texture sampling and shader cache reads.
Performance and visual quality on the RX 7800 XT remain unverified.

The [Windows workflow](../../actions/workflows/windows.yml) tests and builds
an overlay for a matching existing installation. It contains no game files.
See [license](LICENSE) and the third-party notices in the source tree.
