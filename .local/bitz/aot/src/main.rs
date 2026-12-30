mod generated { include!("../../validation/generated.rs"); }
#[derive(Default)]
struct Host { frames: Vec<(u32,Vec<u64>)> }
impl zoltraak_witness_runtime::NativeHost for Host {
    type Error=zoltraak_witness_runtime::NativeError;
    fn advice(&mut self,_:u32,_:&'static str,_:&[u64],_:&mut[u64])->Result<(),Self::Error>{unreachable!()}
    fn external(&mut self,_:u32,_:u32,_:&[u64],_:&mut[u64])->Result<(),Self::Error>{unreachable!()}
    fn push_frame(&mut self,id:u32,frame:Vec<u64>){self.frames.push((id,frame))}
}
fn main() {
 let mut host=Host::default();
 let output=generated::witness_native_product_caller(&mut host,[u64::MAX;8]).unwrap();
 assert_eq!(output,[1,0,0,0,u64::MAX-1,u64::MAX,u64::MAX,u64::MAX]);
 assert_eq!(host.frames.len(),2);assert!(host.frames.iter().any(|(id,f)|*id==1&&f.len()==16));
 println!("AOT native full product accepted; two real frames");
}
