"""Build and test the isolated C++/Rust descriptor prototype. No Cargo dependencies."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import statistics
import subprocess

here = Path(__file__).resolve().parent
root = here.parents[2]
parser = argparse.ArgumentParser()
parser.add_argument('--runs', type=int, default=3)
parser.add_argument('--sanitizers', action='store_true', help='Run the separate C++ oracle with ASan/UBSan on Linux')
args = parser.parse_args()
if args.runs < 1:
    parser.error('--runs must be positive')
out = root / 'target' / 'cpp-hotpath-probe'
out.mkdir(parents=True, exist_ok=True)
windows = platform.system() == 'Windows'
channel = re.search(r'channel\s*=\s*"([^"]+)"', (root/'rust-toolchain.toml').read_text())[1]
rustup = shutil.which('rustup')
if not rustup:
    candidate = Path.home()/'.cargo'/'bin'/('rustup.exe' if windows else 'rustup')
    if candidate.is_file():
        rustup = str(candidate)
if not rustup:
    raise RuntimeError('Rustup is required for the pinned Rust toolchain')
subprocess.run([rustup,'toolchain','install',channel,'--profile','minimal'], check=True)
rust = [rustup,'run',channel,'rustc']
cpp = os.environ.get('CXX') or ('cl.exe' if windows else 'c++')
def command(argv):
    print('RUN', ' '.join(map(str,argv)), flush=True)
    subprocess.run(list(map(str,argv)), cwd=root, check=True)

cpp_version = subprocess.run([cpp] if windows else [cpp,'--version'], capture_output=True, text=True)
metadata = {
    'platform': platform.platform(),
    'machine': platform.machine(),
    'cpu': os.environ.get('PROCESSOR_IDENTIFIER') if windows else next(
        (line.split(':',1)[1].strip() for line in Path('/proc/cpuinfo').read_text().splitlines()
         if line.startswith('model name')), platform.processor()),
    'logical_cpus': os.cpu_count(),
    'rust': subprocess.check_output(rust+['-vV'], text=True),
    'cpp': (cpp_version.stdout+cpp_version.stderr).strip().splitlines()[:5],
    'runs': args.runs,
    'git_dirty': bool(subprocess.check_output(['git','status','--porcelain'],cwd=root,text=True).strip()),
    'source_sha256': {str(p.relative_to(root)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [
        here/'main.rs',here/'descriptor_slots.cpp',here/'descriptor_slots.h',here/'sanitizer_test.cpp',here/'run.py',
        root/'crates/jaxe-gpu/src/descriptor/slots.rs']},
    'baseline_commit': '4df7d345e57f5bbac066f5ee9134b61dac40ee15',
    'git_commit': subprocess.check_output(['git','rev-parse','HEAD'], cwd=root, text=True).strip(),
    'rust_flags': ['--edition=2024','-Copt-level=3','-Ccodegen-units=1'],
    'cpp_flags': ['/std:c++20','/O2','/EHsc','/MD','/W4','/WX'] if windows else ['-std=c++20','-O3','-fno-exceptions','-fno-rtti','-Wall','-Wextra','-Werror'],
}
print(json.dumps(metadata,indent=2),flush=True)
if windows:
    obj = out/'descriptor_slots.obj'
    command([cpp,'/nologo','/c',*metadata['cpp_flags'],here/'descriptor_slots.cpp',f'/Fo{obj}'])
    command(['lib.exe','/nologo',f'/OUT:{out / "cpp_slots.lib"}',obj])
else:
    obj = out/'descriptor_slots.o'
    command([cpp,*metadata['cpp_flags'],'-c',here/'descriptor_slots.cpp','-o',obj])
    command(['ar','rcs',out/'libcpp_slots.a',obj])
exe = out/('cpp-probe.exe' if windows else 'cpp-probe')
command([*rust,here/'main.rs',*metadata['rust_flags'],'-L',f'native={out}','-l','static=cpp_slots','-o',exe])
if args.sanitizers:
    if windows:
        raise RuntimeError('This sanitizer configuration targets Linux')
    sanitized = out/'cpp-oracle-sanitized'
    command([cpp,'-std=c++20','-O1','-g','-fno-omit-frame-pointer','-fsanitize=address,undefined',
             '-Wall','-Wextra','-Werror',here/'descriptor_slots.cpp',here/'sanitizer_test.cpp','-o',sanitized])
    # Leak detection requires process tracing that some execution hosts do
    # not provide. Address and undefined-behavior checks remain enabled.
    sanitizer_env = dict(os.environ, ASAN_OPTIONS='detect_leaks=0:halt_on_error=1', UBSAN_OPTIONS='halt_on_error=1')
    subprocess.run([str(sanitized)], cwd=root, env=sanitizer_env, check=True)
    metadata['cpp_sanitizer_oracle'] = 'ASan/UBSan passed, leak detection excluded'
else:
    metadata['cpp_sanitizer_oracle'] = 'not run'
    oracle = out/('cpp-oracle.exe' if windows else 'cpp-oracle')
    if windows:
        command([cpp,'/nologo',*metadata['cpp_flags'],here/'descriptor_slots.cpp',here/'sanitizer_test.cpp',
                 f'/Fo{out}{os.sep}',f'/Fe{oracle}'])
    else:
        command([cpp,*metadata['cpp_flags'],here/'descriptor_slots.cpp',here/'sanitizer_test.cpp','-o',oracle])
    command([oracle])
metadata['cpp_scalar_oracle'] = 'passed (200000 seeded operations plus invalid requests)'
rows = []
checks = []
for run in range(1,args.runs+1):
    result = subprocess.run([str(exe)], cwd=root, check=True, capture_output=True, text=True)
    (out/f'run-{run}.txt').write_text(result.stdout, encoding='utf-8')
    print(result.stdout,end='',flush=True)
    for line in result.stdout.splitlines():
        fields = line.split('\t')
        if fields[0] == 'CHECKS':
            checks.append(int(fields[1]))
        if fields[0] == 'RESULT':
            _,group,scenario,implementation,median,low,high = fields
            rows.append({'run':run,'group':group,'scenario':scenario,'implementation':implementation,
                         'median_ns':float(median),'min_ns':float(low),'max_ns':float(high)})
summary = []
keys = sorted({(r['group'],r['scenario'],r['implementation']) for r in rows})
for group,scenario,implementation in keys:
    matched = [r['median_ns'] for r in rows if (r['group'],r['scenario'],r['implementation'])==(group,scenario,implementation)]
    summary.append({'group':group,'scenario':scenario,'implementation':implementation,
                    'median_of_run_medians_ns':statistics.median(matched),
                    'lowest_run_median_ns':min(matched),'highest_run_median_ns':max(matched)})
report = {'metadata':metadata,'correctness_checks_per_run':checks,'measurements':rows,'summary':summary,
          'limitations':[
              'Synthetic CPU fixtures. No D3D12, GPU, mutex contention, resource retirement, game FPS or image quality measurements.',
              'Compiler and ABI comparison for a partial port, not a universal language ranking.',
              'C++ release returns indices through a buffer. Rust iterator and buffered controls expose this partial-port integration cost.',
              'Default generic CPU targets. Separate C++ and Rust compilation with no cross-language LTO.',
          ]}
(out/'results.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
print('METADATA',json.dumps(metadata),flush=True)
print('SUMMARY',json.dumps(summary),flush=True)
print('Saved',out/'results.json',flush=True)
