use chrono::{DateTime, Utc};
use serde::{
    de::{value::StrDeserializer, DeserializeSeed, Deserializer, Error, MapAccess, Visitor},
    forward_to_deserialize_any, Deserialize,
};
use std::{borrow::Cow, fmt, marker::PhantomData};

/// Deserialize an entry of the Logs and Telemetry APIs: an object with the time of the entry,
/// next to the `type` and `record` fields of the record `R`.
///
/// This is equivalent to a struct with `time` and a `#[serde(flatten)]` record. The difference is that
/// `flatten` stores the fields of the record in an intermediate representation before deserializing them.
pub(crate) fn deserialize<'de, D, R>(deserializer: D) -> Result<(DateTime<Utc>, R), D::Error>
where
    D: Deserializer<'de>,
    R: Deserialize<'de>,
{
    deserializer.deserialize_map(EntryVisitor(PhantomData))
}

struct EntryVisitor<R>(PhantomData<R>);

impl<'de, R: Deserialize<'de>> Visitor<'de> for EntryVisitor<R> {
    type Value = (DateTime<Utc>, R);

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object with a time and a record")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
        let mut time = None;
        let record = R::deserialize(RecordFields { map, time: &mut time })?;
        let time = time.ok_or_else(|| A::Error::missing_field("time"))?;
        Ok((time, record))
    }
}

/// The fields of an entry, except for `time` that is set aside when it is found.
struct RecordFields<'a, A> {
    map: A,
    time: &'a mut Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
#[serde(transparent)]
struct Key<'a>(#[serde(borrow)] Cow<'a, str>);

impl<'de, A: MapAccess<'de>> MapAccess<'de> for RecordFields<'_, A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(&mut self, seed: K) -> Result<Option<K::Value>, Self::Error> {
        while let Some(Key(key)) = self.map.next_key()? {
            if key != "time" {
                return seed.deserialize(StrDeserializer::new(&key)).map(Some);
            }
            if self.time.is_some() {
                return Err(A::Error::duplicate_field("time"));
            }
            *self.time = Some(self.map.next_value()?);
        }
        Ok(None)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Self::Error> {
        self.map.next_value_seed(seed)
    }
}

impl<'de, A: MapAccess<'de>> Deserializer<'de> for RecordFields<'_, A> {
    type Error = A::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_map(self)
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit
        unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

#[cfg(test)]
mod tests {
    use crate::{LambdaLog, LambdaLogRecord, LambdaTelemetry, LambdaTelemetryRecord};

    #[test]
    fn deserialize_fields_in_any_order() {
        for data in [
            r#"{"time": "2020-08-20T12:31:32Z", "type": "function", "record": "a"}"#,
            r#"{"record": "a", "type": "function", "time": "2020-08-20T12:31:32Z"}"#,
            r#"{"type": "function", "other": {"time": 1}, "time": "2020-08-20T12:31:32Z", "record": "a"}"#,
        ] {
            let log: LambdaLog = serde_json::from_str(data).unwrap();
            assert_eq!(log.time.timestamp(), 1597926692);
            assert_eq!(log.record, LambdaLogRecord::Function("a".into()));

            // keys can't be borrowed from a reader or from a value
            assert_eq!(log, serde_json::from_reader(data.as_bytes()).unwrap());
            assert_eq!(
                log,
                serde_json::from_value(serde_json::from_str(data).unwrap()).unwrap()
            );

            let telemetry: LambdaTelemetry = serde_json::from_str(data).unwrap();
            assert_eq!(telemetry.time, log.time);
            assert_eq!(telemetry.record, LambdaTelemetryRecord::Function("a".into()));
        }
    }

    #[test]
    fn reject_invalid_entries() {
        for (data, message) in [
            (r#"{"type": "function", "record": "a"}"#, "missing field `time`"),
            (
                r#"{"time": "2020-08-20T12:31:32Z", "time": "2020-08-20T12:31:32Z", "type": "function", "record": "a"}"#,
                "duplicate field `time`",
            ),
            (
                r#"{"time": "2020-08-20T12:31:32Z", "record": "a"}"#,
                "missing field `type`",
            ),
        ] {
            let err = serde_json::from_str::<LambdaLog>(data).unwrap_err().to_string();
            assert!(err.contains(message), "{err}");
        }
    }
}
