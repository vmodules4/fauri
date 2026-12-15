use super::*;

#[test]
fn values_round_trip_little_endian() {
    let mut writer = Writer::default();
    writer.u8(7);
    writer.bool(true);
    writer.u16(0x0102);
    writer.u32(0x0304_0506);
    writer.u64(u64::MAX - 1);
    writer.f32(1.5);
    writer.v3([1.0, -2.0, 3.5]);
    writer.str("hello");
    writer.list(&[10u16, 20, 30], |writer, value| writer.u16(*value));
    assert_eq!(&writer.0[2..4], &[0x02, 0x01]);

    let mut reader = Reader(&writer.0);
    assert_eq!(reader.u8(), Ok(7));
    assert_eq!(reader.bool(), Ok(true));
    assert_eq!(reader.u16(), Ok(0x0102));
    assert_eq!(reader.u32(), Ok(0x0304_0506));
    assert_eq!(reader.u64(), Ok(u64::MAX - 1));
    assert_eq!(reader.f32(), Ok(1.5));
    assert_eq!(reader.v3(), Ok([1.0, -2.0, 3.5]));
    assert_eq!(reader.str().as_deref(), Ok("hello"));
    assert_eq!(reader.list(|reader| reader.u16()), Ok(vec![10, 20, 30]));
    assert!(reader.0.is_empty());
}

#[test]
fn short_or_hostile_input_is_malformed() {
    assert_eq!(Reader(&[1, 2, 3]).u32(), Err(Malformed));
    // A list claiming four billion entries in a few bytes is refused before allocating.
    assert_eq!(Reader(&[0xff, 0xff, 0xff, 0xff, 0]).list(|reader| reader.u8()), Err(Malformed));
    assert_eq!(Reader(&[2, 0, 0, 0, 0xff, 0xfe]).str(), Err(Malformed));
}
