//! Fail-closed correspondence of original Boolean equations and resource ports.
//! Forced propagation is followed only when needed by bounded deterministic
//! certificate search. The independent full equation/port check is authoritative.
use rcs::{description::{AffineBit, Component, Layer, Relation}, dsl::{Program, Request, Stage}};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

type Row=[AffineBit;3];
type Shape=[(bool,Vec<u8>);3];
fn row_shape(row: &Row) -> Shape {
    row.each_ref().map(|f|(f.constant,f.terms.iter().map(|i|(i%64) as u8).collect()))
}
fn sorted(mut form:AffineBit)->AffineBit {form.terms.sort_unstable();form}
fn rows(layer:&Layer)->Vec<Row> {
    assert_eq!(layer.left.len(),layer.right.len());assert_eq!(layer.left.len(),layer.add.len());
    layer.left.iter().zip(&layer.right).zip(&layer.add)
        .map(|((a,b),c)|[sorted(a.clone()),sorted(b.clone()),sorted(c.clone())]).collect()
}
#[derive(Default)]
struct Mapping(BTreeMap<u32,u32>);
impl Mapping {
    fn bind(&mut self,old:u32,new:u32,inserted:&mut Vec<(u32,u32)>)->bool {
        if let Some(&mapped)=self.0.get(&old) {return mapped==new;}
        if self.0.range(..old).next_back().is_some_and(|(_,v)|*v>=new)
            ||self.0.range(old..).next().is_some_and(|(_,v)|*v<=new) {return false;}
        self.0.insert(old,new);inserted.push((old,new));true
    }
    fn rollback(&mut self,inserted:&[(u32,u32)]) {
        for &(old,new) in inserted {assert_eq!(self.0.remove(&old),Some(new));}
    }
    fn forms(&mut self,old:&[AffineBit],new:&[AffineBit])->Option<Vec<(u32,u32)>> {
        if old.len()!=new.len(){return None;}
        let mut inserted=vec![];
        for (a,b) in old.iter().zip(new) {
            if a.constant!=b.constant||a.terms.len()!=b.terms.len() {
                self.rollback(&inserted);return None;
            }
            for (&x,&y) in a.terms.iter().zip(&b.terms) {
                if x%64!=y%64||!self.bind(x/64,y/64,&mut inserted) {
                    self.rollback(&inserted);return None;
                }
            }
        }
        Some(inserted)
    }
    fn form(&self,form:&AffineBit)->AffineBit {
        AffineBit {constant:form.constant,terms:form.terms.iter()
            .map(|i|64*self.0[&(i/64)]+i%64).collect()}
    }
}
#[derive(Serialize)]
pub struct SearchWork {
    pub initial_unmapped_words:usize,
    pub max_unmapped_words:usize,
    pub max_domain_size:usize,
    pub max_candidate_rows_examined:usize,
    pub max_attempted_bindings:usize,
    pub candidate_rows_examined:usize,
    pub attempted_bindings:usize,
    pub complete_candidates_checked_by_search:usize,
    pub candidate_domains:Vec<(u32,Vec<u32>)>,
    pub used_search:bool,
    pub complete_certificate_verified:bool,
}
impl Default for SearchWork {
    fn default()->Self {Self {initial_unmapped_words:0,max_unmapped_words:8,max_domain_size:256,
        max_candidate_rows_examined:1_000_000,max_attempted_bindings:50_000,
        candidate_rows_examined:0,attempted_bindings:0,complete_candidates_checked_by_search:0,
        candidate_domains:vec![],used_search:false,complete_certificate_verified:false}}
}
#[derive(Serialize)]
pub struct Correspondence {
    pub certificate_kind:&'static str,
    pub physical_ports_identical:bool,
    pub all_original_rows_and_port_bits_checked:bool,
    pub monotone_injective_word_map_preserves_bit_offsets:bool,
    pub original_boolean_rows:usize,
    pub forced_propagation_passes:usize,
    pub bounded_search:SearchWork,
    /// [old word, new word, mask of original bits used by rows/ports].
    pub mapped_words:Vec<(u32,u32,u64)>,
}
fn note_masks(forms:&[AffineBit],masks:&mut BTreeMap<u32,u64>) {
    for bit in forms.iter().flat_map(|f|&f.terms) {*masks.entry(bit/64).or_default()|=1u64<<(bit%64);}
}
fn mapped_rows_present(before:&[Row],after:&HashMap<Row,usize>,map:&Mapping,complete:bool)->bool {
    let mut required=HashMap::<Row,usize>::new();
    for row in before {
        if row.iter().flat_map(|f|&f.terms).any(|bit|!map.0.contains_key(&(bit/64))) {
            if complete {return false;} else {continue;}
        }
        let mapped=row.each_ref().map(|form|map.form(form));
        let count=required.entry(mapped).or_default();*count+=1;
    }
    required.into_iter().all(|(row,count)|after.get(&row).copied().unwrap_or(0)>=count)
}
/// Independent acceptance checker: all old equations with multiplicity and all
/// old port bit expressions, not search heuristics or uniqueness of the map.
fn certificate_valid(old:&Component,new:&Component,before:&[Row],after:&HashMap<Row,usize>,map:&Mapping)->bool {
    if map.0.iter().any(|(&a,&b)|a>=old.witness_words||b>=new.witness_words)
        ||map.0.values().zip(map.0.values().skip(1)).any(|(a,b)|a>=b)
        ||old.left.len()!=new.left.len()||old.right.len()!=new.right.len() {return false;}
    if !mapped_rows_present(before,after,map,true) {return false;}
    for (a,b) in old.left.iter().chain(&old.right).zip(new.left.iter().chain(&new.right)) {
        if a.len()!=b.len(){return false;}
        for (a,b) in a.iter().zip(b) {
            for bit in 0..64 {
                let a=sorted(a.bit(bit));
                if a.terms.iter().any(|i|!map.0.contains_key(&(i/64)))||map.form(&a)!=sorted(b.bit(bit)) {return false;}
            }
        }
    }
    true
}
fn search(id:usize,old:&Component,new:&Component,before:&[Row],after:&HashMap<Row,usize>,
    domains:&[(u32,Vec<u32>)],at:usize,map:&mut Mapping,work:&mut SearchWork)->bool {
    if at==domains.len() {
        work.complete_candidates_checked_by_search+=1;
        return certificate_valid(old,new,before,after,map);
    }
    let (word,values)=&domains[at];
    for &value in values {
        work.attempted_bindings+=1;
        assert!(work.attempted_bindings<=work.max_attempted_bindings,
            "bounded certificate search limit exceeded component {id}: {} > {} attempts",work.attempted_bindings,work.max_attempted_bindings);
        let mut inserted=vec![];
        if map.bind(*word,value,&mut inserted) {
            if mapped_rows_present(before,after,map,false)&&search(id,old,new,before,after,domains,at+1,map,work) {return true;}
            map.rollback(&inserted);
        }
    }
    false
}
pub fn compare(id:usize,old:&Component,new:&Component)->Correspondence {
    if old==new||!matches!(&old.relation,Relation::R1cs {..}) {
        assert_eq!(old,new,"non-Boolean original component changed: {id}");
        let mut masks=BTreeMap::new();
        if let Relation::R1cs {constraints}=&old.relation {
            for row in rows(constraints){note_masks(&row,&mut masks);}
            for word in old.left.iter().chain(&old.right).flatten() {
                let forms:Vec<_>=(0..64).map(|bit|word.bit(bit)).collect();note_masks(&forms,&mut masks);
            }
        } else {masks.extend((0..old.witness_words).map(|w|(w,u64::MAX)));}
        return Correspondence {physical_ports_identical:true,all_original_rows_and_port_bits_checked:true,
            certificate_kind:"byte-exact component identity",
            monotone_injective_word_map_preserves_bit_offsets:true,
            original_boolean_rows:old.local_r1cs().map_or(0,|layer|layer.left.len()),forced_propagation_passes:0,
            bounded_search:SearchWork {complete_certificate_verified:true,..SearchWork::default()},
            mapped_words:masks.into_iter().map(|(w,mask)|(w,w,mask)).collect()};
    }
    let Relation::R1cs {constraints:before}=&old.relation else {unreachable!()};
    let Relation::R1cs {constraints:after}=&new.relation else {panic!("Boolean relation changed kind: {id}")};
    let before=rows(before);let after=rows(after);
    let mut map=Mapping::default();let mut masks=BTreeMap::new();
    assert_eq!(old.left.len(),new.left.len(),"sent/call port count {id}");
    assert_eq!(old.right.len(),new.right.len(),"received/call port count {id}");
    for (a,b) in old.left.iter().chain(&old.right).zip(new.left.iter().chain(&new.right)) {
        assert_eq!(a.len(),b.len(),"resource tuple width {id}");
        for (a,b) in a.iter().zip(b) {
            let a:Vec<_>=(0..64).map(|bit|sorted(a.bit(bit))).collect();
            let b:Vec<_>=(0..64).map(|bit|sorted(b.bit(bit))).collect();
            assert!(map.forms(&a,&b).is_some(),"port has no monotone bit-offset-preserving map: {id}");
            note_masks(&a,&mut masks);
        }
    }
    let mut exact=HashMap::<Row,usize>::new();
    for row in &after {*exact.entry(row.clone()).or_default()+=1;}
    for row in &before {note_masks(row,&mut masks);}
    let identity=Mapping(masks.keys().map(|&word|(word,word)).collect());
    if certificate_valid(old,new,&before,&exact,&identity) {
        return Correspondence {certificate_kind:"independently verified identity candidate",
            physical_ports_identical:old.left==new.left&&old.right==new.right,
            all_original_rows_and_port_bits_checked:true,monotone_injective_word_map_preserves_bit_offsets:true,
            original_boolean_rows:before.len(),forced_propagation_passes:0,
            bounded_search:SearchWork {complete_certificate_verified:true,..SearchWork::default()},
            mapped_words:masks.into_iter().map(|(word,mask)|(word,word,mask)).collect()};
    }
    let mut by_shape=HashMap::<Shape,Vec<usize>>::new();
    for (index,row) in after.iter().enumerate(){by_shape.entry(row_shape(row)).or_default().push(index);}
    let mut passes=0;
    while masks.keys().any(|word|!map.0.contains_key(word)) {
        passes+=1;let prior=map.0.len();
        for row in &before {
            if row.iter().flat_map(|f|&f.terms).all(|bit|map.0.contains_key(&(bit/64))) {continue;}
            let candidates=by_shape.get(&row_shape(row)).unwrap_or_else(||panic!("missing original row shape: {id}"));
            let mut common:Option<BTreeMap<u32,u32>>=None;
            for &candidate in candidates {
                if let Some(inserted)=map.forms(row,&after[candidate]) {
                    let bindings:BTreeMap<_,_>=inserted.iter().copied().collect();
                    map.rollback(&inserted);
                    match &mut common {
                        None=>common=Some(bindings),
                        Some(forced)=>forced.retain(|old,new|bindings.get(old).is_some_and(|value|*value==*new)),
                    }
                }
            }
            let forced=common.unwrap_or_else(||panic!("no compatible original row correspondence: {id}"));
            for (old,new) in forced {assert!(map.bind(old,new,&mut vec![]));}
        }
        if map.0.len()==prior {break;}
    }
    let unknown:Vec<_>=masks.keys().filter(|w|!map.0.contains_key(*w)).copied().collect();
    let mut completed=Mapping(map.0.clone());
    let identity_completion=unknown.iter().all(|&word|completed.bind(word,word,&mut vec![]));
    if identity_completion&&certificate_valid(old,new,&before,&exact,&completed) {
        return Correspondence {certificate_kind:"independently verified forced map completed by identity",
            physical_ports_identical:old.left==new.left&&old.right==new.right,
            all_original_rows_and_port_bits_checked:true,monotone_injective_word_map_preserves_bit_offsets:true,
            original_boolean_rows:before.len(),forced_propagation_passes:passes,
            bounded_search:SearchWork {initial_unmapped_words:unknown.len(),complete_certificate_verified:true,..SearchWork::default()},
            mapped_words:masks.into_iter().map(|(word,mask)|(word,completed.0[&word],mask)).collect()};
    }
    let mut work=SearchWork {initial_unmapped_words:unknown.len(),used_search:!unknown.is_empty(),..SearchWork::default()};
    assert!(unknown.len()<=work.max_unmapped_words,"bounded certificate unknown-word limit component {id}: {} > {}",unknown.len(),work.max_unmapped_words);
    if !unknown.is_empty() {
        let mut domains=vec![];
        for word in unknown {
            let mut domain:Option<BTreeSet<u32>>=None;
            for row in before.iter().filter(|row|row.iter().flat_map(|f|&f.terms).any(|i|i/64==word)) {
                let mut possible=BTreeSet::new();
                for &candidate in &by_shape[&row_shape(row)] {
                    work.candidate_rows_examined+=1;
                    assert!(work.candidate_rows_examined<=work.max_candidate_rows_examined,
                        "bounded domain-construction limit exceeded component {id}");
                    if let Some(inserted)=map.forms(row,&after[candidate]) {
                        possible.insert(inserted.iter().find(|(old,_)|*old==word).unwrap().1);
                        map.rollback(&inserted);
                    }
                }
                match &mut domain {None=>domain=Some(possible),Some(values)=>values.retain(|v|possible.contains(v))}
            }
            let values:Vec<_>=domain.expect("unmapped word must occur in an old row").into_iter().collect();
            assert!(!values.is_empty()&&values.len()<=work.max_domain_size,
                "bounded certificate domain size component {id}, old word {word}: {}",values.len());
            domains.push((word,values));
        }
        work.candidate_domains=domains.clone();
        assert!(search(id,old,new,&before,&exact,&domains,0,&mut map,&mut work),
            "no complete checked source correspondence component {id}: {} attempts, {} complete candidates",work.attempted_bindings,work.complete_candidates_checked_by_search);
    }
    assert!(certificate_valid(old,new,&before,&exact,&map),"complete original equation/port certificate failed: {id}");
    work.complete_certificate_verified=true;
    assert!(map.0.iter().all(|(&a,&b)|a<old.witness_words&&b<new.witness_words));
    Correspondence {certificate_kind:if work.used_search {"bounded residual certificate search"} else {"forced word map"},
        physical_ports_identical:old.left==new.left&&old.right==new.right,
        all_original_rows_and_port_bits_checked:true,monotone_injective_word_map_preserves_bit_offsets:true,
        original_boolean_rows:before.len(),forced_propagation_passes:passes,
        bounded_search:work,
        mapped_words:masks.into_iter().map(|(a,mask)|(a,map.0[&a],mask)).collect()}
}

/// Additional functional evidence, not a replacement for the complete equation
/// correspondence. Identical conditional request replies are supplied on both
/// sides; guards may reject these off-domain synthetic argument patterns.
pub fn paired_kernel_controls(old:&Program,new:&Program,maps:&[Correspondence])->usize {
    let mut checked=0;
    for id in 0..855 {
        let a=old.kernel(id as u32).unwrap();let b=new.kernel(id as u32).unwrap();
        assert_eq!(a.input_words(),b.input_words());assert_eq!(a.output_words(),b.output_words());
        for pattern in 0..2 {
            let arguments:Vec<_>=(0..a.input_words()).map(|i|if pattern==0 {0} else {
                (i as u64+1).wrapping_mul(0x9e3779b97f4a7c15)^(id as u64)}).collect();
            let mut left=a.start(&arguments).unwrap();let mut right=b.start(&arguments).unwrap();
            let mut done=false;
            for event in 0..10_000 {
                match (left,right) {
                    (Stage::Finished(a),Stage::Finished(b))=>{
                        assert_eq!(a.outputs,b.outputs,"logical return drift {id}");
                        assert_eq!(a.frames[0].0,id as u32);assert_eq!(b.frames[0].0,id as u32);
                        let x=&a.frames[0].1;let y=&b.frames[0].1;
                        for &(old,new,mask) in &maps[id].mapped_words {
                            assert_eq!(x[old as usize]&mask,y[new as usize]&mask,"paired used-wire value drift {id}");
                        }
                        for (a,b) in old.source.components[id].left.iter().chain(&old.source.components[id].right)
                            .zip(new.source.components[id].left.iter().chain(&new.source.components[id].right)) {
                            let a:Vec<_>=a.iter().map(|w|w.evaluate(x)).collect();
                            let b:Vec<_>=b.iter().map(|w|w.evaluate(y)).collect();
                            assert_eq!(a,b,"paired actual resource tuple drift {id}");
                        }
                        checked+=1;done=true;break;
                    },
                    (Stage::Waiting(a,ca),Stage::Waiting(b,cb))=>{
                        match (a,b) {
                            (Request::Call {target:a,arguments:x},Request::Call {target:b,arguments:y})=>{assert_eq!(a,b);assert_eq!(x,y);},
                            (Request::Advice {site:a,context:x},Request::Advice {site:b,context:y})=>{assert_eq!(a,b);assert_eq!(x,y);},
                            _=>panic!("conditional request kind drift {id}"),
                        }
                        assert_eq!(ca.expected_words(),cb.expected_words());
                        let response:Vec<_>=(0..ca.expected_words()).map(|i|if pattern==0 {0} else {
                            (i as u64+event+1).wrapping_mul(0xd6e8feb86659fd93)}).collect();
                        left=ca.resume(&response).unwrap();right=cb.resume(&response).unwrap();
                    },
                    _=>panic!("conditional kernel suspension drift {id}"),
                }
            }
            assert!(done,"conditional kernel event bound {id}");
        }
    }
    checked
}

pub fn raw_prefix(original:&[u8],restricted:&[u8]) {
    use rcs::programs::evm::circuit::{NamedCircuit,Gate};
    let old:Vec<NamedCircuit>=serde_json::from_slice(original).unwrap();
    let new:Vec<NamedCircuit>=serde_json::from_slice(restricted).unwrap();
    assert_eq!(old.len(),855);assert_eq!(new.len(),855);
    for (id,(a,b)) in old.iter().zip(&new).enumerate() {
        assert_eq!(a.name,b.name);assert_eq!(a.circuit.input_bits,b.circuit.input_bits);
        assert!(a.circuit.gates.len()<=b.circuit.gates.len());
        for (a,b) in a.circuit.gates.iter().zip(&b.circuit.gates) {
            assert!(match (a,b) {
                (Gate::Constant {value:a},Gate::Constant {value:b})=>a==b,
                (Gate::Xor {left:a,right:b},Gate::Xor {left:c,right:d})|
                (Gate::And {left:a,right:b},Gate::And {left:c,right:d})=>a==c&&b==d,
                _=>false,
            },"original raw gate changed: {id}");
        }
        assert_eq!(a.circuit.outputs.as_slice(),&b.circuit.outputs[..a.circuit.outputs.len()]);
        assert_eq!(a.zero_inputs,b.zero_inputs);
        assert_eq!(a.zero_outputs.as_slice(),&b.zero_outputs[..a.zero_outputs.len()]);
        assert!(b.zero_outputs[a.zero_outputs.len()..].iter().all(|&bit|
            bit>=a.circuit.outputs.len()&&bit<b.circuit.outputs.len()&&bit%64==0));
        assert!(a.sends==b.sends,"raw sent ports changed {id}");
        assert!(a.receives==b.receives,"raw received ports changed {id}");
        assert_eq!(a.calls.len(),b.calls.len());
        for (a,b) in a.calls.iter().zip(&b.calls){assert_eq!(a.callee,b.callee);assert!(a.arguments==b.arguments);assert!(a.results==b.results);}
        let returns=|c:&NamedCircuit|c.returns.unwrap_or(if c.sends.is_empty()&&c.receives.is_empty(){c.circuit.outputs.len()/64}else{0});
        assert_eq!(returns(a),returns(b));
    }
}
