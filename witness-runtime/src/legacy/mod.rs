pub mod cached;
pub mod scheduler;

#[derive(Clone, Copy, Debug)]
pub enum NativeError {
    InvalidTarget,
    InvalidArguments,
    ZeroInverse,
}

pub trait NativeHost {
    type Error: From<NativeError>;

    fn advice(
        &mut self,
        owner: u32,
        site: &'static str,
        args: &[u64],
        out: &mut [u64],
    ) -> Result<(), Self::Error>;

    fn external(
        &mut self,
        owner: u32,
        target: u32,
        args: &[u64],
        out: &mut [u64],
    ) -> Result<(), Self::Error>;

    fn push_frame(&mut self, component: u32, frame: Vec<u64>);

    /// Collect a native frame, retaining the caller for host state handoffs.
    fn push_native_frame(&mut self, _owner: u32, component: u32, frame: Vec<u64>) {
        self.push_frame(component, frame);
    }
}
