//! Keep one TUN alive while Meshat's carriers reconnect or change network.
use super::*;
use std::io::{Read, Write};

#[cfg(test)]
fn incoming(codec: &Codec, replay: &mut Replay, own: &[u8; 16], wire: &[u8]) -> Option<Vec<u8>> {
    let frame = codec.decode(wire).ok()?;
    if frame.source == *own || frame.kind != 1
        || (frame.destination != *own && frame.destination != GROUP)
        || !replay.accept(&frame) { return None; }
    Some(frame.packet)
}

pub fn run(ip: &str, interface: &str, key: [u8; 32], internet_bind: Option<&str>) -> io::Result<()> {
    let own = address(ip)?;
    let mut tun = super::open_tun(interface, own)?;
    let socket = UdpSocket::bind("127.0.0.1:8790")?;
    socket.connect("127.0.0.1:8791")?;
    socket.set_read_timeout(Some(Duration::from_millis(10)))?;
    let codec = Codec::new(&key);
    let mut uplink = internet_bind.map(crate::uplink::Uplink::bind).transpose()?;
    let mut replay = Replay::default();
    let mut next_hello = Instant::now();
    let mut packet = [0; 2048];
    let mut wire = [0; 1346];
    eprintln!("virtual-network mesh {ip}: waiting for local Meshat, BLE/internet carriers; TUN remains active on disconnect");
    loop {
        if Instant::now() >= next_hello {
            let _ = socket.send(&codec.encode(0, own, [0; 16], &[])?);
            next_hello = Instant::now() + Duration::from_secs(2);
        }
        if let Some(link) = &mut uplink {
            // Bound work per loop so internet traffic cannot starve the local TUN.
            for _ in 0..32 {
                if let Some((frame, wire)) = link.receive(&codec, &mut replay, &own)? {
                    if frame.destination == own || frame.destination == GROUP { tun.write_all(&frame.packet)?; }
                    if frame.destination != own {
                        let _ = socket.send(&wire);
                        link.forward(&frame.source, &frame.destination, &wire);
                    }
                } else { break; }
            }
        }
        match tun.read(&mut packet) {
            Ok(n) if n >= 40 => {
                let destination = packet[24..40].try_into().unwrap();
                if valid_ip_packet(&packet[..n], &own, &destination) {
                    let wire = codec.encode(1, own, destination, &packet[..n])?;
                    // Mark our outbound nonce before sending it into either path.
                    replay.accept(&codec.decode(&wire)?);
                    let _ = socket.send(&wire);
                    if let Some(link) = &uplink { link.forward(&own, &destination, &wire); }
                }
            }
            Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Err(e),
            _ => {}
        }
        match socket.recv(&mut wire) {
            Ok(n) => if let Ok(frame) = codec.decode(&wire[..n]) {
                if frame.source != own && frame.kind == 1 && replay.accept(&frame) {
                    if let Some(link) = &uplink { link.forward(&frame.source, &frame.destination, &wire[..n]); }
                    if frame.destination == own || frame.destination == GROUP { tun.write_all(&frame.packet)?; }
                }
            },
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::ConnectionRefused) => {
                if e.kind() == io::ErrorKind::ConnectionRefused { std::thread::sleep(Duration::from_millis(10)); }
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_authenticated_packets_once_across_carriers_and_rejects_other_destinations() {
        let codec = Codec::new(&[7; 32]);
        let own = address("fd7a:115c:a1e0::4").unwrap();
        let other = address("fd7a:115c:a1e0::2").unwrap();
        let mut packet = vec![0; 40]; packet[0] = 0x60;
        packet[8..24].copy_from_slice(&other); packet[24..40].copy_from_slice(&own);
        let wire = codec.encode(1, other, own, &packet).unwrap();
        let mut replay = Replay::default();
        assert_eq!(incoming(&codec, &mut replay, &own, &wire), Some(packet.clone()));
        assert_eq!(incoming(&codec, &mut replay, &own, &wire), None);
        assert_eq!(incoming(&Codec::new(&[8;32]), &mut Replay::default(), &own, &wire), None);
        assert_eq!(incoming(&codec, &mut Replay::default(), &other, &wire), None);
        packet[24..40].copy_from_slice(&GROUP);
        let multicast = codec.encode(1, other, GROUP, &packet).unwrap();
        assert_eq!(incoming(&codec, &mut replay, &own, &multicast), Some(packet));
    }
}
