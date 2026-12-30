pub use rcs::{E,K};
#[path="../src/word_chiplets/bit_bridge.rs"]mod bridge;
use bridge::*;
use primitives::field::F128;
use primitives::transcript::ProverState;
fn step(seed:&mut u64)->u64{*seed^=*seed<<13;*seed^=*seed>>7;*seed^=*seed<<17;*seed}
fn rand(seed:&mut u64)->E{E::new(step(seed),step(seed))}
fn eq(r:&[E],u:usize)->E{r.iter().enumerate().fold(E::ONE,|s,(i,&v)|s*if u>>i&1==0{E::ONE+v}else{v})}
fn main(){
 let mut seed=0x6272696467655f31u64;
 let mut checked=0;
 for bits in 0..=8usize {
  let domain:usize=1<<bits;
  for live in [0,1,domain/2,domain.saturating_sub(1),domain] {
   let point:Vec<_>=(0..bits).map(|_|rand(&mut seed)).collect();
   let words:Vec<_>=(0..live).map(|_|step(&mut seed)).collect();
   let slices=slice_claims(&words,&point).unwrap();
   let map=RingMap::from_challenges(std::array::from_fn(|_|rand(&mut seed)));
   let (target,func)=map.reduce(point.clone(),&slices).unwrap();
   let scale=rand(&mut seed);
   let scaled=slices.map(|s|scale*s);
   let (scaled_target,scaled_func)=map.reduce_scaled(point.clone(),&scaled,scale).unwrap();
   assert_eq!(scaled_target,scaled_func.evaluate_words(&words).unwrap());
   let second:Vec<_>=words.iter().map(|&w|w.rotate_left(17)).collect();
   let second_slices=slice_claims(&second,&point).unwrap();
   let second_scale=rand(&mut seed);
   let combined=std::array::from_fn(|i|scale*slices[i]+second_scale*second_slices[i]);
   let second_func=map.word_functional(point.clone(),second_scale).unwrap();
   assert_eq!(map.target(&combined),scaled_func.evaluate_words(&words).unwrap()+second_func.evaluate_words(&second).unwrap());
   assert_eq!(target,func.evaluate_words(&words).unwrap());
   for _ in 0..3 {
    let t:Vec<_>=(0..bits).map(|_|rand(&mut seed)).collect();
    let weights=func.weights_prefix(domain).unwrap();
    let full:E=weights.iter().enumerate().map(|(u,&w)|w*eq(&t,u)).sum();
    let prefix:E=weights.iter().take(live).enumerate().map(|(u,&w)|w*eq(&t,u)).sum();
    assert_eq!(full,func.mle_at(&t).unwrap());
    assert_eq!(prefix,func.prefix_mle_at(&t,live).unwrap());
    let scaled_weights=scaled_func.weights_prefix(domain).unwrap();
    let scaled_full:E=scaled_weights.iter().enumerate().map(|(u,&w)|w*eq(&t,u)).sum();
    let scaled_prefix:E=scaled_weights.iter().take(live).enumerate().map(|(u,&w)|w*eq(&t,u)).sum();
    assert_eq!(scaled_full,scaled_func.mle_at(&t).unwrap());
    assert_eq!(scaled_prefix,scaled_func.prefix_mle_at(&t,live).unwrap());
    checked+=4;
   }
   let mut bad=slices;bad[step(&mut seed)as usize%64]+=rand(&mut seed);
   assert_ne!(map.target(&bad),target);
   assert!(func.weight(domain).is_err());
   assert!(func.weights_prefix(domain+1).is_err());
   assert!(func.prefix_mle_at(&point,domain+1).is_err());
   let mut wrongpoint=point.clone();wrongpoint.push(E::ONE);
   assert!(func.mle_at(&wrongpoint).is_err());
   if live>0{
    let mut badwords=words.clone();badwords[live-1]^=1;
    assert_ne!(target,func.evaluate_words(&badwords).unwrap());
   }
  }
 }
 let iv=rcs::Digest([0x13;32]);let domain=rcs::Digest([0x57;32]);
 let point:Vec<_>=(0..7).map(|_|rand(&mut seed)).collect();
 let words:Vec<_>=(0..70).map(|_|step(&mut seed)).collect();
 let slices=slice_claims(&words,&point).unwrap();
 let mut ps=ProverState::new(iv.words(),domain.words());
 let native:Vec<_>=slices.iter().map(|s|F128::from_limbs([s.c0,s.c1])).collect();
 ps.add_scalars(&native);
 let provermap=sample_map(&mut ps);
 let marker=E::new(123,456);
 ps.add_scalar(F128::from_limbs([marker.c0,marker.c1]));
 let proof=ps.into_proof();
 let mut ours=leanvm_verifier::transcript::Transcript::new(&proof,iv,domain,true);
 let ourslices:[E;64]=ours.next_scalars(64).unwrap().try_into().unwrap();
 let verifiermap=read_map(&mut ours).unwrap();
 assert_eq!(provermap,verifiermap);
 let (ourtarget,ourfunc)=verifiermap.reduce(point.clone(),&ourslices).unwrap();
 assert_eq!(ourtarget,ourfunc.evaluate_words(&words).unwrap());
 assert_eq!(ours.next_scalar().unwrap(),marker);ours.finish().unwrap();
 let mut pinned=leanvm_verifier::transcript::Transcript::new(&proof,iv,domain,true);
 let pinnedslices=pinned.next_scalars(64).unwrap();
 let (pinnedtarget,pinnedfunc)=leanvm_verifier::ring_switch::ring_switch(point.clone(),&pinnedslices,&mut pinned).unwrap();
 assert_eq!(ourtarget,pinnedtarget);
 for _ in 0..4 {
  let t:Vec<_>=(0..point.len()).map(|_|rand(&mut seed)).collect();
  assert_eq!(pinnedfunc(&t),ourfunc.mle_at(&t).unwrap());
 }
 assert_eq!(pinned.next_scalar().unwrap(),marker);pinned.finish().unwrap();
 println!("{checked} dense/direct rank1 and ragged-prefix identities passed; slice/word tampering and geometry controls pass; prover/native/pinned ring_switch transcript and functional agree");
}
