//! The few parts of SDL2 the bench uses. All of the unsafe code is in this file.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr::null_mut;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn has(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

pub type Color = (u8, u8, u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Escape,
    Enter,
    Space,
    Backspace,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Quit,
    Key(Key),
    Letter(u8),
    MouseDown,
    MouseUp,
    /// How far down it moved with the button held.
    Drag(i32),
    /// Up is positive.
    Wheel(i32),
}

/// `SDL_AudioSpec`.
#[repr(C)]
struct AudioSpec {
    rate: c_int,
    format: u16,
    channels: u8,
    silence: u8,
    samples: u16,
    padding: u16,
    size: u32,
    callback: *mut c_void,
    user: *mut c_void,
}

/// `struct tm`, with room for what some systems add at the end.
#[repr(C)]
#[derive(Default)]
struct Tm {
    sec: c_int,
    min: c_int,
    hour: c_int,
    day: c_int,
    month: c_int,
    year: c_int,
    rest: [c_int; 16],
}

extern "C" {
    fn SDL_Init(flags: u32) -> c_int;
    fn SDL_InitSubSystem(flags: u32) -> c_int;
    fn SDL_Quit();
    fn SDL_GetError() -> *const c_char;
    fn SDL_SetHint(name: *const c_char, value: *const c_char) -> c_int;
    fn SDL_GetTicks() -> u32;
    fn SDL_Delay(ms: u32);
    fn SDL_GetPrefPath(org: *const c_char, app: *const c_char) -> *mut c_char;
    fn SDL_free(p: *mut c_void);
    fn SDL_CreateWindow(t: *const c_char, x: c_int, y: c_int, w: c_int, h: c_int, f: u32) -> *mut c_void;
    fn SDL_DestroyWindow(w: *mut c_void);
    fn SDL_SetWindowMinimumSize(w: *mut c_void, x: c_int, y: c_int);
    fn SDL_GetWindowSize(w: *mut c_void, x: *mut c_int, y: *mut c_int);
    fn SDL_SetWindowSize(w: *mut c_void, x: c_int, y: c_int);
    fn SDL_GetWindowPosition(w: *mut c_void, x: *mut c_int, y: *mut c_int);
    fn SDL_SetWindowPosition(w: *mut c_void, x: c_int, y: c_int);
    fn SDL_GetWindowFlags(w: *mut c_void) -> u32;
    fn SDL_GetWindowDisplayIndex(w: *mut c_void) -> c_int;
    fn SDL_GetDisplayUsableBounds(i: c_int, r: *mut Rect) -> c_int;
    fn SDL_GetWindowBordersSize(w: *mut c_void, t: *mut c_int, l: *mut c_int, b: *mut c_int, r: *mut c_int) -> c_int;
    fn SDL_RaiseWindow(w: *mut c_void);
    fn SDL_CreateRenderer(w: *mut c_void, i: c_int, flags: u32) -> *mut c_void;
    fn SDL_DestroyRenderer(r: *mut c_void);
    fn SDL_GetRendererOutputSize(r: *mut c_void, w: *mut c_int, h: *mut c_int) -> c_int;
    fn SDL_RenderSetScale(r: *mut c_void, x: f32, y: f32) -> c_int;
    fn SDL_SetRenderDrawColor(r: *mut c_void, red: u8, g: u8, b: u8, a: u8) -> c_int;
    fn SDL_RenderClear(r: *mut c_void) -> c_int;
    fn SDL_RenderFillRects(r: *mut c_void, rects: *const Rect, n: c_int) -> c_int;
    fn SDL_RenderPresent(r: *mut c_void);
    fn SDL_RenderReadPixels(r: *mut c_void, at: *const Rect, f: u32, out: *mut c_void, pitch: c_int) -> c_int;
    fn SDL_StartTextInput();
    fn SDL_PollEvent(e: *mut [u32; 32]) -> c_int;
    fn SDL_GetMouseState(x: *mut c_int, y: *mut c_int) -> u32;
    fn SDL_GetModState() -> c_int;
    fn SDL_GetKeyboardState(n: *mut c_int) -> *const u8;
    fn SDL_OpenAudioDevice(name: *const c_char, rec: c_int, want: *const AudioSpec, got: *mut AudioSpec, f: c_int) -> u32;
    fn SDL_PauseAudioDevice(d: u32, on: c_int);
    fn SDL_QueueAudio(d: u32, p: *const c_void, len: u32) -> c_int;
    fn SDL_GetQueuedAudioSize(d: u32) -> u32;
    fn SDL_CloseAudioDevice(d: u32);
    fn time(out: *mut i64) -> i64;
    fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
}

const INIT_AUDIO: u32 = 0x10;
const INIT_VIDEO: u32 = 0x20;
const CENTERED: c_int = 0x2FFF_0000;
const FULLSCREEN: u32 = 0x1;
const RESIZABLE: u32 = 0x20;
const MAXIMIZED: u32 = 0x80;
const HIGH_DPI: u32 = 0x2000;
const SOFTWARE: u32 = 1;
const ACCELERATED: u32 = 2;
const ALLOW_RATE_CHANGE: c_int = 1;
/// Signed 16 bit samples in this machine's order.
const S16: u16 = if cfg!(target_endian = "big") { 0x9010 } else { 0x8010 };
/// `SDL_PIXELFORMAT_RGB24`.
const RGB24: u32 = 0x1710_1803;

fn error() -> String {
    unsafe { CStr::from_ptr(SDL_GetError()) }.to_string_lossy().into_owned()
}

fn c(s: &str) -> CString {
    CString::new(s).expect("no NUL in it")
}

pub struct Window {
    window: *mut c_void,
    renderer: *mut c_void,
    audio: u32,
    pub audio_rate: u32,
}

impl Window {
    pub fn open(title: &str, w: i32, h: i32, smallest: (i32, i32)) -> Result<Window, String> {
        // SAFETY: SDL is used only from this thread, the strings outlive the calls, and every
        // pointer it returns is checked before use and freed once, in `drop`.
        unsafe {
            SDL_SetHint(c("SDL_MOUSE_FOCUS_CLICKTHROUGH").as_ptr(), c("1").as_ptr());
            if SDL_Init(INIT_VIDEO) != 0 {
                return Err(error());
            }
            let flags = HIGH_DPI | RESIZABLE;
            let window = SDL_CreateWindow(c(title).as_ptr(), CENTERED, CENTERED, w, h, flags);
            if window.is_null() {
                return Err(error());
            }
            SDL_SetWindowMinimumSize(window, smallest.0, smallest.1);
            let mut renderer = SDL_CreateRenderer(window, -1, ACCELERATED);
            if renderer.is_null() {
                renderer = SDL_CreateRenderer(window, -1, SOFTWARE);
            }
            if renderer.is_null() {
                return Err(error());
            }
            SDL_StartTextInput();
            SDL_RaiseWindow(window);
            let mut this = Window { window, renderer, audio: 0, audio_rate: 44_100 };
            this.open_audio();
            Ok(this)
        }
    }

    /// The bench is silent if this fails.
    fn open_audio(&mut self) {
        let spec = || AudioSpec {
            rate: 44_100,
            format: S16,
            channels: 1,
            silence: 0,
            samples: 512,
            padding: 0,
            size: 0,
            callback: null_mut(),
            user: null_mut(),
        };
        let (want, mut got) = (spec(), spec());
        // SAFETY: both specs live through the call. With no callback, SDL keeps neither.
        unsafe {
            if SDL_InitSubSystem(INIT_AUDIO) != 0 {
                return;
            }
            self.audio = SDL_OpenAudioDevice(std::ptr::null(), 0, &want, &mut got, ALLOW_RATE_CHANGE);
            if self.audio != 0 {
                self.audio_rate = got.rate.max(1) as u32;
                SDL_PauseAudioDevice(self.audio, 0);
            }
        }
    }

    /// Samples given to the speaker that it has not played yet. `None` without a speaker.
    pub fn audio_waiting(&self) -> Option<usize> {
        // SAFETY: the device is open.
        (self.audio != 0).then(|| unsafe { SDL_GetQueuedAudioSize(self.audio) } as usize / 2)
    }

    pub fn play(&self, samples: &[i16]) {
        // SAFETY: SDL copies the samples.
        unsafe { SDL_QueueAudio(self.audio, samples.as_ptr().cast(), size_of_val(samples) as u32) };
    }

    pub fn size(&self) -> (i32, i32) {
        let (mut w, mut h) = (0, 0);
        // SAFETY: the window is open. This holds for all calls below that pass it.
        unsafe { SDL_GetWindowSize(self.window, &mut w, &mut h) };
        (w, h)
    }

    /// Changes the height, and keeps the window on the screen.
    pub fn set_height(&self, mut h: i32) {
        let (w, _) = self.size();
        let (mut x, mut y, mut title_bar) = (0, 0, 0);
        let mut screen = Rect::default();
        unsafe {
            if SDL_GetWindowFlags(self.window) & (MAXIMIZED | FULLSCREEN) != 0 {
                return;
            }
            SDL_GetWindowPosition(self.window, &mut x, &mut y);
            let display = SDL_GetWindowDisplayIndex(self.window);
            let known = display >= 0 && SDL_GetDisplayUsableBounds(display, &mut screen) == 0;
            if known {
                SDL_GetWindowBordersSize(self.window, &mut title_bar, null_mut(), null_mut(), null_mut());
                h = h.min(screen.h - title_bar);
            }
            SDL_SetWindowSize(self.window, w, h);
            if known && y + h > screen.y + screen.h {
                SDL_SetWindowPosition(self.window, x, screen.y + screen.h - h);
            }
        }
    }

    pub fn poll(&self) -> Option<Event> {
        loop {
            let mut raw = [0u32; 32];
            // SAFETY: `raw` is larger than any SDL event, and aligned for its fields.
            if unsafe { SDL_PollEvent(&mut raw) } == 0 {
                return None;
            }
            if let Some(event) = read_event(&raw) {
                return Some(event);
            }
        }
    }

    pub fn mouse(&self) -> (i32, i32) {
        let (mut x, mut y) = (0, 0);
        unsafe { SDL_GetMouseState(&mut x, &mut y) };
        (x, y)
    }

    pub fn shift_held(&self) -> bool {
        unsafe { SDL_GetModState() & 3 != 0 }
    }

    /// Right and down, each -1 to 1.
    pub fn arrows_held(&self) -> (i32, i32) {
        // SAFETY: SDL keeps this table for as long as it runs, and it has over 82 entries.
        let held = |scancode: usize| unsafe { *SDL_GetKeyboardState(null_mut()).add(scancode) } as i32;
        (held(79) - held(80), held(81) - held(82))
    }

    pub fn clear(&self, color: Color) {
        self.set_color(color);
        // SAFETY: the renderer is open, here and below.
        unsafe { SDL_RenderClear(self.renderer) };
    }

    fn set_color(&self, (r, g, b): Color) {
        unsafe { SDL_SetRenderDrawColor(self.renderer, r, g, b, 255) };
    }

    pub fn fill(&self, rects: &[Rect], color: Color) {
        self.set_color(color);
        unsafe { SDL_RenderFillRects(self.renderer, rects.as_ptr(), rects.len() as c_int) };
    }

    /// Call before drawing, so that sizes are in points on any screen.
    pub fn begin(&self) {
        let (w, _) = self.size();
        let (mut pw, mut ph) = (0, 0);
        unsafe {
            SDL_GetRendererOutputSize(self.renderer, &mut pw, &mut ph);
            let scale = (pw as f32 / w.max(1) as f32).max(1.0);
            SDL_RenderSetScale(self.renderer, scale, scale);
        }
    }

    pub fn show(&self) {
        unsafe { SDL_RenderPresent(self.renderer) };
    }

    /// What was drawn, as a PPM picture.
    pub fn picture(&self) -> Vec<u8> {
        let (mut w, mut h) = (0, 0);
        unsafe { SDL_GetRendererOutputSize(self.renderer, &mut w, &mut h) };
        let mut pixels = vec![0u8; (w * h * 3) as usize];
        // SAFETY: the buffer has room for every row at this pitch.
        unsafe {
            let out = pixels.as_mut_ptr().cast();
            SDL_RenderReadPixels(self.renderer, std::ptr::null(), RGB24, out, w * 3);
        }
        let mut file = format!("P6 {w} {h} 255\n").into_bytes();
        file.append(&mut pixels);
        file
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if self.audio != 0 {
                SDL_CloseAudioDevice(self.audio);
            }
            SDL_DestroyRenderer(self.renderer);
            SDL_DestroyWindow(self.window);
            SDL_Quit();
        }
    }
}

/// The fields are where `SDL_events.h` has them, counted in 32 bit words.
fn read_event(raw: &[u32; 32]) -> Option<Event> {
    let first_byte = |word: u32| word.to_ne_bytes()[0];
    Some(match raw[0] {
        0x100 => Event::Quit,
        0x300 => Event::Key(match raw[5] {
            0x4000_0052 => Key::Up,
            0x4000_0051 => Key::Down,
            0x4000_004B => Key::PageUp,
            0x4000_004E => Key::PageDown,
            0x1B => Key::Escape,
            0x0D | 0x4000_0058 => Key::Enter,
            0x20 => Key::Space,
            0x08 => Key::Backspace,
            _ => return None,
        }),
        0x303 => match raw[3].to_ne_bytes() {
            [letter @ b' '..=b'~', 0, ..] => Event::Letter(letter),
            _ => return None,
        },
        0x400 if raw[4] & 1 != 0 => Event::Drag(raw[8] as i32),
        0x401 if first_byte(raw[4]) == 1 => Event::MouseDown,
        0x402 if first_byte(raw[4]) == 1 => Event::MouseUp,
        // A trackpad sends many small parts of a click. SDL adds them up, and gives 0 until they make
        // a whole one. Counting each part would turn the knob when a finger only rests there.
        0x403 => match raw[5] as i32 {
            0 => return None,
            n => Event::Wheel(n),
        },
        _ => return None,
    })
}

/// Milliseconds since SDL started.
pub fn ticks() -> u32 {
    unsafe { SDL_GetTicks() }
}

pub fn sleep(ms: u32) {
    unsafe { SDL_Delay(ms) };
}

/// A folder for this app's files, ending in a slash.
pub fn save_folder(org: &str, app: &str) -> Option<String> {
    // SAFETY: SDL returns NULL or a string that is ours to free.
    unsafe {
        let path = SDL_GetPrefPath(c(org).as_ptr(), c(app).as_ptr());
        if path.is_null() {
            return None;
        }
        let copy = CStr::from_ptr(path).to_string_lossy().into_owned();
        SDL_free(path.cast());
        Some(copy)
    }
}

/// Year, month, day, hour, and minute, where this computer is.
pub fn local_time() -> [i32; 5] {
    let mut tm = Tm::default();
    // SAFETY: `Tm` is at least as large as any `struct tm`, and starts the same way.
    unsafe {
        let now = time(null_mut());
        localtime_r(&now, &mut tm);
    }
    [tm.year + 1900, tm.month + 1, tm.day, tm.hour, tm.min]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_of_a_click_does_not_turn_the_knob() {
        let scroll = |whole: i32, part: f32| {
            let mut raw = [0; 32];
            (raw[0], raw[5], raw[8]) = (0x403, whole as u32, part.to_bits());
            read_event(&raw)
        };
        assert!(scroll(0, 0.1).is_none() && scroll(0, -0.1).is_none());
        assert!(scroll(1, 0.1) == Some(Event::Wheel(1)));
        assert!(scroll(-3, -3.0) == Some(Event::Wheel(-3)));
    }
}
