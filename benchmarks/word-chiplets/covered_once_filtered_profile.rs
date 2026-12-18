//! Five-name whitelist; disabled callsites never construct a span or take a mutex.
#[path = "../common-layer-profile/support/profile.rs"]
mod inner;
use tracing::{Event,Metadata,Subscriber,level_filters::LevelFilter,span::{Attributes,Id,Record},subscriber::Interest};
pub const NAMES:[&str;5]=["Tiled commitment","Tiled PCS opening","Word base PCS commitment","Word PCS opening","Ring switch"];
fn wanted(metadata:&Metadata<'_>)->bool{metadata.is_span()&&NAMES.contains(&metadata.name())}
#[derive(Clone,Default)]
pub struct Profile(inner::Profile);
impl Profile{
    pub fn report(&self)->serde_json::Value{self.0.report()}
    pub fn tree_report(&self)->serde_json::Value{self.0.tree_report()}
    pub fn field_report(&self)->serde_json::Value{self.0.field_report()}
}
impl Subscriber for Profile{
    fn register_callsite(&self,metadata:&'static Metadata<'static>)->Interest{
        if wanted(metadata){Interest::always()}else{Interest::never()}
    }
    fn enabled(&self,metadata:&Metadata<'_>)->bool{wanted(metadata)}
    fn max_level_hint(&self)->Option<LevelFilter>{Some(LevelFilter::INFO)}
    fn new_span(&self,attrs:&Attributes<'_>)->Id{assert!(wanted(attrs.metadata()));self.0.new_span(attrs)}
    fn record(&self,id:&Id,values:&Record<'_>){self.0.record(id,values)}
    fn record_follows_from(&self,id:&Id,follows:&Id){self.0.record_follows_from(id,follows)}
    fn event(&self,_:&Event<'_>){}
    fn enter(&self,id:&Id){self.0.enter(id)}
    fn exit(&self,id:&Id){self.0.exit(id)}
}
