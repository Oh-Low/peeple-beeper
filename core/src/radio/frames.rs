//! What goes over the air, and how it is laid out.

use super::crypto::{Confirm, OneTime};
use crate::contacts::NodeId;
use crate::hal::Frame;
use crate::util::{Body, Name};

pub type Nonce = [u8; 8];
pub type Mac = [u8; 8];
pub type MessageId = [u8; 8];

const VERSION: u8 = 1;
/// How many times a frame may be sent on its way, the first included.
pub const HOPS: u8 = 3;
/// Where the hop count is in every frame that has one.
const HOPS_AT: usize = 26;
/// Message id, mascot, and text.
pub const PAGE_BODY_MAX: usize = 88;
pub const LOCATION_BODY: usize = 11;
const NO_MASCOT: u8 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Hello = 1,
    HelloAck,
    Page,
    PairLeave,
    PageAck,
    LocationRequest,
    Location,
}

impl Kind {
    pub fn of(frame: &[u8]) -> Option<Kind> {
        Some(match frame.first()? {
            1 => Kind::Hello,
            2 => Kind::HelloAck,
            3 => Kind::Page,
            4 => Kind::PairLeave,
            5 => Kind::PageAck,
            6 => Kind::LocationRequest,
            7 => Kind::Location,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
pub struct Hello {
    pub id: NodeId,
    pub one_time: OneTime,
    pub nonce: Nonce,
    pub name: Name,
    pub mascot: Option<u8>,
}

/// The body of both a hello acknowledgment and a pair leave.
#[derive(Clone, Copy)]
pub struct Agreement {
    pub from: NodeId,
    pub to: NodeId,
    pub confirm: Confirm,
}

/// The start of every frame that can be relayed.
#[derive(Clone, Copy)]
pub struct Route {
    pub to: NodeId,
    pub from: NodeId,
    pub nonce: Nonce,
    pub hops: u8,
}

/// An encrypted body.
#[derive(Clone, Copy)]
pub struct Sealed {
    bytes: [u8; PAGE_BODY_MAX],
    len: u8,
}

impl Sealed {
    pub fn new(body: &[u8]) -> Sealed {
        let mut s = Sealed { bytes: [0; PAGE_BODY_MAX], len: body.len() as u8 };
        s.bytes[..body.len()].copy_from_slice(body);
        s
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[..self.len as usize]
    }

    fn as_ref(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

#[derive(Clone, Copy)]
pub enum Packet {
    Hello(Hello),
    HelloAck(Agreement),
    PairLeave(Agreement),
    Page { route: Route, body: Sealed, mac: Mac },
    PageAck { route: Route, strength: i8, mac: Mac },
    LocationRequest { route: Route, mac: Mac },
    Location { route: Route, body: Sealed, mac: Mac },
}

impl Packet {
    pub fn encode(&self) -> Frame {
        let mut f = Frame::EMPTY;
        let mut start = |kind: Kind, parts: &[&[u8]]| {
            f.push(&[kind as u8, VERSION]);
            parts.iter().for_each(|p| f.push(p));
        };
        match self {
            Packet::Hello(h) => start(
                Kind::Hello,
                &[
                    &h.id,
                    &h.one_time,
                    &h.nonce,
                    &[h.name.len() as u8],
                    h.name.as_bytes(),
                    &[h.mascot.unwrap_or(NO_MASCOT)],
                ],
            ),
            Packet::HelloAck(a) => start(Kind::HelloAck, &[&a.from, &a.to, &a.confirm]),
            Packet::PairLeave(a) => start(Kind::PairLeave, &[&a.from, &a.to, &a.confirm]),
            Packet::Page { route: r, body, mac } => start(
                Kind::Page,
                &[&r.to, &r.from, &r.nonce, &[r.hops, body.len], body.as_ref(), mac],
            ),
            Packet::PageAck { route: r, strength, mac } => start(
                Kind::PageAck,
                &[&r.to, &r.from, &r.nonce, &[r.hops, *strength as u8], mac],
            ),
            Packet::LocationRequest { route: r, mac } => {
                start(Kind::LocationRequest, &[&r.to, &r.from, &r.nonce, &[r.hops], mac])
            }
            Packet::Location { route: r, body, mac } => start(
                Kind::Location,
                &[&r.to, &r.from, &r.nonce, &[r.hops, body.len], body.as_ref(), mac],
            ),
        }
        f
    }

    /// `None` for anything that is not exactly one of our frames.
    pub fn decode(bytes: &[u8]) -> Option<Packet> {
        let kind = Kind::of(bytes)?;
        if *bytes.get(1)? != VERSION {
            return None;
        }
        let mut r = Reader(&bytes[2..]);
        let packet = match kind {
            Kind::Hello => {
                let (id, one_time, nonce) = (r.array()?, r.array()?, r.array()?);
                let len = r.byte()? as usize;
                if len > 15 {
                    return None;
                }
                let name = Name::new(r.take(len)?);
                let mascot = known_mascot(r.byte()?);
                Packet::Hello(Hello { id, one_time, nonce, name, mascot })
            }
            Kind::HelloAck => Packet::HelloAck(r.agreement()?),
            Kind::PairLeave => Packet::PairLeave(r.agreement()?),
            Kind::Page => {
                let (route, len) = (r.route()?, r.byte()? as usize);
                if len > PAGE_BODY_MAX {
                    return None;
                }
                Packet::Page { route, body: Sealed::new(r.take(len)?), mac: r.array()? }
            }
            Kind::PageAck => {
                Packet::PageAck { route: r.route()?, strength: r.byte()? as i8, mac: r.array()? }
            }
            Kind::LocationRequest => {
                Packet::LocationRequest { route: r.route()?, mac: r.array()? }
            }
            Kind::Location => {
                let (route, len) = (r.route()?, r.byte()? as usize);
                if len != LOCATION_BODY {
                    return None;
                }
                Packet::Location { route, body: Sealed::new(r.take(len)?), mac: r.array()? }
            }
        };
        r.0.is_empty().then_some(packet)
    }
}

/// Changes the hop count of an encoded frame, as a relay does.
pub fn set_hops(frame: &mut Frame, hops: u8) {
    if let Some(b) = frame.as_mut_bytes().get_mut(HOPS_AT) {
        *b = hops;
    }
}

pub fn known_mascot(b: u8) -> Option<u8> {
    ((b as usize) < crate::mascots::COUNT).then_some(b)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    fn byte(&mut self) -> Option<u8> {
        self.array().map(|[b]| b)
    }

    fn route(&mut self) -> Option<Route> {
        Some(Route {
            to: self.array()?,
            from: self.array()?,
            nonce: self.array()?,
            hops: self.byte()?,
        })
    }

    fn agreement(&mut self) -> Option<Agreement> {
        Some(Agreement { from: self.array()?, to: self.array()?, confirm: self.array()? })
    }
}

/// What a page says once it is decrypted.
pub struct PageBody {
    pub id: MessageId,
    pub mascot: Option<u8>,
    pub text: Body,
}

impl PageBody {
    pub fn to_sealed(&self) -> Sealed {
        let mut plain = [0; PAGE_BODY_MAX];
        let text = self.text.as_bytes();
        plain[..8].copy_from_slice(&self.id);
        plain[8] = self.mascot.unwrap_or(NO_MASCOT);
        plain[9..9 + text.len()].copy_from_slice(text);
        Sealed::new(&plain[..9 + text.len()])
    }

    pub fn from_plain(plain: &[u8]) -> Option<PageBody> {
        let (head, text) = plain.split_at_checked(9)?;
        Some(PageBody {
            id: head[..8].try_into().ok()?,
            mascot: known_mascot(head[8]),
            text: Body::new(text),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_match_the_master_document() {
        let route = Route { to: [1; 8], from: [2; 8], nonce: [3; 8], hops: HOPS };
        let mac = [4; 8];
        let hello = |name: &str| {
            Packet::Hello(Hello {
                id: [1; 8],
                one_time: [2; 32],
                nonce: [3; 8],
                name: Name::new(name),
                mascot: None,
            })
        };
        let agreement = Agreement { from: [1; 8], to: [2; 8], confirm: [3; 16] };
        let page = |n| Packet::Page { route, body: Sealed::new(&[0; PAGE_BODY_MAX][..n]), mac };
        let location = Packet::Location { route, body: Sealed::new(&[0; 11]), mac };
        for (packet, size) in [
            (hello(""), 52),
            (hello("fifteen letters"), 67),
            (Packet::HelloAck(agreement), 34),
            (page(9), 45),
            (page(88), 124),
            (Packet::PairLeave(agreement), 34),
            (Packet::PageAck { route, strength: -40, mac }, 36),
            (Packet::LocationRequest { route, mac }, 35),
            (location, 47),
        ] {
            let frame = packet.encode();
            let bytes = frame.as_bytes();
            assert_eq!(bytes.len(), size);
            let again = Packet::decode(bytes).expect("decodes").encode();
            assert_eq!(again.as_bytes(), bytes);
            assert!(Packet::decode(&bytes[..size - 1]).is_none());
            assert!(Packet::decode(&[bytes, &[0]].concat()).is_none());
        }
    }
}
