//! Compiles D3D12 Memory Allocator and the layer's two C functions over it (`d3d12ma/`), for
//! `src/texheap.rs`. Only a Windows target has D3D12.

#[path = "../../shaders/compiler.rs"]
mod compiler;

fn build_xess_clarity() {
    let shader = "../../shaders/aurora/xess_clarity.hlsl";
    println!("cargo:rerun-if-changed={shader}");
    println!("cargo:rerun-if-changed=../../shaders/compiler.rs");
    println!("cargo:rerun-if-env-changed=DXC");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo output folder"));
    for (name, directional, shared) in [
        ("xess_clarity.dxil", false, false),
        ("xess_directional.dxil", true, true),
        ("xess_clarity_shared.dxil", false, true),
    ] {
        let mut dxc = std::process::Command::new(compiler::dxc());
        dxc.args(["-nologo", "-T", "cs_6_0", "-E", "main", "-HV", "2021", "-O3", "-WX", "-Qstrip_reflect"]);
        if directional {
            dxc.args(["-D", "AURORA_DIRECTIONAL=1"]);
        }
        if shared {
            dxc.args(["-D", "AURORA_SHARED_SAMPLES=1"]);
        }
        let status = dxc.arg(shader).arg("-Fo").arg(out.join(name)).status()
            .expect("Aurora XeSS clarity requires the Windows SDK dxc compiler or DXC");
        assert!(status.success(), "XeSS clarity shader compilation failed: {name}");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=d3d12ma");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    build_xess_clarity();
    println!("cargo:rerun-if-changed=d3d12ma/rgp_markers.cpp");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file("d3d12ma/rgp_markers.cpp")
        .compile("orbit_rgp_markers");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include("d3d12ma")
        .file("d3d12ma/D3D12MemAlloc.cpp")
        .file("d3d12ma/shim.cpp")
        .warnings(false)
        .compile("jaxe_d3d12ma");
    cc::Build::new()
        .file("d3d12ma/seh_guard.c")
        .warnings(false)
        .compile("jaxe_seh_guard");
}
