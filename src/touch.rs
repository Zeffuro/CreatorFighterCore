use creator_fighter::Input;

#[derive(Default)]
pub struct TouchFrame {
    pub input: Input,
    pub pause: bool,
    pub activity: bool,
    pub available: bool,
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    fn cf_touch_poll(fight: u32, paused: u32, english: u32, powerhouse: u32) -> u32;
    fn cf_touch_available() -> u32;
    fn cf_touch_mode() -> u32;
    fn cf_touch_set_mode(mode: u32);
    fn cf_touch_shape() -> u32;
    fn cf_touch_set_shape(shape: u32);
}

pub fn poll(fight: bool, paused: bool, english: bool, powerhouse: bool) -> TouchFrame {
    #[cfg(target_arch = "wasm32")]
    let mask = unsafe {
        cf_touch_poll(
            fight as u32,
            paused as u32,
            english as u32,
            powerhouse as u32,
        )
    };
    #[cfg(target_arch = "wasm32")]
    let available = unsafe { cf_touch_available() != 0 };
    #[cfg(not(target_arch = "wasm32"))]
    let available = false;
    #[cfg(not(target_arch = "wasm32"))]
    let mask = {
        let _ = (fight, paused, english, powerhouse);
        0u32
    };
    TouchFrame {
        input: Input {
            left: mask & 1 != 0,
            right: mask & 2 != 0,
            down: mask & 4 != 0,
            jump: mask & 512 != 0,
            light: mask & 16 != 0,
            kick: mask & 1024 != 0,
            heavy: mask & 32 != 0,
            special: mask & 64 != 0,
            special2: mask & 2048 != 0,
            guard: mask & 8192 != 0,
            throw: mask & 16384 != 0,
            ..Input::default()
        },
        pause: mask & 128 != 0,
        activity: mask != 0,
        available,
    }
}

pub fn mode() -> u32 {
    #[cfg(target_arch = "wasm32")]
    {
        unsafe { cf_touch_mode() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0
    }
}

pub fn set_mode(mode: u32) {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        cf_touch_set_mode(mode)
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = mode;
}

#[cfg(not(target_arch = "wasm32"))]
static SHAPE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn shape() -> u32 {
    #[cfg(target_arch = "wasm32")]
    {
        unsafe { cf_touch_shape() }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        SHAPE.load(std::sync::atomic::Ordering::Relaxed)
    }
}

pub fn set_shape(shape: u32) {
    #[cfg(target_arch = "wasm32")]
    unsafe {
        cf_touch_set_shape(shape)
    }
    #[cfg(not(target_arch = "wasm32"))]
    SHAPE.store(shape.min(1), std::sync::atomic::Ordering::Relaxed);
}
