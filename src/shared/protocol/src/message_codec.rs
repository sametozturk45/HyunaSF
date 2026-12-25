//! The binary form of the messages HyunaSF adds between its own programs (game events, the management channel).
//!
//! The packets of the original are fixed structs and use [`crate::wire`]; these messages hold texts and lists of any
//! length and values that may be missing. The form is plain: integers little endian, a text as `u32` byte count and
//! UTF-8, a list as `u32` count and its elements, a missing value as one byte 0 and a present one as 1 and the value, an
//! enum as one byte that names the variant and the fields of it.
//!
//! Both ends are built from this repository, so there is no versioning in the messages; what crosses a border where
//! versions may differ (the management channel) agrees on a version first.

use thiserror::Error;

use crate::wire::WireCodec;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MessageError {
    #[error("the message ends too early")]
    TooShort,
    #[error("{0} bytes are left after the message")]
    TooLong(usize),
    #[error("a text is not valid UTF-8")]
    InvalidText,
    #[error("the message holds an unknown variant ({0})")]
    UnknownVariant(u8),
}

pub trait MessageCodec: Sized {
    fn write(&self, output: &mut Vec<u8>);

    /// Reads one value from the front of `input` and leaves what follows.
    fn read(input: &mut &[u8]) -> Result<Self, MessageError>;

    fn to_message_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        self.write(&mut bytes);
        bytes
    }

    /// Reads a message that takes up all of `bytes`.
    fn from_message_bytes(mut bytes: &[u8]) -> Result<Self, MessageError> {
        let message = Self::read(&mut bytes)?;
        if bytes.is_empty() { Ok(message) } else { Err(MessageError::TooLong(bytes.len())) }
    }
}

/// Takes `count` bytes from the front of `input`.
fn take<'a>(input: &mut &'a [u8], count: usize) -> Result<&'a [u8], MessageError> {
    let (taken, rest) = input.split_at_checked(count).ok_or(MessageError::TooShort)?;
    *input = rest;
    Ok(taken)
}

macro_rules! impl_message_codec_for_integers {
    ($($type:ty),*) => {
        $(impl MessageCodec for $type {
            fn write(&self, output: &mut Vec<u8>) {
                output.extend_from_slice(&self.to_le_bytes());
            }

            fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
                let bytes = take(input, size_of::<$type>())?;
                Ok(<$type>::from_le_bytes(bytes.try_into().expect("the length was asked for")))
            }
        })*
    };
}

impl_message_codec_for_integers!(u8, u16, u32, u64, i16, i32, i64);

impl MessageCodec for bool {
    fn write(&self, output: &mut Vec<u8>) {
        output.push(u8::from(*self));
    }

    fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
        match u8::read(input)? {
            0 => Ok(false),
            1 => Ok(true),
            other => Err(MessageError::UnknownVariant(other)),
        }
    }
}

impl MessageCodec for String {
    fn write(&self, output: &mut Vec<u8>) {
        (self.len() as u32).write(output);
        output.extend_from_slice(self.as_bytes());
    }

    fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
        let length = u32::read(input)? as usize;
        String::from_utf8(take(input, length)?.to_vec()).map_err(|_| MessageError::InvalidText)
    }
}

impl<T: MessageCodec> MessageCodec for Option<T> {
    fn write(&self, output: &mut Vec<u8>) {
        self.is_some().write(output);
        if let Some(value) = self {
            value.write(output);
        }
    }

    fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
        if bool::read(input)? { T::read(input).map(Some) } else { Ok(None) }
    }
}

impl<T: MessageCodec> MessageCodec for Vec<T> {
    fn write(&self, output: &mut Vec<u8>) {
        (self.len() as u32).write(output);
        self.iter().for_each(|element| element.write(output));
    }

    fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
        let count = u32::read(input)?;
        // Nothing is reserved for the count: it comes from the other side and may be a lie.
        (0..count).map(|_| T::read(input)).collect()
    }
}

impl<const LENGTH: usize> MessageCodec for [u8; LENGTH] {
    fn write(&self, output: &mut Vec<u8>) {
        output.extend_from_slice(self);
    }

    fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
        Ok(take(input, LENGTH)?.try_into().expect("the length was asked for"))
    }
}

/// A struct of the original protocol inside a message, in its original form.
#[derive(Debug, Clone, PartialEq)]
pub struct Packed<T>(pub T);

impl<T: WireCodec> MessageCodec for Packed<T> {
    fn write(&self, output: &mut Vec<u8>) {
        self.0.encode(output);
    }

    fn read(input: &mut &[u8]) -> Result<Self, MessageError> {
        T::decode(input).map(Self).map_err(|_| MessageError::TooShort)
    }
}

/// [`MessageCodec`] for a struct: its fields one after the other.
#[macro_export]
macro_rules! message_struct {
    ($type:ty { $($field:ident),* $(,)? }) => {
        impl $crate::message_codec::MessageCodec for $type {
            fn write(&self, output: &mut Vec<u8>) {
                $($crate::message_codec::MessageCodec::write(&self.$field, output);)*
            }

            fn read(input: &mut &[u8]) -> Result<Self, $crate::message_codec::MessageError> {
                Ok(Self { $($field: $crate::message_codec::MessageCodec::read(input)?),* })
            }
        }
    };
}

/// [`MessageCodec`] for an enum: the number of the variant, then its fields. A variant without fields is written with
/// empty braces. The compiler refuses the list when a variant is missing.
#[macro_export]
macro_rules! message_enum {
    ($type:ty { $($number:literal => $variant:ident { $($field:ident),* }),* $(,)? }) => {
        impl $crate::message_codec::MessageCodec for $type {
            fn write(&self, output: &mut Vec<u8>) {
                match self {
                    $(Self::$variant { $($field),* } => {
                        output.push($number);
                        $($crate::message_codec::MessageCodec::write($field, output);)*
                    })*
                }
            }

            fn read(input: &mut &[u8]) -> Result<Self, $crate::message_codec::MessageError> {
                match <u8 as $crate::message_codec::MessageCodec>::read(input)? {
                    $($number => Ok(Self::$variant { $($field: $crate::message_codec::MessageCodec::read(input)?),* }),)*
                    other => Err($crate::message_codec::MessageError::UnknownVariant(other)),
                }
            }
        }
    };
}

#[cfg(test)]
#[path = "../../../../tests/unit/shared/protocol/message_codec.rs"]
mod tests;
