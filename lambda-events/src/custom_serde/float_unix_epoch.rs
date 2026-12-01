use serde::{de, ser};
use std::fmt;

use super::floor_millis;
use jiff::Timestamp;

fn serde_from<E, V>(me: Result<Timestamp, jiff::Error>, ts: &V) -> Result<Timestamp, E>
where
    E: de::Error,
    V: fmt::Display,
{
    me.map_err(|_| E::custom(format!("value is not a legal timestamp: {ts}")))
}

struct SecondsFloatTimestampVisitor;

/// Serialize a UTC datetime into an float number of seconds since the epoch
pub fn serialize<S>(dt: &Timestamp, serializer: S) -> Result<S::Ok, S::Error>
where
    S: ser::Serializer,
{
    serializer.serialize_i64(floor_millis(dt) / 1000)
}

/// Deserialize a `Timestamp` from a float seconds timestamp
pub fn deserialize<'de, D>(d: D) -> Result<Timestamp, D::Error>
where
    D: de::Deserializer<'de>,
{
    d.deserialize_f64(SecondsFloatTimestampVisitor)
}

impl de::Visitor<'_> for SecondsFloatTimestampVisitor {
    type Value = Timestamp;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a unix timestamp as a float")
    }

    /// Deserialize a timestamp in seconds since the epoch
    fn visit_u64<E>(self, value: u64) -> Result<Timestamp, E>
    where
        E: de::Error,
    {
        serde_from(Timestamp::from_second(value as i64), &value)
    }

    /// Deserialize a timestamp in seconds since the epoch
    fn visit_i64<E>(self, value: i64) -> Result<Timestamp, E>
    where
        E: de::Error,
    {
        serde_from(Timestamp::from_second(value), &value)
    }

    /// Deserialize a timestamp in seconds since the epoch
    fn visit_f64<E>(self, value: f64) -> Result<Timestamp, E>
    where
        E: de::Error,
    {
        let time_ms = (value.fract() * 1_000_000.).floor() as u32;
        let time_s = value.trunc() as i64;
        serde_from(Timestamp::new(time_s, time_ms as i32), &value)
    }
}
