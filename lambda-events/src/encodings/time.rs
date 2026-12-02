use chrono::{DateTime, TimeDelta, TimeZone, Utc};
use serde::{
    de::{Deserializer, Error as DeError},
    ser::Serializer,
    Deserialize, Serialize,
};
use std::ops::{Deref, DerefMut};

/// Timestamp with millisecond precision.
#[derive(Clone, Default, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MillisecondTimestamp(
    #[serde(deserialize_with = "deserialize_milliseconds")]
    #[serde(serialize_with = "serialize_milliseconds")]
    pub DateTime<Utc>,
);

impl Deref for MillisecondTimestamp {
    type Target = DateTime<Utc>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for MillisecondTimestamp {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Timestamp with second precision.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct SecondTimestamp(
    #[serde(deserialize_with = "deserialize_seconds")]
    #[serde(serialize_with = "serialize_seconds")]
    pub DateTime<Utc>,
);

impl Deref for SecondTimestamp {
    type Target = DateTime<Utc>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SecondTimestamp {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Duration with second precision.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SecondDuration(
    #[serde(deserialize_with = "deserialize_duration_seconds")]
    #[serde(serialize_with = "serialize_duration_seconds")]
    pub TimeDelta,
);

impl Deref for SecondDuration {
    type Target = TimeDelta;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for SecondDuration {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Duration with minute precision.
#[derive(Clone, Default, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MinuteDuration(
    #[serde(deserialize_with = "deserialize_duration_minutes")]
    #[serde(serialize_with = "serialize_duration_minutes")]
    pub TimeDelta,
);

impl Deref for MinuteDuration {
    type Target = TimeDelta;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for MinuteDuration {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

fn serialize_milliseconds<S>(date: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let ts_with_millis = date.timestamp_millis();
    serializer.serialize_str(&ts_with_millis.to_string())
}

fn deserialize_milliseconds<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: Deserializer<'de>,
{
    let (whole, frac) = normalize_timestamp(deserializer)?;
    assert_eq!(frac, 0);
    // Stay in integers: going through `whole as f64 / 1000.0` and back
    // drops a millisecond whenever the quotient is not exact in binary.
    let seconds = whole / 1000;
    let nanos = (whole % 1000) as u32 * 1_000_000;
    Utc.timestamp_opt(seconds as i64, nanos)
        .latest()
        .ok_or_else(|| D::Error::custom("invalid timestamp"))
}

fn serialize_seconds<S>(date: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let seconds = date.timestamp();
    let milliseconds = date.timestamp_subsec_millis();
    let whole_seconds = seconds + (milliseconds as i64 / 1000);
    let subsec_millis = milliseconds % 1000;
    if milliseconds > 0 {
        let combined = format!("{whole_seconds}.{subsec_millis:03}");
        serializer.serialize_str(&combined)
    } else {
        serializer.serialize_str(&whole_seconds.to_string())
    }
}

fn deserialize_seconds<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: Deserializer<'de>,
{
    let (seconds, nanos) = normalize_timestamp(deserializer)?;
    Utc.timestamp_opt(seconds as i64, nanos)
        .latest()
        .ok_or_else(|| D::Error::custom("invalid timestamp"))
}

fn serialize_duration_seconds<S>(duration: &TimeDelta, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let seconds = duration.num_seconds();

    serializer.serialize_i64(seconds)
}

fn deserialize_duration_seconds<'de, D>(deserializer: D) -> Result<TimeDelta, D::Error>
where
    D: Deserializer<'de>,
{
    let seconds = f64::deserialize(deserializer)?;
    TimeDelta::try_seconds(seconds as i64)
        .ok_or_else(|| D::Error::custom(format!("invalid time delta seconds `{seconds}`")))
}

fn serialize_duration_minutes<S>(duration: &TimeDelta, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let minutes = duration.num_minutes();

    serializer.serialize_i64(minutes)
}

fn deserialize_duration_minutes<'de, D>(deserializer: D) -> Result<TimeDelta, D::Error>
where
    D: Deserializer<'de>,
{
    let minutes = f64::deserialize(deserializer)?;
    TimeDelta::try_minutes(minutes as i64)
        .ok_or_else(|| D::Error::custom(format!("invalid time delta minutes `{minutes}`")))
}

/// Splits a timestamp into its whole part and its fraction.
///
/// The fraction is returned in billionths of a unit, so that the position of
/// each digit is kept: `.5` is `500_000_000`, `.05` is `50_000_000` and `.477`
/// is `477_000_000`. Digits past the ninth are dropped.
fn normalize_timestamp<'de, D>(deserializer: D) -> Result<(u64, u32), D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum StringOrNumber {
        String(String),
        Float(f64),
        Int(u64),
    }

    let input: f64 = match StringOrNumber::deserialize(deserializer)? {
        StringOrNumber::String(s) => s.parse::<f64>().map_err(DeError::custom)?,
        StringOrNumber::Float(f) => f,
        StringOrNumber::Int(i) => i as f64,
    };

    // We need to do this due to floating point issues.
    let input_as_string = input.to_string();
    let (whole, frac) = input_as_string.split_once('.').unwrap_or((&input_as_string, ""));
    let whole = whole.parse::<u64>().map_err(DeError::custom)?;
    // Pad on the right so that the digits keep their decimal place.
    let frac = format!("{frac:0<9.9}").parse::<u32>().map_err(DeError::custom)?;
    Ok((whole, frac))
}

#[cfg(test)]
#[allow(deprecated)]
mod test {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_deserialize_milliseconds() {
        #[derive(Deserialize)]
        struct Test {
            #[serde(deserialize_with = "deserialize_milliseconds")]
            v: DateTime<Utc>,
        }
        let expected = Utc.ymd(2017, 10, 5).and_hms_nano(15, 33, 44, 302_000_000);

        // Test parsing strings.
        let data = serde_json::json!({
            "v": "1507217624302",
        });
        let decoded: Test = serde_json::from_value(data).unwrap();
        assert_eq!(expected, decoded.v,);
        // Test parsing ints.
        let decoded: Test = serde_json::from_slice(r#"{"v":1507217624302}"#.as_bytes()).unwrap();
        assert_eq!(expected, decoded.v,);
        // Test parsing floats.
        let data = serde_json::json!({
            "v": 1507217624302.0,
        });
        let decoded: Test = serde_json::from_value(data).unwrap();
        assert_eq!(expected, decoded.v,);
    }

    #[test]
    fn test_deserialize_milliseconds_keeps_every_millisecond() {
        #[derive(Deserialize)]
        struct Test {
            #[serde(deserialize_with = "deserialize_milliseconds")]
            v: DateTime<Utc>,
        }

        // Dividing by 1000.0 and multiplying the fraction back used to
        // truncate some of these values to the millisecond before.
        for millis in [
            1507217624349_i64,
            1595035749701,
            1709814735349,
            1700000000001,
            1700000000999,
        ] {
            let expected = Utc.timestamp_millis_opt(millis).unwrap();

            let decoded: Test = serde_json::from_str(&format!(r#"{{"v":{millis}}}"#)).unwrap();
            assert_eq!(expected, decoded.v, "integer {millis}");

            let decoded: Test = serde_json::from_str(&format!(r#"{{"v":"{millis}"}}"#)).unwrap();
            assert_eq!(expected, decoded.v, "string {millis}");

            let decoded: Test = serde_json::from_str(&format!(r#"{{"v":{millis}.0}}"#)).unwrap();
            assert_eq!(expected, decoded.v, "float {millis}");
        }
    }

    #[test]
    fn test_deserialize_seconds() {
        #[derive(Deserialize)]
        struct Test {
            #[serde(deserialize_with = "deserialize_seconds")]
            v: DateTime<Utc>,
        }

        let cases = [
            // Three fractional digits, as in the Kinesis fixture.
            ("1480641523.477", 1480641523, 477_000_000),
            // A JSON number drops trailing zeros, so .470 arrives as .47
            // and .500 arrives as .5.
            ("1480641523.47", 1480641523, 470_000_000),
            ("1480641523.5", 1480641523, 500_000_000),
            // Leading zeros in the fraction are significant.
            ("1480641523.05", 1480641523, 50_000_000),
            ("1480641523.007", 1480641523, 7_000_000),
            // More than three digits.
            ("1480641523.4775", 1480641523, 477_500_000),
            ("1480641523.123456", 1480641523, 123_456_000),
            // No fraction at all.
            ("1480641523", 1480641523, 0),
            ("1480641523.0", 1480641523, 0),
        ];

        for (input, seconds, nanos) in cases {
            let expected = Utc.timestamp_opt(seconds, nanos).unwrap();

            let decoded: Test = serde_json::from_str(&format!(r#"{{"v":{input}}}"#)).unwrap();
            assert_eq!(expected, decoded.v, "number {input}");

            let decoded: Test = serde_json::from_str(&format!(r#"{{"v":"{input}"}}"#)).unwrap();
            assert_eq!(expected, decoded.v, "string {input}");
        }
    }

    #[test]
    fn test_seconds_round_trip() {
        #[derive(Debug, Deserialize, PartialEq, Serialize)]
        struct Test {
            v: SecondTimestamp,
        }

        for nanos in [0, 7_000_000, 50_000_000, 470_000_000, 500_000_000, 999_000_000] {
            let instance = Test {
                v: SecondTimestamp(Utc.timestamp_opt(1480641523, nanos).unwrap()),
            };
            let encoded = serde_json::to_string(&instance).unwrap();
            let decoded: Test = serde_json::from_str(&encoded).unwrap();
            assert_eq!(instance, decoded, "{encoded}");
        }
    }

    #[test]
    fn test_serialize_milliseconds() {
        #[derive(Serialize)]
        struct Test {
            #[serde(serialize_with = "serialize_milliseconds")]
            v: DateTime<Utc>,
        }
        let instance = Test {
            v: Utc.ymd(1983, 7, 22).and_hms_nano(1, 0, 0, 99_888_777),
        };
        let encoded = serde_json::to_string(&instance).unwrap();
        assert_eq!(encoded, String::from(r#"{"v":"427683600099"}"#));
    }

    #[test]
    fn test_serialize_seconds() {
        #[derive(Serialize)]
        struct Test {
            #[serde(serialize_with = "serialize_seconds")]
            v: DateTime<Utc>,
        }

        // Make sure nanoseconds are chopped off.
        let instance = Test {
            v: Utc.ymd(1983, 7, 22).and_hms_nano(1, 0, 0, 99),
        };
        let encoded = serde_json::to_string(&instance).unwrap();
        assert_eq!(encoded, String::from(r#"{"v":"427683600"}"#));

        // Make sure milliseconds are included.
        let instance = Test {
            v: Utc.ymd(1983, 7, 22).and_hms_nano(1, 0, 0, 2_000_000),
        };
        let encoded = serde_json::to_string(&instance).unwrap();
        assert_eq!(encoded, String::from(r#"{"v":"427683600.002"}"#));

        // Make sure leap seconds are included.
        let instance = Test {
            v: Utc.ymd(1983, 7, 22).and_hms_nano(23, 59, 59, 1_999_999_999),
        };
        let encoded = serde_json::to_string(&instance).unwrap();
        assert_eq!(encoded, String::from(r#"{"v":"427766400.999"}"#));
    }

    #[test]
    fn test_deserialize_duration_seconds() {
        #[derive(Deserialize)]
        struct Test {
            #[serde(deserialize_with = "deserialize_duration_seconds")]
            v: TimeDelta,
        }

        let expected = TimeDelta::try_seconds(36).unwrap();

        let data = serde_json::json!({
            "v": 36,
        });
        let decoded: Test = serde_json::from_value(data).unwrap();
        assert_eq!(expected, decoded.v,);

        let data = serde_json::json!({
            "v": 36.1,
        });
        let decoded: Test = serde_json::from_value(data).unwrap();
        assert_eq!(expected, decoded.v,);
    }

    #[test]
    fn test_serialize_duration_seconds() {
        #[derive(Serialize)]
        struct Test {
            #[serde(serialize_with = "serialize_duration_seconds")]
            v: TimeDelta,
        }
        let instance = Test {
            v: TimeDelta::try_seconds(36).unwrap(),
        };
        let encoded = serde_json::to_string(&instance).unwrap();
        assert_eq!(encoded, String::from(r#"{"v":36}"#));
    }

    #[test]
    fn test_deserialize_duration_minutes() {
        #[derive(Deserialize)]
        struct Test {
            #[serde(deserialize_with = "deserialize_duration_minutes")]
            v: TimeDelta,
        }

        let expected = TimeDelta::try_minutes(36).unwrap();

        let data = serde_json::json!({
            "v": 36,
        });
        let decoded: Test = serde_json::from_value(data).unwrap();
        assert_eq!(expected, decoded.v,);

        let data = serde_json::json!({
            "v": 36.1,
        });
        let decoded: Test = serde_json::from_value(data).unwrap();
        assert_eq!(expected, decoded.v,);
    }

    #[test]
    fn test_serialize_duration_minutes() {
        #[derive(Serialize)]
        struct Test {
            #[serde(serialize_with = "serialize_duration_minutes")]
            v: TimeDelta,
        }
        let instance = Test {
            v: TimeDelta::try_minutes(36).unwrap(),
        };
        let encoded = serde_json::to_string(&instance).unwrap();
        assert_eq!(encoded, String::from(r#"{"v":36}"#));
    }
}
