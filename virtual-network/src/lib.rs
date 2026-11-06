//! Experimental IPv6 overlay. Local TUN/VpnService adapters own interfaces;
//! the relay forwards authenticated packets and never routes to the public Internet.
use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io,
    net::{Ipv6Addr, SocketAddr, UdpSocket},
    time::{Duration, Instant},
};
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod direct;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod mesh;
pub mod uplink;
#[cfg(target_os = "macos")]
mod tun_macos;
pub const PREFIX: [u8; 8] = [0xfd, 0x7a, 0x11, 0x5c, 0xa1, 0xe0, 0, 0];
pub const MTU: usize = 1280;
/// Application discovery group, scoped to this authenticated overlay only.
pub const GROUP: [u8; 16] = [0xff, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x17, 0x32];
const MAGIC: &[u8; 4] = b"MPV1";
const LIMIT: usize = 4 + 12 + 33 + MTU + 16;
const LEASE: Duration = Duration::from_secs(60);
fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid virtual-network packet")
}
pub fn address(value: &str) -> io::Result<[u8; 16]> {
    let ip = value.parse::<Ipv6Addr>().map_err(|_| invalid())?.octets();
    if ip[..8] != PREFIX || ip[8..].iter().all(|b| *b == 0) {
        return Err(invalid());
    }
    Ok(ip)
}
pub fn read_key(path: &str) -> io::Result<[u8; 32]> {
    let raw = std::fs::read_to_string(path)?;
    let hex = raw.trim();
    if hex.len() != 64 || !hex.is_ascii() {
        return Err(invalid());
    }
    let mut key = [0; 32];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| invalid())?;
    }
    Ok(key)
}
#[derive(Clone)]
pub struct Codec(Aes256Gcm);
#[derive(Debug)]
pub struct Frame {
    pub kind: u8,
    pub source: [u8; 16],
    pub destination: [u8; 16],
    pub packet: Vec<u8>,
    nonce: [u8; 12],
}
impl Codec {
    pub fn new(key: &[u8; 32]) -> Self {
        Self(Aes256Gcm::new(key.into()))
    }
    pub fn encode(
        &self,
        kind: u8,
        source: [u8; 16],
        destination: [u8; 16],
        packet: &[u8],
    ) -> io::Result<Vec<u8>> {
        let mut nonce = [0; 12];
        getrandom::getrandom(&mut nonce).map_err(|_| invalid())?;
        let mut plain = vec![kind];
        plain.extend(source);
        plain.extend(destination);
        plain.extend(packet);
        let cipher = self
            .0
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &plain,
                    aad: MAGIC,
                },
            )
            .map_err(|_| invalid())?;
        let mut wire = MAGIC.to_vec();
        wire.extend(nonce);
        wire.extend(cipher);
        Ok(wire)
    }
    pub fn decode(&self, wire: &[u8]) -> io::Result<Frame> {
        if wire.len() < 65 || wire.len() > LIMIT || &wire[..4] != MAGIC {
            return Err(invalid());
        }
        let nonce: [u8; 12] = wire[4..16].try_into().unwrap();
        let plain = self
            .0
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &wire[16..],
                    aad: MAGIC,
                },
            )
            .map_err(|_| invalid())?;
        let frame = Frame {
            kind: plain[0],
            source: plain[1..17].try_into().unwrap(),
            destination: plain[17..33].try_into().unwrap(),
            packet: plain[33..].to_vec(),
            nonce,
        };
        match frame.kind {
            0 if frame.source[..8] == PREFIX
                && frame.source[8..].iter().any(|v| *v != 0)
                && frame.destination == [0; 16]
                && frame.packet.is_empty() => {}
            1 if valid_ip_packet(&frame.packet, &frame.source, &frame.destination) => {}
            2 if frame.source == [0; 16]
                && frame.destination[..8] == PREFIX
                && frame.packet.is_empty() => {}
            _ => return Err(invalid()),
        }
        Ok(frame)
    }
}
pub fn valid_ip_packet(packet: &[u8], source: &[u8; 16], destination: &[u8; 16]) -> bool {
    packet.len() >= 40
        && packet.len() <= MTU
        && packet[0] >> 4 == 6
        && 40 + u16::from_be_bytes([packet[4], packet[5]]) as usize == packet.len()
        && source[..8] == PREFIX
        && (destination[..8] == PREFIX || *destination == GROUP)
        && packet[8..24] == source[..]
        && packet[24..40] == destination[..]
}
#[derive(Default)]
pub struct Replay {
    set: HashSet<[u8; 12]>,
    order: VecDeque<[u8; 12]>,
}
impl Replay {
    pub fn accept(&mut self, frame: &Frame) -> bool {
        if !self.set.insert(frame.nonce) {
            return false;
        }
        self.order.push_back(frame.nonce);
        if self.order.len() > 8192 {
            if let Some(old) = self.order.pop_front() {
                self.set.remove(&old);
            }
        }
        true
    }
}
pub fn relay(bind: &str, key: [u8; 32]) -> io::Result<()> {
    let socket = UdpSocket::bind(bind)?;
    socket.set_read_timeout(Some(Duration::from_secs(1)))?;
    let codec = Codec::new(&key);
    let mut routes: HashMap<[u8; 16], (SocketAddr, Instant)> = HashMap::new();
    let mut replay = Replay::default();
    let mut buffer = [0; 2048];
    eprintln!(
        "virtual-network relay {} prefix fd7a:115c:a1e0::/64",
        socket.local_addr()?
    );
    loop {
        routes.retain(|_, (_, last)| last.elapsed() < LEASE);
        let (n, remote) = match socket.recv_from(&mut buffer) {
            Ok(value) => value,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(e) => return Err(e),
        };
        let frame = match codec.decode(&buffer[..n]) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !replay.accept(&frame) {
            continue;
        }
        if frame.kind == 0 {
            if routes.len() >= 32 && !routes.contains_key(&frame.source) {
                continue;
            }
            if !routes.contains_key(&frame.source) {
                eprintln!("registered {}", Ipv6Addr::from(frame.source));
            }
            routes.insert(frame.source, (remote, Instant::now()));
            let ack = codec.encode(2, [0; 16], frame.source, &[])?;
            let _ = socket.send_to(&ack, remote);
        } else if frame.kind == 1 {
            if routes.get(&frame.source).map(|(addr, _)| *addr) != Some(remote) {
                continue;
            }
            if frame.destination == GROUP {
                for (ip, (target, _)) in &routes {
                    if *ip != frame.source {
                        let _ = socket.send_to(&buffer[..n], target);
                    }
                }
            } else if let Some((target, _)) = routes.get(&frame.destination) {
                let _ = socket.send_to(&buffer[..n], target);
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn node(remote: &str, ip: &str, interface: &str, key: [u8; 32]) -> io::Result<()> {
    use std::io::{Read, Write};
    let own = address(ip)?;
    let remote: SocketAddr = remote.parse().map_err(|_| invalid())?;
    let mut tun = open_tun(interface, own)?;
    let socket = UdpSocket::bind(if remote.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    })?;
    socket.connect(remote)?;
    socket.set_read_timeout(Some(Duration::from_millis(10)))?;
    let codec = Codec::new(&key);
    let mut replay = Replay::default();
    let mut next_hello = Instant::now();
    let mut buffer = [0; 2048];
    let mut packet = [0; 2048];
    eprintln!("virtual-network node {ip} on {interface}; existing interface must have address/route configured");
    loop {
        if Instant::now() >= next_hello {
            socket.send(&codec.encode(0, own, [0; 16], &[])?)?;
            next_hello = Instant::now() + Duration::from_secs(5);
        }
        match tun.read(&mut packet) {
            Ok(n) if n >= 40 => {
                let destination = packet[24..40].try_into().unwrap();
                if valid_ip_packet(&packet[..n], &own, &destination) {
                    let _ = socket.send(&codec.encode(1, own, destination, &packet[..n])?);
                }
            }
            Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Err(e),
            _ => {}
        }
        match socket.recv(&mut buffer) {
            Ok(n) => {
                if let Ok(frame) = codec.decode(&buffer[..n]) {
                    if (frame.destination == own || frame.destination == GROUP)
                        && replay.accept(&frame)
                        && frame.kind == 1
                    {
                        tun.write_all(&frame.packet)?;
                    }
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::ConnectionRefused
                ) => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(target_os = "linux")]
fn open_tun(interface: &str, _own: [u8;16]) -> io::Result<std::fs::File> {
    use std::{fs::OpenOptions, os::fd::AsRawFd, os::unix::fs::OpenOptionsExt};
    if interface.is_empty()
        || interface.len() >= libc::IFNAMSIZ
        || !interface.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(invalid());
    }
    let tun = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open("/dev/net/tun")?;
    let mut request: libc::ifreq = unsafe { std::mem::zeroed() };
    for (i, b) in interface.bytes().enumerate() {
        request.ifr_name[i] = b as libc::c_char;
    }
    request.ifr_ifru.ifru_flags = (libc::IFF_TUN | libc::IFF_NO_PI) as libc::c_short;
    if unsafe { libc::ioctl(tun.as_raw_fd(), 0x400454ca as libc::c_ulong, &request) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(tun)
}

#[cfg(target_os = "macos")]
fn open_tun(interface: &str, own: [u8;16]) -> io::Result<tun_macos::Tun> {tun_macos::open(interface, own)}

pub fn cli(args: &[String]) -> io::Result<()> {
    match args.first().map(String::as_str) {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some("mesh") if args.len() == 4 || args.len() == 5 => mesh::run(&args[1], &args[2], read_key(&args[3])?, args.get(4).map(String::as_str)),
        Some("relay") if args.len() == 3 => relay(&args[1], read_key(&args[2])?),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some("lan") if args.len() == 4 || args.len() == 5 => direct::run(&args[1], &args[2], read_key(&args[3])?, args.get(4).map(String::as_str)),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some("node") if args.len() == 5 => node(&args[1], &args[2], &args[3], read_key(&args[4])?),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "overlay mesh IPV6 INTERFACE KEYFILE [INTERNET_BIND] | overlay lan IPV6 INTERFACE KEYFILE [PHYSICAL_INTERFACE] | overlay relay BIND KEYFILE | overlay node REMOTE IPV6 INTERFACE KEYFILE",
        )),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn packet() -> (Vec<u8>, [u8; 16], [u8; 16]) {
        let a = address("fd7a:115c:a1e0::1").unwrap();
        let b = address("fd7a:115c:a1e0::2").unwrap();
        let mut p = vec![0; 40];
        p[0] = 0x60;
        p[8..24].copy_from_slice(&a);
        p[24..40].copy_from_slice(&b);
        (p, a, b)
    }
    #[test]
    fn authenticated_roundtrip_and_replay() {
        let c = Codec::new(&[3; 32]);
        let (p, a, b) = packet();
        let wire = c.encode(1, a, b, &p).unwrap();
        let f = c.decode(&wire).unwrap();
        assert_eq!(f.packet, p);
        let mut r = Replay::default();
        assert!(r.accept(&f));
        assert!(!r.accept(&f));
    }
    #[test]
    fn rejects_tampering_wrong_key_and_bad_lengths() {
        let c = Codec::new(&[3; 32]);
        let (p, a, b) = packet();
        let mut wire = c.encode(1, a, b, &p).unwrap();
        assert!(Codec::new(&[4; 32]).decode(&wire).is_err());
        wire[20] ^= 1;
        assert!(c.decode(&wire).is_err());
        for n in 0..65 {
            assert!(c.decode(&vec![0; n]).is_err());
        }
    }
    #[test]
    fn cannot_forward_outside_overlay_or_spoof_source() {
        let (mut p, a, b) = packet();
        p[8] = 0x20;
        assert!(!valid_ip_packet(&p, &a, &b));
        assert!(address("2001:db8::1").is_err());
        assert!(address("fd7a:115c:a1e0::").is_err());
    }
}
