"""Compile two output variants into a separate lab folder. Never install them."""
import argparse
from pathlib import Path
import re
import subprocess

here = Path(__file__).resolve().parent
base = here.parents[1] / "shaders" / "replace"
parser = argparse.ArgumentParser()
parser.add_argument("--dxc", default="dxc")
args = parser.parse_args()
dest = here.parents[1] / "target" / "aurora-output-probe"
dest.mkdir(parents=True, exist_ok=True)


def compile_shader(name, src):
    path = dest / (name + ".hlsl")
    path.write_text(src, encoding="utf8")
    binary = path.with_suffix(".dxil")
    asm = path.with_suffix(".asm")
    subprocess.run([args.dxc, "-T", "ps_6_6", "-E", "main", "-HV", "2021",
                    "-O3", "-Qstrip_reflect", str(path), "-Fo", str(binary),
                    "-Fc", str(asm)], check=True)
    ir = asm.read_text()
    # Compare signatures and count shader operations which could add bandwidth.
    interface = ir[ir.index("; Input signature:"):ir.index("; shader hash:")]
    calls = sorted(re.findall(r"call [^\n@]+@dx\.op\.((?:sample|texture|buffer|createHandle|rawBuffer|storeOutput|barrier)\w*)", ir))
    if not calls or "storeOutput" not in calls:
        raise RuntimeError("Unexpected shader disassembly")
    print(name, binary.stat().st_size, "bytes,", len(calls), "selected DXIL calls")
    return interface, calls


for variant in ["", "vignette"]:
    original = (base / variant / "7c649c422f6208e4.pixel.hlsl").read_text()
    # Fail on an upstream change instead of guessing the meaning of registers.
    for marker in ["float _4071 = asfloat(_3972);", "float _4073 = asfloat(_3974);",
                   "float _4068 = asfloat(_3973);", "float _4097 = asfloat(_4096);",
                   "float _4098 = mad(_4053.x, _4097, _4071);",
                   "float _4100 = mad(_4053.y, _4097, _4068);",
                   "float _4102 = mad(_4053.z, _4097, _4073);",
                   "_4132 = asuint(saturate(_4074));"]:
        if original.count(marker) != 1:
            raise ValueError(marker)
    start = original.index("    float _4098 =")
    end = original.index("\n}", start)
    replacement = """    SV_Target = AuroraOutput(float3(_4071, _4068, _4073), _4074, _4053, _4097, _4076);"""
    candidate = (here / "output.hlsli").read_text() + original[:start] + replacement + original[end:]
    reference = compile_shader("original-" + (variant or "plain"), original)
    result = compile_shader("aurora-" + (variant or "plain"), candidate)
    if result != reference:
        raise RuntimeError("Interface or memory operation counts changed")
