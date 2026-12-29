//! Borrowed and owned slice storage has the same list wire contract as Vec.

use std::borrow::Cow;
use std::fmt::Debug;

use substrate_data::frame::{read_frame, to_frame};
use substrate_data::{
    Schema, ShapeDoc, Value, from_text, read_bytes, read_value, to_bytes, to_text,
};

fn assert_wire<T: Schema + Clone + Debug + PartialEq>(owned: Vec<T>) {
    let borrowed = Cow::Borrowed(owned.as_slice());
    let binary = to_bytes(&borrowed);
    let frame = to_frame(&borrowed);
    let text = to_text(&borrowed);
    let value = borrowed.write();
    assert_eq!(
        ShapeDoc::of(&Cow::<[T]>::shape()).write(),
        ShapeDoc::of(&Vec::<T>::shape()).write()
    );
    assert_eq!(binary, to_bytes(&owned));
    assert_eq!(frame, to_frame(&owned));
    assert_eq!(text, to_text(&owned));
    assert_eq!(value, owned.write());
    let restored = [
        read_bytes::<Cow<'_, [T]>>(&binary).expect("binary list"),
        read_frame::<Cow<'_, [T]>>(&frame).expect("framed list"),
        from_text::<Cow<'_, [T]>>(&text).expect("text list").value,
        read_value::<Cow<'_, [T]>>(&value).expect("value list"),
    ];
    for list in restored {
        assert_eq!(to_bytes(&list), binary);
        assert_eq!(to_frame(&list), frame);
        assert_eq!(to_text(&list), text);
        assert_eq!(list.write(), value);
        assert_owned(list, &owned);
    }
    assert_eq!(read_bytes::<Vec<T>>(&binary).expect("Vec binary"), owned);
    assert_eq!(read_frame::<Vec<T>>(&frame).expect("Vec frame"), owned);
    let owned_cow: Cow<'_, [T]> = Cow::Owned(owned);
    assert_eq!(to_bytes(&owned_cow), binary);
}

fn assert_owned<T: Clone + Debug + PartialEq>(list: Cow<'_, [T]>, expected: &[T]) {
    assert!(matches!(list, Cow::Owned(items) if items.as_slice() == expected));
}

#[derive(Debug, PartialEq, Schema)]
struct Document {
    title: String,
    sequence: u64,
}

impl Clone for Document {
    #[expect(
        clippy::panic,
        reason = "test sentinel: serializing a borrowed record must not clone it"
    )]
    fn clone(&self) -> Self {
        panic!("a borrowed slice must not clone any document")
    }
}

#[test]
fn borrowed_lists_keep_every_form_and_never_clone_records() {
    assert_wire(Vec::<u16>::new());
    assert_wire(vec![0u8, 1, u8::MAX]);
    assert_wire(vec![i16::MIN, 0, i16::MAX]);
    assert_wire(vec![0u64, 1 << 63, u64::MAX]);
    assert_wire(vec![false, true]);
    assert_wire(vec![-0.0f32, 1.5, f32::MAX]);
    assert_wire(vec![0.0f64, -42.125, f64::MIN]);
    assert_wire(vec![String::from("@file:literal"), String::from("a\0b 🌍")]);
    assert_wire(vec![None, Some(vec![0u32, u32::MAX]), Some(Vec::new())]);
    assert_wire(vec![
        vec![Document {
            title: "@file:literal 🌍".into(),
            sequence: u64::MAX,
        }],
        Vec::new(),
    ]);
}

#[test]
fn borrowed_list_float_bits_are_preserved_by_the_binary_and_frame() {
    let values = [
        f64::from_bits(0x8000_0000_0000_0000),
        f64::from_bits(0x7ff8_0000_0000_0042),
        f64::NEG_INFINITY,
    ];
    let borrowed = Cow::Borrowed(values.as_slice());
    // The existing text format cannot round-trip non-finite floats. Borrowed
    // storage must preserve that exact Vec contract, not invent new semantics.
    let text = to_text(&borrowed);
    assert_eq!(text, to_text(&values.to_vec()));
    assert!(from_text::<Cow<'_, [f64]>>(&text).is_err());
    assert!(from_text::<Vec<f64>>(&text).is_err());
    for restored in [
        read_bytes::<Cow<'_, [f64]>>(&to_bytes(&borrowed)).expect("valid borrowed list wire data"),
        read_frame::<Cow<'_, [f64]>>(&to_frame(&borrowed)).expect("valid borrowed list wire data"),
    ] {
        assert!(matches!(restored, Cow::Owned(_)));
        assert_eq!(
            restored.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
            values.map(f64::to_bits)
        );
    }
}

#[test]
fn decoding_slice_storage_owns_data_and_rejects_wrong_values() {
    let restored = {
        let values = vec![String::from("@file:literal 🌍")];
        let borrowed = Cow::Borrowed(values.as_slice());
        read_bytes::<Cow<'_, [String]>>(&to_bytes(&borrowed))
            .expect("valid borrowed list wire data")
    };
    assert!(matches!(restored, Cow::Owned(ref items) if items == &["@file:literal 🌍"]));
    for value in [
        Value::Int(1),
        Value::List(vec![Value::Int(65536)]),
        Value::List(vec![Value::from("not a number")]),
    ] {
        assert!(read_value::<Cow<'_, [u16]>>(&value).is_err());
    }
    let binary = to_bytes(&vec![1u16, 2u16]);
    let frame = to_frame(&vec![1u16, 2u16]);
    for cut in 0..binary.len() {
        assert!(read_bytes::<Cow<'_, [u16]>>(&binary[..cut]).is_err());
    }
    for cut in 0..frame.len() {
        assert!(read_frame::<Cow<'_, [u16]>>(&frame[..cut]).is_none());
    }
}
