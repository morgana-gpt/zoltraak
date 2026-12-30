pub use rcs::K;
#[path = "../src/word_chiplets/relations.rs"] mod relations;
use relations::*;
fn step(seed: &mut u64) -> u64 {
 *seed ^= *seed << 13; *seed ^= *seed >> 7; *seed ^= *seed << 17; *seed
}
fn main() {
 let mut seed = 0x7a6f6c747261616bu64;
 let mut checks=0usize;
 for len in [1, 4, 9] {
  for _ in 0..10000 {
   let a:Vec<_>=(0..len).map(|_|step(&mut seed)).collect();
   let b:Vec<_>=(0..len).map(|_|step(&mut seed)).collect();
   for initial in [false,true] {
    let mut carry=initial as u128;
    let out:Vec<_>=a.iter().zip(&b).map(|(&a,&b)| {
     let value=a as u128+b as u128+carry;
     carry=value>>64; value as u64
    }).collect();
    assert!(add_chain_holds(&a,&b,&out,initial,Some(carry!=0)));
    assert!(add_chain_holds(&a,&b,&out,initial,None));
    assert!(!add_chain_holds(&a,&b,&out,!initial,None));
    assert!(!add_chain_holds(&a,&b,&out,initial,Some(carry==0)));
    let mut wrong=out.clone(); let pos=step(&mut seed) as usize%len;
    wrong[pos]^=1u64<<(step(&mut seed)%64);
    assert!(!add_chain_holds(&a,&b,&wrong,initial,None));
    checks+=5;
   }
  }
 }
 assert!(field_mul64_holds(1u64<<63,2,0x1b));
 assert!(!field_mul64_holds(1u64<<63,2,0));
 assert!(and64_holds(0x123456789abcdef0,0xaaaaaaaaaaaaaaaa,0x022002288aa88aa0));
 assert!(narrow_mul32_holds((1u64<<21)-1,(1u64<<22)-1,((1u64<<21)-1)*((1u64<<22)-1),21,22));
 assert!(!narrow_mul32_holds(1u64<<21,1,1u64<<21,21,22));
 assert!(!narrow_mul32_holds(1,1,1,33,1));
 for width in 0..=64 {
  let word=step(&mut seed);
  let low=if width==64 {word} else {word&((1u64<<width)-1)};
  let high=if width==64 {0} else {word>>width};
  assert!(split64_holds(word,low,high,width));
  assert!(slice64_holds(word,low,0,width));
  assert!(range64_holds(low,width));
  if width>0 {
   let shift=64-width;
   assert!(sign_extend64_holds(word,width as u64,((word<<shift)as i64>>shift)as u64));
  } else {assert!(sign_extend64_holds(word,0,0));}
 }
 assert!(!split64_holds(0,0,0,65));
 assert!(!slice64_holds(0,0,64,1));
 assert!(slice64_holds(123,0,64,0));
 assert!(!range64_holds(0,65));
 for amount in 0..64 {
  let lo=step(&mut seed);let hi=step(&mut seed);
  let combined=(hi as u128)<<64|lo as u128;
  assert!(funnel_right64_holds(lo,hi,amount,(combined>>amount)as u64));
 }
 assert!(!funnel_right64_holds(0,0,64,0));
 println!("{checks} independent native-u128 add-chain checks passed; 0..64 geometry and field/integer distinction checks passed");
}
