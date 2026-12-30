from pathlib import Path
import re
p=Path('README.md');s=p.read_text();s=re.sub(r'^<<<<<<<[^\n]*\n(.*?)^=======[^\n]*\n(.*?)^>>>>>>>[^\n]*\n',lambda m:m[1]+m[2],s,flags=re.M|re.S);p.write_text(s)
p=Path('src/verifier/quadratic.rs');s=p.read_text();s=re.sub(r'^<<<<<<<[^\n]*\n(.*?)^=======[^\n]*\n(.*?)^>>>>>>>[^\n]*\n',lambda m:m[1],s,flags=re.M|re.S)
a=s.index('use crate::{');b=s.index('use leanvm_verifier',a)
s=s[:a]+'''use crate::{E, Result, transcript::grinding_bits, verifier::{product,rmfe,rs64}};
'''+s[b:]
a=s.index('pub(super) fn reduce<');prefix=s[:a];body=s[a:]
for name in ['eq_kernel','dot','poly_eval','multilinear_eval','eq_eval']:
 body=re.sub(r'(?<![:\w])'+name+r'\(', 'T::F::'+name+'(', body)
for name in ['ZERO','ONE']:
 body=re.sub(r'(?<![:\w])'+name+r'\b','T::F::'+name,body)
body=body.replace('sum::<E>()','sum::<T::F>()')
body=body.replace('require(\n                T::F::dot(&rmfe::projection_weights(&qmu), &coeff) == T::F::ZERO,','t.check_equal(\n                T::F::dot(&rmfe::projection_weights(&qmu), &coeff), T::F::ZERO,')
body=body.replace('require(\n            pending[1] == T::F::multilinear_eval(&mu, &lowpoint)? * merged,','t.check_equal(\n            pending[1], T::F::multilinear_eval(&mu, &lowpoint)? * merged,')
body=body.replace('&rs64::inner()[..1 << m]', '&rs64::inner()[..1 << m].iter().copied().map(T::F::constant).collect::<Vec<_>>()')
p.write_text(prefix+body)
p=Path('src/verifier/rs64.rs');s=p.read_text().replace('use crate::transcript::{ONE, ZERO};','use crate::transcript::{ONE, ZERO};\nuse crate::verifier::protocol::Scalar;')
a=s.index('fn lagrange(');b=s.index('/// The weights of 128',a)
s=s[:a]+'''fn lagrange<F: Scalar>(n: usize, first: usize, z: F) -> [F;64] {
    // Polynomial Lagrange evaluation works at every node and in symbolic
    // verifier extraction. Only the public constant derivative is inverted.
    let points=bytes();
    let factors:Vec<F>=points[..n].iter().map(|&p|z+F::constant(E::new(p,0))).collect();
    let mut prefix=vec![F::ONE;n+1];
    for i in 0..n { prefix[i+1]=prefix[i]*factors[i]; }
    let mut suffix=vec![F::ONE;n+1];
    for i in (0..n).rev() { suffix[i]=suffix[i+1]*factors[i]; }
    let derivative=points[1..n].iter().fold(ONE,|v,&p|v*E::new(p,0));
    let inverse=F::constant(derivative.inv());
    std::array::from_fn(|i|prefix[first+i]*suffix[first+i+1]*inverse)
}

/// The weight of each instance of a pack in a claim at z.
pub fn weights<F:Scalar>(z:F)->[F;64] { lagrange(64,0,z) }

/// The degree-below-128 polynomial that is zero on S and takes values on L.
pub fn evaluate<F:Scalar>(values:&[F],z:F)->F {
    lagrange(128,64,z).into_iter().zip(values).map(|(w,&v)|w*v).sum()
}

'''+s[b:];p.write_text(s)
