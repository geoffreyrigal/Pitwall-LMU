use std::{
    collections::HashSet,
    net::{SocketAddr, UdpSocket},
    sync::{Arc, RwLock},
    thread,
    time::Duration,
};

use lmu_rust::messages::Info;
use prost::Message;

fn main() -> anyhow::Result<()> {
    let socket = Arc::new(UdpSocket::bind("127.0.0.1:12345")?);
    let clients: Arc<RwLock<HashSet<SocketAddr>>> = Arc::new(RwLock::new(HashSet::new()));

    // Fil d'inscription : mémorise l'adresse de chaque expéditeur
    {
        let socket = Arc::clone(&socket);
        let clients = Arc::clone(&clients);
        thread::spawn(move || {
            let mut buf = [0u8; 1024];
            loop {
                if let Ok((_, sender)) = socket.recv_from(&mut buf) {
                    clients.write().unwrap().insert(sender);
                }
            }
        });
    }

    // Fil principal : envoie un message Info encodé en protobuf à tous les clients inscrits
    let mut buf = Vec::with_capacity(64);
    for id in 0u32.. {
        let info = Info {
            id,
            text: format!("info n°{id}"),
            value: f64::from(id) * 0.1,
        };
        buf.clear();
        info.encode(&mut buf)?;

        for addr in clients.read().unwrap().iter() {
            if let Err(e) = socket.send_to(&buf, addr) {
                eprintln!("envoi vers {addr} impossible : {e}");
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}
