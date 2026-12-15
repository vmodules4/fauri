//! A number of the effect table: one value, or a `(low, high)` pair a random value is drawn from.

use std::fmt;

use serde::{
    Deserialize, Deserializer,
    de::{Error, SeqAccess, Visitor},
};

/// Written as `0.5` or `(0.3, 0.7)` in the table.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range(pub f32, pub f32);

impl Range {
    pub const ZERO: Self = Self(0.0, 0.0);
    pub const ONE: Self = Self(1.0, 1.0);
}

impl<'de> Deserialize<'de> for Range {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NumberOrPair;

        impl<'de> Visitor<'de> for NumberOrPair {
            type Value = Range;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a number or a (low, high) pair")
            }

            fn visit_f32<E: Error>(self, value: f32) -> Result<Range, E> {
                Ok(Range(value, value))
            }

            fn visit_f64<E: Error>(self, value: f64) -> Result<Range, E> {
                Ok(Range(value as f32, value as f32))
            }

            fn visit_i64<E: Error>(self, value: i64) -> Result<Range, E> {
                Ok(Range(value as f32, value as f32))
            }

            fn visit_u64<E: Error>(self, value: u64) -> Result<Range, E> {
                Ok(Range(value as f32, value as f32))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Range, A::Error> {
                let low: f32 = seq.next_element()?.ok_or_else(|| Error::invalid_length(0, &self))?;
                let high: f32 = seq.next_element()?.ok_or_else(|| Error::invalid_length(1, &self))?;
                Ok(Range(low, high))
            }
        }

        // The table format is self-describing: the value itself says which form it is.
        deserializer.deserialize_any(NumberOrPair)
    }
}
