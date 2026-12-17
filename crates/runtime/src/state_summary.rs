//! The developer console's `state ""` line: a summary of the state's root read from its serialization one level
//! deep, so no field value is ever serialized and keys stop being written once the line is full. An object root
//! lists its keys in the order the state serializes them, an array root counts its items, and a scalar prints as
//! its JSON.

use serde::ser::{self, Serialize, Serializer};
use std::fmt::Display;

/// `state`'s root summary, at most about `cap` characters of keys.
pub(crate) fn summarize<T: Serialize + ?Sized>(state: &T, cap: usize) -> String {
    state
        .serialize(Root { cap })
        .unwrap_or_else(|e| format!("state error: {e}"))
}

#[derive(Debug)]
pub(crate) struct Error(String);

impl Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl ser::Error for Error {
    fn custom<M: Display>(msg: M) -> Error {
        Error(msg.to_string())
    }
}

/// A scalar's JSON text, as `serde_json` writes it.
fn json<T: Serialize + ?Sized>(value: &T) -> Result<String, Error> {
    serde_json::to_string(value).map_err(|e| Error(e.to_string()))
}

#[derive(Clone, Copy)]
struct Root {
    cap: usize,
}

/// Counts an array root's items without serializing them.
struct Items(usize);

impl Items {
    fn finish(self) -> Result<String, Error> {
        let noun = if self.0 == 1 { "item" } else { "items" };
        Ok(format!("array ({} {noun})", self.0))
    }
}

/// Counts an object root's keys and writes them, quoted, until the line is past `cap` characters.
struct Keys {
    count: usize,
    line: String,
    chars: usize,
    cap: usize,
}

impl Keys {
    fn new(cap: usize) -> Keys {
        let line = String::new();
        Keys {
            count: 0,
            line,
            chars: 0,
            cap,
        }
    }

    fn key(&mut self, quoted: impl FnOnce() -> Result<String, Error>) -> Result<(), Error> {
        self.count += 1;
        if self.chars <= self.cap {
            let quoted = quoted()?;
            let sep = if self.count > 1 { ", " } else { "" };
            self.chars += sep.len() + quoted.chars().count();
            self.line.push_str(sep);
            self.line.push_str(&quoted);
        }
        Ok(())
    }

    fn finish(self) -> Result<String, Error> {
        let noun = if self.count == 1 { "key" } else { "keys" };
        if self.count == 0 {
            return Ok("object (0 keys)".into());
        }
        Ok(format!("object ({} {noun}): {}", self.count, self.line))
    }
}

/// A map key as JSON writes it: a string as itself, anything else (a number, a bool) as its text, quoted.
fn quoted_key<K: Serialize + ?Sized>(key: &K) -> Result<String, Error> {
    match serde_json::to_value(key).map_err(|e| Error(e.to_string()))? {
        serde_json::Value::String(s) => json(&s),
        other => json(&other.to_string()),
    }
}

/// An enum variant with data is an object of one key, its name.
fn variant(name: &str, cap: usize) -> Result<String, Error> {
    let mut keys = Keys::new(cap);
    keys.key(|| json(name))?;
    keys.finish()
}

impl Serializer for Root {
    type Ok = String;
    type Error = Error;
    type SerializeSeq = Items;
    type SerializeTuple = Items;
    type SerializeTupleStruct = Items;
    type SerializeTupleVariant = Done;
    type SerializeMap = Keys;
    type SerializeStruct = Keys;
    type SerializeStructVariant = Done;

    fn serialize_bool(self, v: bool) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_i8(self, v: i8) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_i16(self, v: i16) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_i32(self, v: i32) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_i64(self, v: i64) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_u8(self, v: u8) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_u16(self, v: u16) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_u32(self, v: u32) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_u64(self, v: u64) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_f32(self, v: f32) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_f64(self, v: f64) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_char(self, v: char) -> Result<String, Error> {
        json(&v)
    }
    fn serialize_str(self, v: &str) -> Result<String, Error> {
        json(v)
    }
    fn serialize_bytes(self, v: &[u8]) -> Result<String, Error> {
        Items(v.len()).finish()
    }
    fn serialize_none(self) -> Result<String, Error> {
        Ok("null".into())
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<String, Error> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<String, Error> {
        Ok("null".into())
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<String, Error> {
        Ok("null".into())
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _index: u32,
        name: &'static str,
    ) -> Result<String, Error> {
        json(name)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<String, Error> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _name: &'static str,
        _index: u32,
        name: &'static str,
        _value: &T,
    ) -> Result<String, Error> {
        variant(name, self.cap)
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Items, Error> {
        Ok(Items(0))
    }
    fn serialize_tuple(self, _len: usize) -> Result<Items, Error> {
        Ok(Items(0))
    }
    fn serialize_tuple_struct(self, _name: &'static str, _len: usize) -> Result<Items, Error> {
        Ok(Items(0))
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _index: u32,
        name: &'static str,
        _len: usize,
    ) -> Result<Done, Error> {
        variant(name, self.cap).map(Done)
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Keys, Error> {
        Ok(Keys::new(self.cap))
    }
    fn serialize_struct(self, _name: &'static str, _len: usize) -> Result<Keys, Error> {
        Ok(Keys::new(self.cap))
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _index: u32,
        name: &'static str,
        _len: usize,
    ) -> Result<Done, Error> {
        variant(name, self.cap).map(Done)
    }
}

impl ser::SerializeSeq for Items {
    type Ok = String;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, _value: &T) -> Result<(), Error> {
        self.0 += 1;
        Ok(())
    }
    fn end(self) -> Result<String, Error> {
        self.finish()
    }
}

impl ser::SerializeTuple for Items {
    type Ok = String;
    type Error = Error;
    fn serialize_element<T: Serialize + ?Sized>(&mut self, _value: &T) -> Result<(), Error> {
        self.0 += 1;
        Ok(())
    }
    fn end(self) -> Result<String, Error> {
        self.finish()
    }
}

impl ser::SerializeTupleStruct for Items {
    type Ok = String;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, _value: &T) -> Result<(), Error> {
        self.0 += 1;
        Ok(())
    }
    fn end(self) -> Result<String, Error> {
        self.finish()
    }
}

impl ser::SerializeMap for Keys {
    type Ok = String;
    type Error = Error;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), Error> {
        self.key(|| quoted_key(key))
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, _value: &T) -> Result<(), Error> {
        Ok(())
    }
    fn end(self) -> Result<String, Error> {
        self.finish()
    }
}

impl ser::SerializeStruct for Keys {
    type Ok = String;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        key: &'static str,
        _value: &T,
    ) -> Result<(), Error> {
        self.key(|| json(key))
    }
    fn skip_field(&mut self, _key: &'static str) -> Result<(), Error> {
        Ok(())
    }
    fn end(self) -> Result<String, Error> {
        self.finish()
    }
}

/// An enum variant with data, already summarized as an object of one key; its fields are never serialized.
struct Done(String);

impl ser::SerializeTupleVariant for Done {
    type Ok = String;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(&mut self, _value: &T) -> Result<(), Error> {
        Ok(())
    }
    fn end(self) -> Result<String, Error> {
        Ok(self.0)
    }
}

impl ser::SerializeStructVariant for Done {
    type Ok = String;
    type Error = Error;
    fn serialize_field<T: Serialize + ?Sized>(
        &mut self,
        _key: &'static str,
        _value: &T,
    ) -> Result<(), Error> {
        Ok(())
    }
    fn end(self) -> Result<String, Error> {
        Ok(self.0)
    }
}
