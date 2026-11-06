//! Fully connected LAN overlay: authenticated discovery, no relay or fixed peer.
use super::*;
use std::{
    io::{Read, Write},
    net::Ipv4Addr,
};
pub const DISCOVERY: Ipv4Addr = Ipv4Addr::new(239, 255, 77, 86);
pub const PORT: u16 = 8789;
const EXPIRY: Duration = Duration::from_secs(15);
pub struct Peers {
    own: [u8; 16],
    members: HashMap<[u8; 16], (SocketAddr, Instant)>,
}
impl Peers {
    pub fn new(own: [u8; 16]) -> Self {
        Self {
            own,
            members: HashMap::new(),
        }
    }
    pub fn expire(&mut self, now: Instant) {
        self.members
            .retain(|_, (_, at)| now.duration_since(*at) < EXPIRY);
    }
    pub fn receive(&mut self, frame: &Frame, remote: SocketAddr, now: Instant) -> bool {
        self.expire(now);
        if frame.source == self.own || remote.port() != PORT {
            return false;
        }
        if frame.kind == 0 {
            if self.members.len() < 32 || self.members.contains_key(&frame.source) {
                self.members.insert(frame.source, (remote, now));
            }
            return false;
        }
        frame.kind == 1
            && (frame.destination == self.own || frame.destination == GROUP)
            && self.members.get(&frame.source).map(|(addr, _)| *addr) == Some(remote)
    }
    pub fn targets(&self, destination: [u8; 16]) -> Vec<SocketAddr> {
        if destination == GROUP {
            self.members.values().map(|(addr, _)| *addr).collect()
        } else {
            self.members
                .get(&destination)
                .map(|(addr, _)| vec![*addr])
                .unwrap_or_default()
        }
    }
}
pub fn run(ip: &str, interface: &str, key: [u8; 32], physical: Option<&str>) -> io::Result<()> {
    let own = address(ip)?;
    let mut tun = super::open_tun(interface, own)?;
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT))?;
    let local = if let Some(name) = physical {
        physical_ipv4(name)?
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    socket.join_multicast_v4(&DISCOVERY, &local)?;
    if physical.is_some() {
        use std::os::fd::AsRawFd;
        let value = libc::in_addr {
            s_addr: u32::from_ne_bytes(local.octets()),
        };
        let result = unsafe {
            libc::setsockopt(
                socket.as_raw_fd(),
                libc::IPPROTO_IP,
                libc::IP_MULTICAST_IF,
                &value as *const _ as *const libc::c_void,
                std::mem::size_of_val(&value) as libc::socklen_t,
            )
        };
        if result < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    socket.set_multicast_loop_v4(false)?;
    socket.set_multicast_ttl_v4(1)?;
    socket.set_read_timeout(Some(Duration::from_millis(10)))?;
    let codec = Codec::new(&key);
    let mut replay = Replay::default();
    let mut peers = Peers::new(own);
    let mut next = Instant::now();
    let mut wire = [0; 2048];
    let mut packet = [0; 2048];
    eprintln!("virtual-network LAN {ip}: direct peers, discovery {DISCOVERY}:{PORT}, no relay");
    loop {
        let now = Instant::now();
        peers.expire(now);
        if now >= next {
            let hello = codec.encode(0, own, [0; 16], &[])?;
            let _ = socket.send_to(&hello, (DISCOVERY, PORT));
            for target in peers.targets(GROUP) {
                let _ = socket.send_to(&hello, target);
            }
            next = now + Duration::from_secs(2);
        }
        match tun.read(&mut packet) {
            Ok(n) if n >= 40 => {
                let dst = packet[24..40].try_into().unwrap();
                if valid_ip_packet(&packet[..n], &own, &dst) {
                    let data = codec.encode(1, own, dst, &packet[..n])?;
                    for target in peers.targets(dst) {
                        let _ = socket.send_to(&data, target);
                    }
                }
            }
            Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Err(e),
            _ => {}
        }
        match socket.recv_from(&mut wire) {
            Ok((n, remote)) => {
                if let Ok(frame) = codec.decode(&wire[..n]) {
                    if replay.accept(&frame) && peers.receive(&frame, remote, Instant::now()) {
                        tun.write_all(&frame.packet)?;
                    }
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(e),
        }
    }
}
fn physical_ipv4(name: &str) -> io::Result<Ipv4Addr> {
    let mut head = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut cursor = head;
    let mut found = None;
    while !cursor.is_null() {
        let entry = unsafe { &*cursor };
        if !entry.ifa_addr.is_null()
            && unsafe { (*entry.ifa_addr).sa_family as i32 } == libc::AF_INET
            && unsafe { std::ffi::CStr::from_ptr(entry.ifa_name) }.to_bytes() == name.as_bytes()
        {
            let addr = unsafe { &*(entry.ifa_addr as *const libc::sockaddr_in) };
            found = Some(Ipv4Addr::from(addr.sin_addr.s_addr.to_ne_bytes()));
            break;
        }
        cursor = entry.ifa_next;
    }
    unsafe { libc::freeifaddrs(head) };
    found.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "physical interface has no IPv4 address",
        )
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_physical_interface_never_falls_back_to_default() {
        assert_eq!(physical_ipv4(if cfg!(target_os="macos"){"lo0"}else{"lo"}).unwrap(), Ipv4Addr::LOCALHOST);
        assert_eq!(physical_ipv4("missing-master-p2p").unwrap_err().kind(), io::ErrorKind::AddrNotAvailable);
    }
    #[test]
    fn direct_peers_discover_expire_and_reject_unregistered_sources() {
        let a = address("fd7a:115c:a1e0::1").unwrap();
        let b = address("fd7a:115c:a1e0::2").unwrap();
        let c = address("fd7a:115c:a1e0::3").unwrap();
        let codec = Codec::new(&[7; 32]);
        let remote = "192.168.1.2:8789".parse().unwrap();
        let other = "192.168.1.3:8789".parse().unwrap();
        let now = Instant::now();
        let mut peers = Peers::new(a);
        let mut packet = vec![0; 40];
        packet[0] = 0x60;
        packet[8..24].copy_from_slice(&b);
        packet[24..40].copy_from_slice(&a);
        let data = codec
            .decode(&codec.encode(1, b, a, &packet).unwrap())
            .unwrap();
        assert!(!peers.receive(&data, remote, now));
        let hello = codec
            .decode(&codec.encode(0, b, [0; 16], &[]).unwrap())
            .unwrap();
        peers.receive(&hello, remote, now);
        assert!(peers.receive(&data, remote, now));
        assert!(!peers.receive(&data, other, now));
        peers.receive(
            &codec
                .decode(&codec.encode(0, c, [0; 16], &[]).unwrap())
                .unwrap(),
            other,
            now,
        );
        assert_eq!(peers.targets(GROUP).len(), 2);
        assert_eq!(peers.targets(b), vec![remote]);
        peers.expire(now + EXPIRY);
        assert!(peers.targets(GROUP).is_empty());
    }
}
