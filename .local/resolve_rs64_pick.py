from pathlib import Path
import subprocess,re
old=lambda f:subprocess.check_output(['git','show','4bfb3e4:'+f],text=True)
source=lambda f:subprocess.check_output(['git','show','66f3048:'+f],text=True)
paused=Path('/home/codex/work/lean-agents/axis-rmfe-subprotocols')
# Preserve the proven EVM cubic implementation; the RS64 skip reduces to its
# existing generic weighted cubic interface.
Path('src/verifier/prover/cubic.rs').write_text(old('src/verifier/prover/cubic.rs'))
Path('src/verifier/quadratic.rs').write_bytes((paused/'src/verifier/quadratic.rs').read_bytes())
Path('src/verifier/rs64.rs').write_bytes((paused/'src/verifier/rs64.rs').read_bytes())
p=Path('src/verifier/mod.rs');s=p.read_text().replace('mod rs64;','pub(crate) mod rs64;');p.write_text(s)
p=Path('README.md');s=p.read_text();s=re.sub(r'^<<<<<<<[^\n]*\n(.*?)^=======[^\n]*\n(.*?)^>>>>>>>[^\n]*\n',lambda m:m[1]+m[2],s,flags=re.M|re.S);p.write_text(s)
p=Path('src/verifier/shape.rs');s=old('src/verifier/shape.rs');m=source('src/verifier/shape.rs');a=m.index('pub enum BooleanBackend');b=m.index('#[derive',a);x=s.index('pub enum BooleanBackend');y=s.index('#[derive',x);s=s[:x]+m[a:b]+s[y:];s=s.replace('(program.profile.boolean != BooleanBackend::Rmfe16 || y >= 4)','y >= program.profile.boolean.low()');p.write_text(s)
p=Path('src/verifier/prover/layer.rs');s=old('src/verifier/prover/layer.rs');m=source('src/verifier/prover/layer.rs')
a=m.index('fn packed_rs64(');b=m.index('struct Bus {',a);s=s.replace('struct Bus {',m[a:b]+'struct Bus {',1)
a=s.index('    let low = if s.program.profile.boolean');b=s.index('    drop(setup_span);',a)
x=m.index('    let backend = s.program.profile.boolean;');y=m.index('    let bus =',x)
block=m[x:y]
start=block.index('        BooleanBackend::Ordinary => (')
block=block[:start]+'''        BooleanBackend::Ordinary => (
            ordinary_boolean(parts,[s.y(),s.z(),s.a(),0],vec![Weight {scale:ONE,axes:eq_axes(&q,0)}]), vec![]),
    };
'''
s=s[:a]+block+s[b:]
a=s.index('        let mut norm = tracing::info_span!("Common RMFE normalization")');b=s.index('        for _ in 0..4 {',a)
x=m.index('        let mut norm = if backend == BooleanBackend::Rs64');y=m.index('        for _ in 0..low {',x)
s=s[:a]+m[x:y]+s[b:].replace('        for _ in 0..4 {','        for _ in 0..low {',1)
s=s.replace('if low == 4 {','if low != 0 {').replace('if matches!(axis, LayerAxis::Pack(0)) {','if self.schedule.keccak_only(axis) {')
p.write_text(s)
