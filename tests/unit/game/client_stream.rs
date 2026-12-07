//! Unit tests of `src/game/src/client_stream.rs`; compiled into that module as its `tests` child.

use super::*;
use hyunasf_crypto::CipherRole;
use hyunasf_protocol::generated::client_to_game::Handshake;
use hyunasf_protocol::generated::headers::client_to_game as header;
use hyunasf_protocol::wire::WireCodec;
use tokio::io::duplex;

fn handshake_packet(handshake: u32) -> Vec<u8> {
    Handshake { header: header::HANDSHAKE, handshake, time: 7, delta: 1 }.to_wire_bytes()
}

async fn no_extra(stream: &mut ClientStream<tokio::io::DuplexStream>) -> Result<Option<ClientPacket>, StreamError> {
    stream.read_packet(|_, _| 0).await
}

#[tokio::test]
async fn packets_are_split_even_when_they_arrive_in_pieces_or_together() {
    let (mut peer, near) = duplex(1024);
    let mut stream = ClientStream::new(near);
    let (first, second) = (handshake_packet(1), handshake_packet(2));
    // Padding zeros, the first packet in two halves, the second packet glued to it.
    peer.write_all(&[0, 0]).await.unwrap();
    peer.write_all(&first[..5]).await.unwrap();
    let reader = tokio::spawn(async move {
        let one = no_extra(&mut stream).await.unwrap().unwrap();
        let two = no_extra(&mut stream).await.unwrap().unwrap();
        (one, two, no_extra(&mut stream).await.unwrap())
    });
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let mut rest = first[5..].to_vec();
    rest.extend(&second);
    peer.write_all(&rest).await.unwrap();
    drop(peer);
    let (one, two, end) = reader.await.unwrap();
    assert_eq!((one.name, &one.bytes[..]), ("Handshake", &first[..]));
    assert_eq!(&two.bytes[..], &second[..]);
    assert!(end.is_none(), "closing the connection ends the stream");
}

#[tokio::test]
async fn unknown_headers_are_refused() {
    let (mut peer, near) = duplex(64);
    let mut stream = ClientStream::new(near);
    peer.write_all(&[200]).await.unwrap();
    assert!(matches!(no_extra(&mut stream).await, Err(StreamError::UnknownHeader(200))));
}

#[tokio::test]
async fn packets_after_the_key_agreement_are_decrypted_with_the_cipher_activated_in_between() {
    let secret: Vec<u8> = (0u8..64).collect();
    let (mut peer, near) = duplex(1024);
    let mut stream = ClientStream::new(near);

    // The client's side of the same cipher; its first packet is plain, everything after it is encrypted.
    let mut client_cipher = Cipher::from_shared_secret(CipherRole::Client, &secret).unwrap();
    let plain_packet = handshake_packet(10);
    let mut encrypted_packet = handshake_packet(11);
    client_cipher.encrypt(&mut encrypted_packet);
    let mut wire = plain_packet.clone();
    wire.extend(&encrypted_packet); // both arrive in one read
    peer.write_all(&wire).await.unwrap();

    let first = no_extra(&mut stream).await.unwrap().unwrap();
    assert_eq!(&first.bytes[..], &plain_packet[..]);
    // The handler activates the cipher between the two packets.
    *stream.cipher_mut() = Cipher::from_shared_secret(CipherRole::Server, &secret).unwrap();
    let second = no_extra(&mut stream).await.unwrap().unwrap();
    assert_eq!(&second.bytes[..], &handshake_packet(11)[..]);

    // Replies are encrypted for the client.
    stream.send(&handshake_packet(12)).await.unwrap();
    let mut reply = vec![0u8; handshake_packet(12).len()];
    peer.read_exact(&mut reply).await.unwrap();
    client_cipher.decrypt(&mut reply);
    assert_eq!(reply, handshake_packet(12));
}

#[tokio::test]
async fn extra_bytes_announced_by_the_fixed_part_belong_to_the_packet() {
    let (mut peer, near) = duplex(1024);
    let mut stream = ClientStream::new(near);
    let mut packet = handshake_packet(3);
    packet.extend([9, 9, 9]);
    peer.write_all(&packet).await.unwrap();
    peer.write_all(&handshake_packet(4)).await.unwrap();
    let first = stream.read_packet(|packet_header, _| if packet_header == header::HANDSHAKE { 3 } else { 0 }).await.unwrap().unwrap();
    assert_eq!(first.bytes.len(), packet.len());
    let second = no_extra(&mut stream).await.unwrap().unwrap();
    assert_eq!(second.bytes.len(), handshake_packet(4).len());
}
