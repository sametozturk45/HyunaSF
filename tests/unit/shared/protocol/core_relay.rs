//! Unit tests of `src/shared/protocol/src/core_relay.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::message_codec::MessageCodec;

#[test]
fn the_messages_survive_the_way() {
    let name = Packed(FixedCString::from_bytes(b"\xDDsmail"));
    let whisper = RelayedWhisper { target_name: name.clone(), packet: vec![34, 1, 0xFE] };
    let sender = ReturnAddress { core: 3, handle: 77 };
    for refusal in [WhisperRefusal::NotInGame, WhisperRefusal::TargetBlocks, WhisperRefusal::SenderBlocks] {
        let request = RelayRequest::WhisperRefused { sender, target_name: name.clone(), refusal };
        assert_eq!(RelayRequest::from_message_bytes(&request.to_message_bytes()), Ok(request));
        let delivery = RelayDelivery::WhisperRefused { target_name: name.clone(), refusal };
        assert_eq!(RelayDelivery::from_message_bytes(&delivery.to_message_bytes()), Ok(delivery));
    }
    let request = RelayRequest::Whisper { whisper: whisper.clone() };
    assert_eq!(RelayRequest::from_message_bytes(&request.to_message_bytes()), Ok(request));
    let delivery = RelayDelivery::Whisper { sender, whisper };
    assert_eq!(RelayDelivery::from_message_bytes(&delivery.to_message_bytes()), Ok(delivery));
}

#[test]
fn messages_about_parties_come_back_as_they_were_sent() {
    let chat = RelayRequest::PartyChat { leader_id: 7, packet: vec![1, 2, 3] };
    assert_eq!(RelayRequest::from_message_bytes(&chat.to_message_bytes()), Ok(chat));
    for delivery in [
        RelayDelivery::PartyChat { leader_id: 7, packet: vec![1, 2, 3] },
        RelayDelivery::PartyMemberPresence { player_id: 9, name: Some("Şahin".into()) },
        RelayDelivery::PartyMemberPresence { player_id: 9, name: None },
    ] {
        assert_eq!(RelayDelivery::from_message_bytes(&delivery.to_message_bytes()), Ok(delivery));
    }
}
