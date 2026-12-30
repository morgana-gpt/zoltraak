from pathlib import Path
import re
p=Path('tests/rs64.rs');s=p.read_text();a=s.index('fn key(');b=s.index('\nstruct Case',a);s=s[:a]+'''fn key(program: &Program, boolean: BooleanBackend) -> rcs::Result<Verifier> {
    Verifier::from_rcs(program,Profile { boolean, ..Default::default() })
}
'''+s[b:];s=s.replace('key.verify(&case.statement, &header, &proof).is_ok()','key.verify(&case.statement, &header, &proof)')
s=re.sub(r'(?m)^(\s*)([\w.]+\.verify\([^\n;]*\))\.unwrap\(\);$',r'\1assert!(\2);',s)
s=re.sub(r'assert!\(([\w.]+\.verify\([^\n;]*?\))\.is_err\(\)([^;\n]*?)\);',r'assert!(!\1\2);',s);p.write_text(s)
p=Path('tests/rs64_recursion.rs');s=p.read_text()
s=re.sub(r'(app\.verify\([^\n;]*?\))\.unwrap\(\)',lambda m:m[1].replace('app.verify(', 'app.verified_output(')+'.continue_value().unwrap()',s)
s=s.replace('app.verified_output(&pairs, &root).continue_value().unwrap();','assert!(app.verify(&pairs, &root));')
s=re.sub(r'assert!\(([\w.]+\.verify\([^\n;]*?\))\.is_err\(\)\);',r'assert!(!\1);',s);p.write_text(s)
p=Path('src/programs/aggregate/tests.rs');s=p.read_text().replace('assert!(app.verify(&pairs, &damaged).is_err());','assert!(!app.verify(&pairs, &damaged));');p.write_text(s)
p=Path('examples/boolean.rs');s=p.read_text().replace('Verifier::new(rcs::verifier::Program::from_rcs(','Verifier::from_rcs(').replace('    )?)?;','    )?;');s=s.replace('        key.verify(&statement, &header, &proof)?;','        if !key.verify(&statement, &header, &proof) { return Err("generated proof rejected".into()); }');p.write_text(s)
# Native-only vanishing is retained as an independent interpolation oracle.
p=Path('src/verifier/rs64.rs');s=p.read_text().replace('fn vanishing(n: usize, x: E)', '#[cfg(test)]\nfn vanishing(n: usize, x: E)');p.write_text(s)
