//! Borrowed map storage has the same wire contract as the owning map.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fmt::Debug;

use substrate_data::frame::{read_frame, to_frame};
use substrate_data::{
    Schema, ShapeDoc, Value, from_text, read_bytes, read_value, to_bytes, to_text,
};

fn assert_same_wire(expected: &impl Schema, actual: &impl Schema) {
    assert_eq!(to_bytes(actual), to_bytes(expected));
    assert_eq!(to_frame(actual), to_frame(expected));
    assert_eq!(to_text(actual), to_text(expected));
    assert_eq!(actual.write(), expected.write());
}

fn assert_wire<M: Schema + Clone + Debug + PartialEq>(map: M)
where
    for<'a> Cow<'a, M>: Schema,
{
    let borrowed = Cow::Borrowed(&map);
    assert_eq!(
        ShapeDoc::of(&Cow::<M>::shape()).write(),
        ShapeDoc::of(&M::shape()).write()
    );
    assert_same_wire(&map, &borrowed);
    let binary = to_bytes(&borrowed);
    let frame = to_frame(&borrowed);
    let text = to_text(&borrowed);
    let value = borrowed.write();
    for restored in [
        read_bytes::<Cow<'_, M>>(&binary).expect("binary map"),
        read_frame::<Cow<'_, M>>(&frame).expect("framed map"),
        from_text::<Cow<'_, M>>(&text).expect("text map").value,
        read_value::<Cow<'_, M>>(&value).expect("value map"),
    ] {
        assert!(matches!(&restored, Cow::Owned(items) if items == &map));
        assert_same_wire(&map, &restored);
    }
    assert_eq!(read_bytes::<M>(&binary).expect("owned binary map"), map);
    assert_eq!(read_frame::<M>(&frame).expect("owned framed map"), map);
    assert_eq!(to_bytes(&Cow::<M>::Owned(map)), binary);
}

#[derive(Debug, PartialEq, Schema)]
struct Document {
    title: String,
    sequence: u64,
}

impl Clone for Document {
    #[expect(clippy::panic, reason = "serialization must not clone the document")]
    fn clone(&self) -> Self {
        panic!("borrowed map must not clone its values")
    }
}

fn documents() -> [(String, Document); 2] {
    [
        (
            "ёж".into(),
            Document {
                title: "@file:literal 🌍".into(),
                sequence: u64::MAX,
            },
        ),
        (
            "a".into(),
            Document {
                title: "empty".into(),
                sequence: 0,
            },
        ),
    ]
}

#[test]
fn borrowed_maps_keep_all_wire_forms_without_cloning_values() {
    assert_wire(BTreeMap::<String, u16>::new());
    assert_wire(HashMap::<String, u16>::new());
    assert_wire(BTreeMap::from(documents()));
    assert_wire(HashMap::from(documents()));
    let values = || {
        [
            (String::new(), None),
            ("日本".to_owned(), Some(vec![0u64, u64::MAX])),
        ]
    };
    assert_wire(BTreeMap::from(values()));
    assert_wire(HashMap::from(values()));
}

#[derive(Schema)]
struct Envelope<T: Schema> {
    entries: T,
}

#[test]
fn maps_can_be_borrowed_in_generic_record_fields() {
    let owned = Envelope {
        entries: HashMap::from(documents()),
    };
    let borrowed = Envelope {
        entries: Cow::Borrowed(&owned.entries),
    };
    assert_eq!(to_bytes(&owned), to_bytes(&borrowed));
    assert_eq!(to_frame(&owned), to_frame(&borrowed));
    assert_eq!(to_text(&owned), to_text(&borrowed));
    assert_eq!(owned.write(), borrowed.write());
    let restored = read_frame::<Envelope<Cow<'_, HashMap<String, Document>>>>(&to_frame(&borrowed))
        .expect("record map");
    assert!(matches!(restored.entries, Cow::Owned(entries) if entries == owned.entries));
}

#[test]
fn borrowed_decode_owns_map_and_matches_existing_error_policy() {
    let decoded = {
        let map = HashMap::from([("key".to_owned(), "@literal".to_owned())]);
        read_bytes::<Cow<'_, HashMap<String, String>>>(&to_bytes(&Cow::Borrowed(&map)))
            .expect("owned map")
    };
    assert!(matches!(decoded, Cow::Owned(map) if map["key"] == "@literal"));

    for value in [
        Value::Int(1),
        Value::Map([("key", Value::Int(65536))].into_iter().collect()),
    ] {
        assert!(read_value::<Cow<'_, HashMap<String, u16>>>(&value).is_err());
        assert!(read_value::<Cow<'_, BTreeMap<String, u16>>>(&value).is_err());
    }
    let map = BTreeMap::from([("x".to_owned(), 42u16)]);
    let binary = to_bytes(&map);
    let frame = to_frame(&map);
    for cut in 0..binary.len() {
        assert!(read_bytes::<Cow<'_, HashMap<String, u16>>>(&binary[..cut]).is_err());
    }
    for cut in 0..frame.len() {
        assert!(read_frame::<Cow<'_, BTreeMap<String, u16>>>(&frame[..cut]).is_none());
    }
}

#[test]
fn borrow_preserves_canonical_keys() {
    let ordered = BTreeMap::from([
        ("z".to_owned(), 3u16),
        ("a".to_owned(), 1u16),
        ("é".to_owned(), 2u16),
    ]);
    let mut hashed =
        HashMap::<_, _, std::hash::BuildHasherDefault<std::hash::DefaultHasher>>::default();
    for (key, value) in ordered.iter().rev() {
        hashed.insert(key.clone(), *value);
    }
    let left = Cow::Borrowed(&ordered);
    let right = Cow::Borrowed(&hashed);
    assert_eq!(to_bytes(&left), to_bytes(&right));
    assert_eq!(to_frame(&left), to_frame(&right));
    assert_eq!(to_text(&left), to_text(&right));
    assert_eq!(left.write(), right.write());
}

#[test]
fn runtime_map_keys_are_not_source_annotations() {
    let source = BTreeMap::from([
        ("comment".to_owned(), 9u16),
        ("_private".to_owned(), 2u16),
        ("$note".to_owned(), 4u16),
        ("actual".to_owned(), 6u16),
    ]);
    let authored = from_text::<BTreeMap<String, u16>>(&to_text(&source))
        .expect("authored metadata policy")
        .value;
    assert_eq!(authored, BTreeMap::from([("actual".to_owned(), 6u16)]));
    // The text policy is not a wire policy: these are ordinary dictionary
    // keys in an encoded runtime message.
    let bytes = to_bytes(&Cow::Borrowed(&source));
    let frame = to_frame(&Cow::Borrowed(&source));
    let hashed: HashMap<_, _> = source.iter().map(|(k, v)| (k.clone(), *v)).collect();
    assert_eq!(to_bytes(&hashed), bytes);
    assert_eq!(to_frame(&hashed), frame);
    assert_eq!(read_bytes::<HashMap<String, u16>>(&bytes).unwrap(), hashed);
    assert_eq!(read_frame::<HashMap<String, u16>>(&frame).unwrap(), hashed);
    assert_eq!(read_bytes::<BTreeMap<String, u16>>(&bytes).unwrap(), source);
    assert_eq!(read_frame::<BTreeMap<String, u16>>(&frame).unwrap(), source);
    assert!(
        matches!(read_bytes::<Cow<'_, BTreeMap<String, u16>>>(&bytes), Ok(Cow::Owned(map)) if map == source)
    );
    assert!(
        matches!(read_frame::<Cow<'_, BTreeMap<String, u16>>>(&frame), Some(Cow::Owned(map)) if map == source)
    );
}

#[test]
fn runtime_keys_survive_nested_map_records() {
    type Payload<'a> = Envelope<Cow<'a, HashMap<String, Option<Vec<u64>>>>>;
    let map = HashMap::from([
        ("_owner".to_owned(), Some(vec![u64::MAX])),
        ("$hint".to_owned(), None),
        ("comment".to_owned(), Some(vec![])),
        (String::new(), Some(vec![0])),
    ]);
    let borrowed = Envelope {
        entries: Cow::Borrowed(&map),
    };
    let binary = read_bytes::<Payload<'_>>(&to_bytes(&borrowed)).expect("binary record");
    let packed = read_frame::<Payload<'_>>(&to_frame(&borrowed)).expect("packed record");
    assert!(matches!(binary.entries, Cow::Owned(entries) if entries == map));
    assert!(matches!(packed.entries, Cow::Owned(entries) if entries == map));
}

#[test]
fn invalid_runtime_values_cannot_hide_behind_annotation_names() {
    for key in ["comment", "_private", "$note"] {
        let value = Value::Map(
            [(key, Value::Str("not a number".into()))]
                .into_iter()
                .collect(),
        );
        assert!(
            read_value::<BTreeMap<String, u16>>(&value)
                .unwrap()
                .is_empty()
        );
        assert!(read_bytes::<HashMap<String, u16>>(&to_bytes(&value)).is_err());
        assert!(read_frame::<BTreeMap<String, u16>>(&to_frame(&value)).is_none());
    }
}
