//! Short text with a fixed limit, clock arithmetic, and whole number square roots.

use core::fmt;

/// Time since `start`. Correct across the clock wrap.
pub fn elapsed(now: u32, start: u32) -> u32 {
    now.wrapping_sub(start)
}

/// Whether `deadline` has come. Correct across the clock wrap for up to 24 days either way.
pub fn reached(now: u32, deadline: u32) -> bool {
    elapsed(now, deadline) < 0x8000_0000
}

/// Rounded down.
pub fn isqrt(n: i64) -> i32 {
    if n <= 0 {
        return 0;
    }
    let mut x = n;
    let mut y = (n + 1) / 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x as i32
}

/// Up to `N` bytes of text. Writing past the end drops the rest.
///
/// These are bytes and not `str`, because text from the radio may be anything.
#[derive(Clone, Copy)]
pub struct Text<const N: usize> {
    bytes: [u8; N],
    len: u8,
}

/// A person's, contact's, or song's name.
pub type Name = Text<15>;
/// The text of a message.
pub type Body = Text<79>;

impl<const N: usize> Text<N> {
    pub const EMPTY: Self = Text { bytes: [0; N], len: 0 };

    /// Stops at a zero byte, or when full.
    pub fn new(from: impl AsRef<[u8]>) -> Self {
        let mut t = Self::EMPTY;
        for &b in from.as_ref().iter().take_while(|&&b| b != 0) {
            t.push(b);
        }
        t
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn push(&mut self, b: u8) {
        self.insert(self.len(), b);
    }

    /// Does nothing when full.
    pub fn insert(&mut self, at: usize, b: u8) {
        let n = self.len();
        if n >= N || at > n {
            return;
        }
        self.bytes.copy_within(at..n, at + 1);
        self.bytes[at] = b;
        self.len += 1;
    }

    pub fn remove(&mut self, at: usize) {
        let n = self.len();
        if at < n {
            self.bytes.copy_within(at + 1..n, at);
            self.len -= 1;
        }
    }

    /// Without spaces at the end.
    pub fn trimmed(mut self) -> Self {
        while let Some(b' ' | b'\t'..=b'\r') = self.as_bytes().last() {
            self.len -= 1;
        }
        self
    }
}

impl<const N: usize> AsRef<[u8]> for Text<N> {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl<const N: usize> PartialEq for Text<N> {
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl<const N: usize> fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "\"{}\"", self.as_bytes().escape_ascii())
    }
}

impl<const N: usize> fmt::Write for Text<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        s.bytes().for_each(|b| self.push(b));
        Ok(())
    }
}

/// Lets a [`Text`] be used in `text!`.
impl<const N: usize> fmt::Display for Text<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.as_bytes().iter().try_for_each(|&b| fmt::Write::write_char(f, b as char))
    }
}

/// `format!` into a [`Text`] of up to 40 bytes.
macro_rules! text {
    ($($arg:tt)*) => {{
        let mut t = $crate::util::Text::<40>::EMPTY;
        let _ = core::fmt::Write::write_fmt(&mut t, format_args!($($arg)*));
        t
    }};
}
pub(crate) use text;

/// A list with a fixed limit, kept newest first.
#[derive(Clone, Copy)]
pub struct Newest<T, const N: usize> {
    rows: [T; N],
    len: usize,
}

impl<T: Copy, const N: usize> Newest<T, N> {
    pub const fn new(blank: T) -> Self {
        Newest { rows: [blank; N], len: 0 }
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn is_full(&self) -> bool {
        self.len == N
    }

    /// Adds at the front. The oldest row goes if there is no room.
    pub fn push(&mut self, row: T) {
        self.len = (self.len + 1).min(N);
        self.rows.copy_within(..self.len - 1, 1);
        self.rows[0] = row;
    }

    /// Adds at the back, for loading a saved list in order. Does nothing when full.
    pub fn push_oldest(&mut self, row: T) {
        if self.len < N {
            self.rows[self.len] = row;
            self.len += 1;
        }
    }

    pub fn remove(&mut self, at: usize) {
        if at < self.len {
            self.rows.copy_within(at + 1..self.len, at);
            self.len -= 1;
        }
    }

    /// Moves a row to the front and keeps the order of the rest.
    pub fn promote(&mut self, at: usize) {
        if at < self.len {
            self.rows[..=at].rotate_right(1);
        }
    }

    pub fn drop_oldest(&mut self) {
        self.len = self.len.saturating_sub(1);
    }
}

impl<T, const N: usize> core::ops::Deref for Newest<T, N> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        &self.rows[..self.len]
    }
}

impl<T, const N: usize> core::ops::DerefMut for Newest<T, N> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.rows[..self.len]
    }
}
