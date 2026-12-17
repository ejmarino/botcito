//! The functions that Botcito calls in a plugin.

use crate::{Drawing, Interaction, Start, abi};

/// The running interaction, and the answers that Botcito reads from memory:
/// they have to stay in place until the next call.
pub struct Plugin<T> {
    interaction: Option<T>,
    action: String,
    step: Vec<u8>,
    drawing: Drawing,
    records: Vec<u8>,
    list: Vec<u8>,
}

impl<T: Interaction> Plugin<T> {
    pub const fn new() -> Self {
        Self {
            interaction: None,
            action: String::new(),
            step: Vec::new(),
            drawing: Drawing(Vec::new()),
            records: Vec::new(),
            list: Vec::new(),
        }
    }

    /// `json` is a [`Start`].
    pub fn start(&mut self, json: &[u8]) {
        let start: Start = serde_json::from_slice(json).expect("valid start data");
        self.interaction = Some(T::start(start));
    }

    /// Takes an input block and returns a step block.
    pub fn tick(&mut self, input: &[u8; abi::INPUT_SIZE]) -> &[u8] {
        let interaction = self.interaction.as_mut().expect("started");
        let step = interaction.tick(&abi::read_input(input));
        self.action.clear();
        self.action.push_str(&step.action);
        let at = self.action.as_ptr() as usize as u32;
        self.step.clear();
        self.step.extend(abi::write_step(&step, at));
        &self.step
    }

    /// Takes a view block and returns a list block.
    pub fn draw(&mut self, view: &[u8; abi::VIEW_SIZE]) -> &[u8] {
        let interaction = self.interaction.as_ref().expect("started");
        let (time, scale) = abi::read_view(view);
        self.drawing.0.clear();
        interaction.draw(time, scale, &mut self.drawing);
        abi::write_shapes(&self.drawing, &mut self.records);
        let at = self.records.as_ptr() as usize as u32;
        self.list.clear();
        self.list
            .extend(abi::write_list(at, self.drawing.0.len() as u32));
        &self.list
    }
}

impl<T: Interaction> Default for Plugin<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Memory for something that Botcito writes. It is never given back, and
/// Botcito only asks for three blocks in the life of a plugin.
pub fn alloc(len: usize) -> *mut u8 {
    Vec::<u64>::with_capacity(len.div_ceil(8))
        .leak()
        .as_mut_ptr() as *mut u8
}

/// Makes `$interaction` the interaction of this plugin. Once per plugin.
#[macro_export]
macro_rules! plugin {
    ($interaction:ty) => {
        #[cfg(target_arch = "wasm32")]
        mod botcito_exports {
            use super::*;
            use $crate::exports::{Plugin, alloc};

            std::thread_local! {
                static PLUGIN: std::cell::RefCell<Plugin<$interaction>> =
                    const { std::cell::RefCell::new(Plugin::new()) };
            }

            /// A block that Botcito wrote.
            fn block<const N: usize>(at: *const u8) -> [u8; N] {
                // SAFETY: Botcito passes blocks of this size that it got from
                // `botcito_alloc`.
                unsafe { std::ptr::read_unaligned(at.cast()) }
            }

            #[unsafe(no_mangle)]
            extern "C" fn botcito_api() -> u32 {
                $crate::abi::API
            }

            #[unsafe(no_mangle)]
            extern "C" fn botcito_alloc(len: usize) -> *mut u8 {
                alloc(len)
            }

            #[unsafe(no_mangle)]
            extern "C" fn botcito_start(at: *const u8, len: usize) {
                // SAFETY: as above, with the length that was asked for.
                let json = unsafe { std::slice::from_raw_parts(at, len) };
                PLUGIN.with_borrow_mut(|p| p.start(json));
            }

            #[unsafe(no_mangle)]
            extern "C" fn botcito_tick(input: *const u8) -> *const u8 {
                PLUGIN.with_borrow_mut(|p| p.tick(&block(input)).as_ptr())
            }

            #[unsafe(no_mangle)]
            extern "C" fn botcito_draw(view: *const u8) -> *const u8 {
                PLUGIN.with_borrow_mut(|p| p.draw(&block(view)).as_ptr())
            }
        }
    };
}
