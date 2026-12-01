//! Traverse actual serialized model numbers without creating JSON or replacing
//! nonfinite floats with null. Nothing is normalized or written back.
use serde::{
    Serialize,
    ser::{self, Serializer},
};
use std::{
    io,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) fn check(value: &impl Serialize, cancel: &AtomicBool) -> io::Result<()> {
    let result = value.serialize(Check { cancel, depth: 0 });
    super::check(cancel)?;
    result.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

#[derive(Clone, Copy)]
struct Check<'a> {
    cancel: &'a AtomicBool,
    depth: usize,
}
impl Check<'_> {
    fn poll(self) -> Result<(), serde_json::Error> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(ser::Error::custom("take input cancelled"));
        }
        if self.depth > 128 {
            return Err(ser::Error::custom("take model nesting limit"));
        }
        Ok(())
    }
    fn value<T: ?Sized + Serialize>(self, value: &T) -> Result<(), serde_json::Error> {
        self.poll()?;
        value.serialize(Self {
            depth: self.depth + 1,
            ..self
        })
    }
}

macro_rules! scalar {
    ($($method:ident($ty:ty)),* $(,)?) => {$(
        fn $method(self, _: $ty) -> Result<(), Self::Error> { self.poll() }
    )*};
}
impl<'a> Serializer for Check<'a> {
    type Ok = ();
    type Error = serde_json::Error;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;
    scalar!(
        serialize_bool(bool),
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_i128(i128),
        serialize_u8(u8),
        serialize_u16(u16),
        serialize_u32(u32),
        serialize_u64(u64),
        serialize_u128(u128),
        serialize_char(char),
        serialize_str(&str),
        serialize_bytes(&[u8])
    );
    fn serialize_f32(self, v: f32) -> Result<(), Self::Error> {
        self.poll()?;
        if v.is_finite() {
            Ok(())
        } else {
            Err(ser::Error::custom("nonfinite f32 in take project"))
        }
    }
    fn serialize_f64(self, v: f64) -> Result<(), Self::Error> {
        self.poll()?;
        if v.is_finite() {
            Ok(())
        } else {
            Err(ser::Error::custom("nonfinite f64 in take project"))
        }
    }
    fn serialize_none(self) -> Result<(), Self::Error> {
        self.poll()
    }
    fn serialize_some<T: ?Sized + Serialize>(self, v: &T) -> Result<(), Self::Error> {
        self.value(v)
    }
    fn serialize_unit(self) -> Result<(), Self::Error> {
        self.poll()
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), Self::Error> {
        self.poll()
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<(), Self::Error> {
        self.poll()
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        v: &T,
    ) -> Result<(), Self::Error> {
        self.value(v)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        v: &T,
    ) -> Result<(), Self::Error> {
        self.value(v)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self, Self::Error> {
        self.poll()?;
        Ok(self)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self, Self::Error> {
        self.poll()?;
        Ok(self)
    }
    fn serialize_tuple_struct(self, _: &'static str, _: usize) -> Result<Self, Self::Error> {
        self.poll()?;
        Ok(self)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, Self::Error> {
        self.poll()?;
        Ok(self)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self, Self::Error> {
        self.poll()?;
        Ok(self)
    }
    fn serialize_struct(self, _: &'static str, _: usize) -> Result<Self, Self::Error> {
        self.poll()?;
        Ok(self)
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self, Self::Error> {
        self.poll()?;
        Ok(self)
    }
}

macro_rules! sequence {
    ($trait:ident, $method:ident) => {
        impl ser::$trait for Check<'_> {
            type Ok = ();
            type Error = serde_json::Error;
            fn $method<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
                self.value(value)
            }
            fn end(self) -> Result<(), Self::Error> {
                self.poll()
            }
        }
    };
}
sequence!(SerializeSeq, serialize_element);
sequence!(SerializeTuple, serialize_element);
sequence!(SerializeTupleStruct, serialize_field);
sequence!(SerializeTupleVariant, serialize_field);
impl ser::SerializeMap for Check<'_> {
    type Ok = ();
    type Error = serde_json::Error;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), Self::Error> {
        self.value(v)
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, v: &T) -> Result<(), Self::Error> {
        self.value(v)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.poll()
    }
}
macro_rules! structure {
    ($trait:ident) => {
        impl ser::$trait for Check<'_> {
            type Ok = ();
            type Error = serde_json::Error;
            fn serialize_field<T: ?Sized + Serialize>(
                &mut self,
                _: &'static str,
                value: &T,
            ) -> Result<(), Self::Error> {
                self.value(value)
            }
            fn end(self) -> Result<(), Self::Error> {
                self.poll()
            }
        }
    };
}
structure!(SerializeStruct);
structure!(SerializeStructVariant);
