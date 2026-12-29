//! Keys, encryption, and check values, all built from SHA-256.
//!
//! This stops casual listening and strangers. It is not strong security. The master document
//! lists what it does not protect against.

use super::frames::{Mac, Nonce};
use crate::contacts::NodeId;

pub type Key = [u8; 16];
pub type Confirm = [u8; 16];
/// Sent once, in the clear, by each side of a pairing.
pub type OneTime = [u8; 32];

pub struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    len: usize,
}

#[rustfmt::skip]
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    pub const fn new() -> Self {
        Sha256 {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            block: [0; 64],
            len: 0,
        }
    }

    pub fn with(mut self, data: &[u8]) -> Self {
        for &b in data {
            self.block[self.len % 64] = b;
            self.len += 1;
            if self.len.is_multiple_of(64) {
                self.compress();
            }
        }
        self
    }

    pub fn finish(self) -> [u8; 32] {
        let bits = (self.len as u64 * 8).to_be_bytes();
        let zeros = (119 - self.len % 64) % 64;
        let done = self.with(&[0x80]).with(&[0; 64][..zeros]).with(&bits);
        let mut out = [0; 32];
        for (o, s) in out.chunks_mut(4).zip(done.state) {
            o.copy_from_slice(&s.to_be_bytes());
        }
        out
    }

    fn compress(&mut self) {
        let mut w = [0u32; 64];
        for (w, b) in w.iter_mut().zip(self.block.chunks(4)) {
            *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for t in 16..64 {
            let (x, y) = (w[t - 15], w[t - 2]);
            let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
            let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
            w[t] = s1.wrapping_add(w[t - 7]).wrapping_add(s0).wrapping_add(w[t - 16]);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for t in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 =
                h.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[t]).wrapping_add(w[t]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e) = (g, f, e, d.wrapping_add(t1));
            (d, c, b, a) = (c, b, a, t1.wrapping_add(t2));
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }
}

fn hash(parts: &[&[u8]]) -> [u8; 32] {
    parts.iter().fold(Sha256::new(), |h, p| h.with(p)).finish()
}

fn first<const N: usize>(hash: [u8; 32]) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(&hash[..N]);
    out
}

/// Takes the same time whether or not they match.
fn same<const N: usize>(a: &[u8; N], b: &[u8; N]) -> bool {
    a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// Both sides get the same key, whichever way round they call this.
pub fn pair_key(id_a: &NodeId, one_a: &OneTime, id_b: &NodeId, one_b: &OneTime) -> Key {
    if id_a < id_b {
        first(hash(&[id_a, id_b, one_a, one_b]))
    } else {
        first(hash(&[id_b, id_a, one_b, one_a]))
    }
}

/// Proves both sides heard the same two hellos.
pub fn confirmation(hello_a: &[u8], hello_b: &[u8]) -> Confirm {
    if hello_a < hello_b {
        first(hash(&[hello_a, hello_b]))
    } else {
        first(hash(&[hello_b, hello_a]))
    }
}

fn scramble(key: &Key, nonce: &Nonce, body: &mut [u8]) {
    let pad = hash(&[key, nonce]);
    body.iter_mut().zip(pad.iter().cycle()).for_each(|(b, p)| *b ^= p);
}

/// Encrypts in place and returns the check value.
pub fn seal(key: &Key, nonce: &Nonce, body: &mut [u8]) -> Mac {
    scramble(key, nonce, body);
    first(hash(&[key, nonce, body]))
}

/// Decrypts in place. Returns false, and changes nothing, if the check value is wrong.
#[must_use]
pub fn open(key: &Key, nonce: &Nonce, body: &mut [u8], mac: &Mac) -> bool {
    let ok = same(&first(hash(&[key, nonce, body])), mac);
    if ok {
        scramble(key, nonce, body);
    }
    ok
}

pub fn ack_mac(key: &Key, nonce: &Nonce, strength: i8) -> Mac {
    first(hash(&[key, nonce, &[strength as u8], b"ACK"]))
}

pub fn ack_ok(key: &Key, nonce: &Nonce, strength: i8, mac: &Mac) -> bool {
    same(&ack_mac(key, nonce, strength), mac)
}

pub fn request_mac(key: &Key, nonce: &Nonce) -> Mac {
    first(hash(&[key, nonce, b"REQ"]))
}

pub fn request_ok(key: &Key, nonce: &Nonce, mac: &Mac) -> bool {
    same(&request_mac(key, nonce), mac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_published_values() {
        let hex = |h: [u8; 32]| h.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(
            hex(hash(&[b""])),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(hash(&[b"a", b"bc"])),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(hash(&[b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"])),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn a_changed_body_does_not_open() {
        let (key, nonce) = ([7; 16], [9; 8]);
        let mut body = *b"a message longer than one thirty-two byte pad";
        let mac = seal(&key, &nonce, &mut body);
        let mut bad = body;
        bad[3] ^= 1;
        assert!(!open(&key, &nonce, &mut bad, &mac));
        assert!(open(&key, &nonce, &mut body, &mac));
        assert_eq!(&body, b"a message longer than one thirty-two byte pad");
    }
}
