use std::net::UdpSocket;

use lmu_rust::messages::Info;
use prost::Message;

fn main() -> anyhow::Result<()> {
    let socket = UdpSocket::bind("127.0.0.1:0")?;
    socket.send_to(b"HELLO", "127.0.0.1:12345")?;

    let mut buf = [0u8; 1024];
    loop {
        let (nb_bytes, _) = socket.recv_from(&mut buf)?;
        match Info::decode(&buf[..nb_bytes]) {
            Ok(info) => println!("#{} {} (value = {:.1})", info.id, info.text, info.value),
            Err(e) => eprintln!("message invalide ({nb_bytes} octets) : {e}"),
        }
    }
}
