use master_virtual_network::{address, Codec, GROUP};
use std::{
    fs,
    net::UdpSocket,
    process::{Child, Command, Stdio},
    time::Duration,
};
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[test]
fn real_udp_relay_delivers_only_authenticated_overlay_packets() {
    let reservation = UdpSocket::bind("127.0.0.1:0").unwrap();
    let bind = reservation.local_addr().unwrap();
    drop(reservation);
    let key_path =
        std::env::temp_dir().join(format!("master-overlay-test-{}.key", std::process::id()));
    fs::write(&key_path, "03".repeat(32)).unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_master-overlay"))
        .args(["relay", &bind.to_string(), key_path.to_str().unwrap()])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _process = Process(child);
    let codec = Codec::new(&[3; 32]);
    let a = UdpSocket::bind("127.0.0.1:0").unwrap();
    let b = UdpSocket::bind("127.0.0.1:0").unwrap();
    for socket in [&a, &b] {
        socket.connect(bind).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(150)))
            .unwrap();
    }
    let ip_a = address("fd7a:115c:a1e0::1").unwrap();
    let ip_b = address("fd7a:115c:a1e0::2").unwrap();
    let mut buffer = [0; 2048];
    for (socket, ip) in [(&a, ip_a), (&b, ip_b)] {
        let mut registered = false;
        for _ in 0..20 {
            socket
                .send(&codec.encode(0, ip, [0; 16], &[]).unwrap())
                .ok();
            if let Ok(n) = socket.recv(&mut buffer) {
                assert_eq!(codec.decode(&buffer[..n]).unwrap().kind, 2);
                registered = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            registered,
            "registration must receive authenticated acknowledgement"
        );
    }
    let mut packet = vec![0; 44];
    packet[0] = 0x60;
    packet[5] = 4;
    packet[6] = 59;
    packet[7] = 64;
    packet[8..24].copy_from_slice(&ip_a);
    packet[24..40].copy_from_slice(&ip_b);
    packet[40..].copy_from_slice(b"test");
    let wire = codec.encode(1, ip_a, ip_b, &packet).unwrap();
    a.send(&wire).unwrap();
    let n = b.recv(&mut buffer).unwrap();
    assert_eq!(codec.decode(&buffer[..n]).unwrap().packet, packet);
    a.send(&wire).unwrap();
    assert!(
        b.recv(&mut buffer).is_err(),
        "duplicate packet must be dropped"
    );
    let wrong = Codec::new(&[4; 32]).encode(1, ip_a, ip_b, &packet).unwrap();
    a.send(&wrong).unwrap();
    assert!(b.recv(&mut buffer).is_err(), "wrong key must not relay");
    let c = UdpSocket::bind("127.0.0.1:0").unwrap();
    c.connect(bind).unwrap();
    c.set_read_timeout(Some(Duration::from_millis(150)))
        .unwrap();
    let ip_c = address("fd7a:115c:a1e0::3").unwrap();
    c.send(&codec.encode(0, ip_c, [0; 16], &[]).unwrap())
        .unwrap();
    c.recv(&mut buffer).unwrap();
    packet[24..40].copy_from_slice(&GROUP);
    a.send(&codec.encode(1, ip_a, GROUP, &packet).unwrap())
        .unwrap();
    for receiver in [&b, &c] {
        let n = receiver.recv(&mut buffer).unwrap();
        assert_eq!(codec.decode(&buffer[..n]).unwrap().packet, packet);
    }
    assert!(
        a.recv(&mut buffer).is_err(),
        "multicast excludes its sender"
    );
    packet[24] = 0xff;
    packet[25] = 0x02;
    let outside: [u8; 16] = packet[24..40].try_into().unwrap();
    a.send(&codec.encode(1, ip_a, outside, &packet).unwrap())
        .unwrap();
    assert!(
        b.recv(&mut buffer).is_err(),
        "other multicast groups must not relay"
    );
    fs::remove_file(key_path).unwrap();
}
