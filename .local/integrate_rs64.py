from pathlib import Path
import subprocess
master=lambda f:subprocess.check_output(['git','show','reference/master:'+f],text=True)
# Retain master's specialized RS64 layout, singleton batching and component
# folding alongside the existing EVM Boolean representation.
p=Path('src/verifier/prover/rs64_cubic.rs');p.write_text(master('src/verifier/prover/cubic.rs'))
folder=Path('src/verifier/prover/rs64_cubic');folder.mkdir(exist_ok=True)
for n in ['native','singles','sparse','tests']:
 src=Path('src/verifier/prover/cubic')/(n+'.rs');src.rename(folder/(n+'.rs'))
p=Path('src/verifier/prover/mod.rs');s=p.read_text().replace('mod rs64;','mod rs64;\nmod rs64_cubic;');p.write_text(s)
p=Path('src/verifier/prover/cubic.rs');s=p.read_text().replace('pub(super) struct Cubic {','pub(super) struct Cubic {\n    rs64: Option<Box<super::rs64_cubic::Cubic>>,',1).replace('        Self {\n            widths,','        Self {\n            rs64: None,\n            widths,',1)
marker='    pub fn from_boolean_rows('
pos=s.index(marker)
extra='''    /// Preserve the master's RS64-specific native layout and singleton folds.
    pub fn rs64(widths: [usize; 4], rows: Vec<Row>, weight: Weight, kappa: F128) -> Self {
        let rows = rows.into_iter().map(|r| super::rs64_cubic::Row { index: r.index, values: r.values }).collect();
        let weight = super::rs64_cubic::Weight { scale: weight.scale, axes: weight.axes };
        let mut result = Self::new(widths, vec![], vec![], kappa);
        result.rs64 = Some(Box::new(super::rs64_cubic::Cubic::new(widths, rows, weight, kappa)));
        result
    }
    pub fn native(widths: [usize; 4], parts: &[Part], weight: Weight) -> Self {
        let weight = super::rs64_cubic::Weight { scale: weight.scale, axes: weight.axes };
        let mut result = Self::new(widths, vec![], vec![], F128::ONE);
        result.rs64 = Some(Box::new(super::rs64_cubic::Cubic::native(widths, parts, weight)));
        result
    }
'''
s=s[:pos]+extra+s[pos:]
s=s.replace('    pub fn message(&self) -> [F128; 4] {','    pub fn message(&self) -> [F128; 4] {\n        if let Some(rs64) = &self.rs64 { return rs64.message(); }',1)
s=s.replace('    pub fn bind(&mut self, r: F128) {','    pub fn bind(&mut self, r: F128) {\n        if let Some(rs64) = &mut self.rs64 { rs64.bind(r); return; }',1)
s=s.replace('    pub fn next(&mut self) {','    pub fn next(&mut self) {\n        if let Some(rs64) = &mut self.rs64 { rs64.next(); return; }',1)
s=s.replace('    pub fn value(&self) -> Abc {','    pub fn value(&self) -> Abc {\n        if let Some(rs64) = &self.rs64 { return rs64.value(); }',1)
p.write_text(s)
p=Path('src/verifier/prover/layer.rs');s=p.read_text().replace('fn gate_rows(', 'pub(super) fn gate_rows(',1)
m=master('src/verifier/prover/layer.rs')
a=m.index('fn packed_rs64(');b=m.index('struct Bus {',a)
rs=m[a:b].replace('Cubic::new(', 'Cubic::rs64(')
s=s.replace('struct Bus {',rs+'struct Bus {',1)
s=s.replace('if matches!(axis, LayerAxis::Pack(0)) {','if self.schedule.keccak_only(axis) {')
a=s.index('    let low = if s.program.profile.boolean');b=s.index('    drop(setup_span);',a)
s=s[:a]+'''    let backend = s.program.profile.boolean;
    let low = backend.low();
    let widths = [s.y()-low,s.z(),s.a(),low];
    let weight = Weight {scale:ONE,axes:eq_axes(&tau,low)};
    let nat = if backend == BooleanBackend::Rs64 {
        Cubic::native(widths,parts,weight)
    } else {
        Cubic::new(widths,gate_rows(parts,0,s.z(),s.a(),low),vec![weight],ONE)
    };
    let (bit,mu) = match backend {
        BooleanBackend::Rmfe16 => {
            let (bit,mu) = tracing::info_span!("Common RMFE projection").in_scope(||packed_boolean(ps,s,parts,&q));
            (bit,mu.to_vec())
        }
        BooleanBackend::Rs64 => tracing::info_span!("Common RS64 skip").in_scope(||packed_rs64(ps,s,parts,&q)),
        BooleanBackend::Ordinary => (ordinary_boolean(parts,[s.y(),s.z(),s.a(),0],vec![Weight {scale:ONE,axes:eq_axes(&q,0)}]),vec![]),
    };
'''+s[b:]
# Port master's six-coordinate normalization into the instrumented EVM path.
a=s.index('        let mut norm = tracing::info_span!("Common RMFE normalization")');b=s.index('        for _ in 0..4 {',a)
x=m.index('        let mut norm = if backend == BooleanBackend::Rs64');y=m.index('        for _ in 0..low {',x)
s=s[:a]+m[x:y]+s[b:].replace('        for _ in 0..4 {','        for _ in 0..low {',1)
s=s.replace('if low == 4 {','if low != 0 {')
# The bus must use the same backend's component/singleton layout.
a=s.index('    let sides = rows.map(');b=s.index('    Bus {',a)
old=s[a:b]
start=old.index('        Cubic::new(')
old=old[:start]+'''        let weight = Weight {scale:ONE,axes:axes.clone()};
        let widths = [s.y()-low,s.z(),upper,low];
        if s.program.profile.boolean == BooleanBackend::Rs64 {
            Cubic::rs64(widths,r,weight,ONE)
        } else { Cubic::new(widths,r,vec![weight],ONE) }
    });
'''
s=s[:a]+old+s[b:]
p.write_text(s)
