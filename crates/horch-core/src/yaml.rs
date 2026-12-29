use std::fmt;

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_saphyr::{ser_options, SerializerOptions, SingleQuoted, Tagged};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Null,
    Bool(bool),
    Integer(i128),
    Float(Float),
    String(String),
    Sequence(Vec<Value>),
    Mapping(Mapping),
    Tagged(String, Box<Value>),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mapping(Vec<(Value, Value)>);

#[derive(Debug, Clone, Copy)]
pub struct Float(f64);

impl PartialEq for Float {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for Float {}

pub fn to_string(value: &impl Serialize) -> Result<String, serde_saphyr::SerializeError> {
    serde_saphyr::to_string_with_options(value, writer_options())
}

fn writer_options() -> SerializerOptions {
    ser_options! {
        yaml_12: true,
        no_lang_directive: true,
        min_fold_chars: usize::MAX,
        folded_wrap_chars: usize::MAX,
    }
}

fn takes_single_quotes(text: &str) -> bool {
    let is_quoted = serde_saphyr::to_string_with_options(&text, writer_options())
        .is_ok_and(|written| written.starts_with('"'));
    is_quoted && serde_saphyr::to_string(&SingleQuoted(text)).is_ok()
}

impl Mapping {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key: Value, value: Value) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some((_, old)) => *old = value,
            None => self.0.push((key, value)),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0
            .iter()
            .find(|(k, _)| k.as_str() == Some(key))
            .map(|(_, value)| value)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&Value) -> bool) {
        self.0.retain(|(key, _)| keep(key));
    }

    pub fn iter(&self) -> impl Iterator<Item = &(Value, Value)> {
        self.0.iter()
    }
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::String(text.to_owned())
    }
}

impl From<u64> for Value {
    fn from(number: u64) -> Self {
        Value::Integer(number.into())
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Value::Null => serializer.serialize_unit(),
            Value::Bool(value) => serializer.serialize_bool(*value),
            Value::Integer(value) => serializer.serialize_i128(*value),
            Value::Float(value) => serializer.serialize_f64(value.0),
            Value::String(value) if takes_single_quotes(value) => {
                SingleQuoted(value).serialize(serializer)
            }
            Value::String(value) => serializer.serialize_str(value),
            Value::Sequence(items) => items.serialize(serializer),
            Value::Mapping(mapping) => mapping.serialize(serializer),
            Value::Tagged(tag, value) => Tagged(value, Some(tag.clone())).serialize(serializer),
        }
    }
}

impl Serialize for Mapping {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let Tagged(Untagged(value), tag) = Tagged::deserialize(deserializer)?;
        Ok(match tag {
            Some(tag) => Value::Tagged(tag, Box::new(value)),
            None => value,
        })
    }
}

impl<'de> Deserialize<'de> for Mapping {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MappingVisitor)
    }
}

struct Untagged(Value);

impl<'de> Deserialize<'de> for Untagged {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ValueVisitor).map(Untagged)
    }
}

struct ValueVisitor;

impl<'de> Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any YAML value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(Value::Integer(value.into()))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(Value::Integer(value.into()))
    }

    fn visit_i128<E>(self, value: i128) -> Result<Value, E> {
        Ok(Value::Integer(value))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(Value::Float(Float(value)))
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut sequence = Vec::new();
        while let Some(item) = items.next_element()? {
            sequence.push(item);
        }
        Ok(Value::Sequence(sequence))
    }

    fn visit_map<A: MapAccess<'de>>(self, entries: A) -> Result<Value, A::Error> {
        MappingVisitor.visit_map(entries).map(Value::Mapping)
    }
}

struct MappingVisitor;

impl<'de> Visitor<'de> for MappingVisitor {
    type Value = Mapping;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a YAML mapping")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Mapping, A::Error> {
        let mut mapping = Mapping::new();
        while let Some((key, value)) = entries.next_entry::<Value, Value>()? {
            if mapping.0.iter().any(|(k, _)| *k == key) {
                return Err(de::Error::custom("a key appears 2 times in 1 mapping"));
            }
            mapping.0.push((key, value));
        }
        Ok(mapping)
    }
}

#[cfg(test)]
mod tests {
    use horch_marketplace::yaml::from_str;

    use super::*;

    #[test]
    fn a_written_mapping_reads_back_equal_and_in_order() {
        let text = concat!(
            "zeta: 1\nalpha: [a, 'yes', '010', '1', ~, true]\nmid: {b: {}, a: []}\n",
            "1: number\nbig: 18446744073709551615\nlow: -5\nhalf: 0.5\nwhole: 1.0\n",
            "end: .inf\nnone: .nan\nold: 010\nflag: 'true'\nnil: 'null'\nempty: ''\n",
            "date: 2026-12-29\ntime: '12:30'\nsame: yes\nlines: |\n  a: b\n   c\n\n  d\n",
            "folded: >-\n  x\n  y\nspace: ' a '\ntab: \"a\\tb\"\nhash: 'a #b'\ncolon: 'a: b'\n",
            "star: '*x'\ndash: '- a'\nkind: !custom {a: !other 5}\nquote: \"it's \\\"q\\\"\"\n",
            "'null': key\n'1': text key\n'<<': merge\nlong: ",
            "a text of more than one hundred and twenty characters that a writer could fold ",
            "over 2 or more lines when it is allowed to do so\n",
        );
        let first: Mapping = from_str(text).unwrap();
        let written = to_string(&first).unwrap();
        let second: Mapping = from_str(&written).unwrap();
        assert_eq!(second, first, "{written}");
        assert!(written.starts_with("zeta: 1\nalpha:\n- a\n"), "{written}");
    }

    #[test]
    fn a_key_that_appears_2_times_is_refused() {
        assert!(from_str::<Mapping>("a: 1\na: 2\n").is_err());
        assert!(from_str::<Mapping>("x: {a: 1, a: 2}\n").is_err());
    }
}
