//! Functions whose result depends on the operating system's library. These give
//! the same one everywhere, also inside WebAssembly.

macro_rules! functions {
    ($($name:ident($($arg:ident),+) = $own:path, $system:path;)+) => {$(
        pub fn $name($($arg: f32),+) -> f32 {
            #[cfg(feature = "testing")]
            if SYSTEM.get() {
                return $system($($arg),+);
            }
            $own($($arg),+)
        }
    )+};
}

functions! {
    exp(x) = libm::expf, f32::exp;
    sin(x) = libm::sinf, f32::sin;
    cos(x) = libm::cosf, f32::cos;
    hypot(x, y) = libm::hypotf, f32::hypot;
    powf(x, y) = libm::powf, f32::powf;
}

#[cfg(feature = "testing")]
std::thread_local! {
    /// Tests: use the operating system's functions in this thread.
    pub static SYSTEM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
