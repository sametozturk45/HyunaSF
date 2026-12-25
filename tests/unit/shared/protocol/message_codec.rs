//! Unit tests of `src/shared/protocol/src/message_codec.rs`; compiled into that module as its `tests` child.

use super::*;
use crate::generated::tables::ItemPos;

#[derive(Debug, PartialEq)]
struct Letter {
    number: u32,
    text: String,
    amounts: Vec<i64>,
    remark: Option<String>,
    place: Packed<ItemPos>,
}

crate::message_struct!(Letter { number, text, amounts, remark, place });

#[derive(Debug, PartialEq)]
enum Order {
    Stop,
    Go { distance: u16, letter: Letter },
}

crate::message_enum!(Order { 1 => Stop {}, 7 => Go { distance, letter } });

fn letter() -> Letter {
    Letter { number: 0x0102_0304, text: "Işık".into(), amounts: vec![-1, i64::MAX], remark: Some(String::new()), place: Packed(ItemPos { window_type: 1, cell: 6 }) }
}

#[test]
fn a_message_comes_back_as_it_was_written() {
    for order in [Order::Stop, Order::Go { distance: 5, letter: letter() }, Order::Go { distance: 0, letter: Letter { remark: None, amounts: vec![], ..letter() } }] {
        assert_eq!(Order::from_message_bytes(&order.to_message_bytes()), Ok(order));
    }
}

#[test]
fn numbers_are_little_endian_and_texts_carry_their_byte_count() {
    assert_eq!(0x0102u16.to_message_bytes(), [2, 1]);
    assert_eq!("ı".to_string().to_message_bytes(), [2, 0, 0, 0, 0xc4, 0xb1]);
    assert_eq!(Order::Stop.to_message_bytes(), [1]);
}

#[test]
fn a_message_that_is_cut_anywhere_is_refused() {
    let bytes = Order::Go { distance: 5, letter: letter() }.to_message_bytes();
    for length in 0..bytes.len() {
        assert_eq!(Order::from_message_bytes(&bytes[..length]), Err(MessageError::TooShort), "cut at {length}");
    }
}

#[test]
fn nonsense_is_refused_instead_of_guessed() {
    assert_eq!(Order::from_message_bytes(&[9]), Err(MessageError::UnknownVariant(9)));
    assert_eq!(Order::from_message_bytes(&[1, 0]), Err(MessageError::TooLong(1)));
    assert_eq!(bool::from_message_bytes(&[2]), Err(MessageError::UnknownVariant(2)));
    assert_eq!(String::from_message_bytes(&[1, 0, 0, 0, 0xff]), Err(MessageError::InvalidText));
    // Counts nobody could hold are no reason to reserve memory.
    assert_eq!(Vec::<u64>::from_message_bytes(&[0xff; 4]), Err(MessageError::TooShort));
    assert_eq!(String::from_message_bytes(&[0xff; 4]), Err(MessageError::TooShort));
}
