//! Single-ID observations for the preview registry only. None can exit a frame.
use evm::{Context, HOT_WIDTHS, Precompile};
use rcs::dsl::build::*;

macro_rules! observers {
    ($($v:ident => $name:ident = $id:literal),+ $(,)?) => {
        $(
            #[component(wtns_inputs=HOT_WIDTHS)]
            pub fn $name(b:&mut Builder) {
                let ctx=Context::receive(b);
                let code=ctx.hot().code_id();
                let none=ctx.b.constant(32,&[0]);
                ctx.b.assert_and(code,code,none);
                ctx.b.wtns_return([]);
            }
        )+
        component_registry!(pub HANDLERS: [$($name = $id),+]);
        pub fn target(which:Precompile)->AffineUN {
            match which {$(Precompile::$v => id!($name)),+}
        }
    }
}
observers! {
    EcRecover=>recover=321,Sha256=>sha=322,Ripemd160=>ripemd=323,Identity=>identity=324,
    ModExp=>modexp=325,Bn254Add=>add=326,Bn254Mul=>mul=327,Bn254Pairing=>pair=328,
    Blake2F=>blake=329,PointEvaluation=>point=330,BlsG1Add=>add1=331,BlsG1Msm=>msm1=332,
    BlsG2Add=>add2=333,BlsG2Msm=>msm2=334,BlsPairing=>blspair=335,BlsMapFpToG1=>fp=336,
    BlsMapFp2ToG2=>fp2=337,P256Verify=>verify=338
}
