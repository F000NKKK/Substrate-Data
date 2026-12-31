//! The schemas of maps by string keys.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

use crate::binary::{Decoder, Writer};
use crate::frame::{Packer, Unpacker};
use crate::model::borrowed::ValueRef;
use crate::model::value::{Seg, Value};
use crate::schema::{Reader, Schema, Shape, is_metadata_key};

/// `v`'s entries read as `T`s into `put`, annotations skipped only in authored source.
pub(super) fn read_map<T: Schema>(
    v: &ValueRef<'_>,
    cx: &mut Reader<'_>,
    mut put: impl FnMut(String, T),
) -> Option<()> {
    let map = cx.map(v)?;
    let mut ok = true;
    for (k, item) in map.iter() {
        if !cx.wire && is_metadata_key(k) {
            continue;
        }
        match cx.at(Seg::Key(k.to_string()), |cx| T::read(item, cx)) {
            Some(x) => put(k.to_string(), x),
            None => ok = false,
        }
    }
    ok.then_some(())
}

impl<T: Schema> Schema for BTreeMap<String, T> {
    fn shape() -> Shape {
        Shape::Map(T::shape)
    }
    fn read(v: &ValueRef<'_>, cx: &mut Reader<'_>) -> Option<Self> {
        let mut out = BTreeMap::new();
        read_map(v, cx, |k, x| {
            out.insert(k, x);
        })?;
        Some(out)
    }
    fn write(&self) -> Value {
        Value::Map(self.iter().map(|(k, v)| (k.clone(), v.write())).collect())
    }
    fn write_text(&self, w: &mut crate::text::Writer) {
        w.map(self.len());
        for (k, v) in self {
            w.key(k);
            v.write_text(w);
        }
    }
}

impl<T: Schema, S: BuildHasher + Default> Schema for HashMap<String, T, S> {
    fn shape() -> Shape {
        Shape::Map(T::shape)
    }
    fn read(v: &ValueRef<'_>, cx: &mut Reader<'_>) -> Option<Self> {
        let mut out = HashMap::default();
        read_map(v, cx, |k, x| {
            out.insert(k, x);
        })?;
        Some(out)
    }
    fn write(&self) -> Value {
        let mut keys: Vec<&String> = self.keys().collect();
        keys.sort();
        Value::Map(
            keys.into_iter()
                .map(|k| (k.clone(), self[k].write()))
                .collect(),
        )
    }
}

// Borrowing changes only Rust ownership. Delegate every wire operation to
// the actual map Schema, including its canonical ordering and read policy.
macro_rules! borrowed_map_schema {
    ($map:ty; $($bounds:tt)*) => {
        impl<$($bounds)*> Schema for Cow<'_, $map> {
            fn shape() -> Shape {
                <$map>::shape()
            }
            fn read(v: &ValueRef<'_>, cx: &mut Reader<'_>) -> Option<Self> {
                <$map>::read(v, cx).map(Self::Owned)
            }
            fn write(&self) -> Value {
                self.as_ref().write()
            }
            fn write_text(&self, w: &mut crate::text::Writer) {
                self.as_ref().write_text(w);
            }
            fn encode(&self, w: &mut Writer) {
                self.as_ref().encode(w);
            }
            fn decode(d: &mut Decoder<'_>) -> Option<Self> {
                <$map>::decode(d).map(Self::Owned)
            }
            fn pack(&self, p: &mut Packer) {
                self.as_ref().pack(p);
            }
            fn unpack(u: &mut Unpacker<'_>) -> Option<Self> {
                <$map>::unpack(u).map(Self::Owned)
            }
        }
    };
}

borrowed_map_schema!(BTreeMap<String, T>; T: Schema + Clone);
borrowed_map_schema!(HashMap<String, T, S>; T: Schema + Clone, S: BuildHasher + Default + Clone);
