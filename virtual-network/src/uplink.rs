//! Authenticated internet endpoints for a Master that also belongs to the mesh.
use super::*;

#[derive(Default)]
pub struct Routes(HashMap<[u8; 16], (SocketAddr, Instant)>);
impl Routes {
    pub fn register(&mut self, ip: [u8; 16], remote: SocketAddr) -> bool {
        self.0.retain(|_, (_, at)| at.elapsed() < LEASE);
        if self.0.len() >= 32 && !self.0.contains_key(&ip) { return false; }
        self.0.insert(ip, (remote, Instant::now()));
        true
    }
    pub fn accepts(&self, ip: &[u8; 16], remote: SocketAddr) -> bool {
        self.0.get(ip).is_some_and(|(addr, at)| *addr == remote && at.elapsed() < LEASE)
    }
    pub fn targets(&self, source: &[u8; 16], destination: &[u8; 16]) -> Vec<SocketAddr> {
        self.0.iter().filter(|(ip, (_, at))| at.elapsed() < LEASE && *ip != source
            && (**ip == *destination || *destination == GROUP))
            .map(|(_, (remote, _))| *remote).collect()
    }
}

pub struct Uplink { socket: UdpSocket, routes: Routes }
impl Uplink {
    pub fn bind(bind: &str) -> io::Result<Self> {
        let socket = UdpSocket::bind(bind)?;
        socket.set_nonblocking(true)?;
        eprintln!("Master internet listening on {}", socket.local_addr()?);
        Ok(Self { socket, routes: Routes::default() })
    }
    pub fn receive(&mut self, codec: &Codec, replay: &mut Replay, own: &[u8; 16]) -> io::Result<Option<(Frame, Vec<u8>)>> {
        let mut buffer = [0; 1346];
        let (n, remote) = match self.socket.recv_from(&mut buffer) {
            Ok(v) => v,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(None),
            Err(e) => return Err(e),
        };
        let frame = match codec.decode(&buffer[..n]) { Ok(f) => f, Err(_) => return Ok(None) };
        if frame.source == *own || frame.kind == 2 { return Ok(None); }
        if frame.kind == 1 && !self.routes.accepts(&frame.source, remote) { return Ok(None); }
        if !replay.accept(&frame) { return Ok(None); }
        if frame.kind == 0 {
            if self.routes.register(frame.source, remote) {
                let ack = codec.encode(2, [0; 16], frame.source, &[])?;
                let _ = self.socket.send_to(&ack, remote);
            }
            return Ok(None);
        }
        Ok(Some((frame, buffer[..n].to_vec())))
    }
    pub fn forward(&self, source: &[u8; 16], destination: &[u8; 16], wire: &[u8]) {
        for remote in self.routes.targets(source, destination) { let _ = self.socket.send_to(wire, remote); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn udp_handshake_reconnect_and_bridge_return_path() {
        let mut link = Uplink::bind("127.0.0.1:0").unwrap();
        let remote = link.socket.local_addr().unwrap();
        let codec = Codec::new(&[7; 32]);
        let mut replay = Replay::default();
        let own = address("fd7a:115c:a1e0::1").unwrap();
        let phone = address("fd7a:115c:a1e0::2").unwrap();
        let peer = address("fd7a:115c:a1e0::3").unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client.connect(remote).unwrap();
        client.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        let mut bytes = [0; 2048];
        let hello = codec.encode(0, phone, [0; 16], &[]).unwrap();
        client.send(&hello).unwrap();
        assert!(link.receive(&codec, &mut replay, &own).unwrap().is_none());
        let n = client.recv(&mut bytes).unwrap();
        assert_eq!(codec.decode(&bytes[..n]).unwrap().kind, 2);
        let mut packet = vec![0; 40]; packet[0] = 0x60;
        packet[8..24].copy_from_slice(&phone); packet[24..40].copy_from_slice(&peer);
        let wire = codec.encode(1, phone, peer, &packet).unwrap();
        client.send(&wire).unwrap();
        let (frame, forwarded) = link.receive(&codec, &mut replay, &own).unwrap().unwrap();
        assert_eq!(frame.destination, peer); assert_eq!(forwarded, wire);
        client.send(&wire).unwrap();
        assert!(link.receive(&codec, &mut replay, &own).unwrap().is_none());
        let moved = UdpSocket::bind("127.0.0.1:0").unwrap();
        moved.connect(remote).unwrap(); moved.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        // Neither an old hello nor a data packet can move the registered endpoint.
        moved.send(&hello).unwrap();
        assert!(link.receive(&codec, &mut replay, &own).unwrap().is_none());
        moved.send(&codec.encode(1, phone, peer, &packet).unwrap()).unwrap();
        assert!(link.receive(&codec, &mut replay, &own).unwrap().is_none());
        moved.send(&Codec::new(&[8;32]).encode(0, phone, [0;16], &[]).unwrap()).unwrap();
        assert!(link.receive(&codec, &mut replay, &own).unwrap().is_none());
        moved.send(&codec.encode(0, phone, [0;16], &[]).unwrap()).unwrap();
        assert!(link.receive(&codec, &mut replay, &own).unwrap().is_none());
        moved.recv(&mut bytes).unwrap();
        packet[8..24].copy_from_slice(&peer); packet[24..40].copy_from_slice(&phone);
        let reply = codec.encode(1, peer, phone, &packet).unwrap();
        link.forward(&peer, &phone, &reply);
        let n = moved.recv(&mut bytes).unwrap(); assert_eq!(&bytes[..n], &reply);
        assert!(client.recv(&mut bytes).is_err());
    }
    #[test]
    fn endpoint_changes_and_multicast_excludes_sender() {
        let a = address("fd7a:115c:a1e0::2").unwrap();
        let b = address("fd7a:115c:a1e0::3").unwrap();
        let first = "127.0.0.1:1001".parse().unwrap();
        let moved = "127.0.0.1:1002".parse().unwrap();
        let other = "127.0.0.1:1003".parse().unwrap();
        let mut routes = Routes::default();
        routes.register(a, first); routes.register(b, other); routes.register(a, moved);
        assert!(!routes.accepts(&a, first));
        assert!(routes.accepts(&a, moved));
        assert_eq!(routes.targets(&a, &GROUP), vec![other]);
        assert_eq!(routes.targets(&b, &a), vec![moved]);
        routes.0.get_mut(&a).unwrap().1 = Instant::now() - LEASE;
        assert!(!routes.accepts(&a, moved));
        assert!(routes.targets(&b, &a).is_empty());
    }
}
