use jiff::Timestamp;
use serde::{
    de::{Deserializer, Error as DeError, Visitor},
    ser::Serializer,
};
use std::fmt;

struct TimeVisitor;
impl Visitor<'_> for TimeVisitor {
    type Value = Timestamp;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an RFC 3339 timestamp")
    }

    fn visit_str<E: DeError>(self, val: &str) -> Result<Self::Value, E> {
        val.parse()
            .or_else(|err| {
                // Whitespace inside the timestamp, like `12: 36: 15.490+0000`, was accepted with chrono
                // and the CloudWatch alarm fixtures have it.
                let mut compact = String::with_capacity(val.len());
                for part in val.split_ascii_whitespace() {
                    // A space after the date stands in for the `T`.
                    if compact.len() == "2023-08-04".len() {
                        compact.push('T');
                    }
                    compact.push_str(part);
                }
                compact.parse().map_err(|_| err)
            })
            .map_err(DeError::custom)
    }
}

pub(crate) fn deserialize<'de, D>(d: D) -> Result<Timestamp, D::Error>
where
    D: Deserializer<'de>,
{
    d.deserialize_str(TimeVisitor)
}

/// Serialize a `Timestamp` with zero, three, six or nine fractional digits,
/// instead of the shortest representation that `Timestamp` uses by default.
pub(crate) fn serialize<S: Serializer>(date: &Timestamp, ser: S) -> Result<S::Ok, S::Error> {
    let precision = match date.subsec_nanosecond() {
        0 => 0,
        n if n % 1_000_000 == 0 => 3,
        n if n % 1_000 == 0 => 6,
        _ => 9,
    };
    ser.collect_str(&format_args!("{date:.precision$}"))
}

#[cfg(any(feature = "cloudwatch_alarms", feature = "eventbridge"))]
pub(crate) mod optional {
    use super::*;
    use serde::Deserialize;

    pub(crate) fn deserialize<'de, D>(deserializer: D) -> Result<Option<Timestamp>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s: Option<String> = Option::deserialize(deserializer)?;
        s.map(|val| TimeVisitor.visit_str(&val)).transpose()
    }

    pub(crate) fn serialize<S: Serializer>(date: &Option<Timestamp>, ser: S) -> Result<S::Ok, S::Error> {
        match date {
            Some(date) => super::serialize(date, ser),
            None => ser.serialize_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    #[derive(Deserialize, Serialize)]
    struct Test {
        #[serde(with = "super")]
        v: Timestamp,
    }

    #[test]
    fn test_serialize_rfc3339() {
        let cases = [
            "2017-10-05T15:33:44Z",
            "2017-10-05T15:33:44.100Z",
            "2017-10-05T15:33:44.120Z",
            "2017-10-05T15:33:44.123Z",
            "2017-10-05T15:33:44.123400Z",
            "2017-10-05T15:33:44.123456Z",
            "2017-10-05T15:33:44.123456700Z",
            "2017-10-05T15:33:44.123456789Z",
            "1969-12-31T23:59:59.500Z",
        ];
        for case in cases {
            let data = format!(r#"{{"v":"{case}"}}"#);
            let decoded: Test = serde_json::from_str(&data).unwrap();
            assert_eq!(data, serde_json::to_string(&decoded).unwrap());
        }
    }

    #[test]
    fn test_deserialize_rfc3339() {
        let expected: Timestamp = "2023-08-04T12:36:15.490Z".parse().unwrap();
        let cases = [
            "2023-08-04T12:36:15.49Z",
            "2023-08-04T12:36:15.490+0000",
            "2023-08-04T12:36:15.490+00:00",
            "2023-08-04T14:36:15.490+02:00",
            "2023-08-04 12:36:15.490Z",
            "2023-08-04T12: 36: 15.490+0000",
            "2023-08-04 12: 36: 15.490+0000",
            "2023-08-04  12:36:15.490 +00:00",
            " 2023-08-04T12:36:15.490Z ",
        ];
        for case in cases {
            let decoded: Test = serde_json::from_value(serde_json::json!({ "v": case })).unwrap();
            assert_eq!(expected, decoded.v, "{case}");
        }
        assert!(serde_json::from_str::<Test>(r#"{"v":"2023-08-04T12:36:15"}"#).is_err());
    }

    #[test]
    #[cfg(any(feature = "cloudwatch_alarms", feature = "eventbridge"))]
    fn test_optional_rfc3339() {
        #[derive(Deserialize, Serialize)]
        struct OptionalTest {
            #[serde(default, with = "optional")]
            v: Option<Timestamp>,
        }

        let data = r#"{"v":"2017-10-05T15:33:44.500Z"}"#;
        let decoded: OptionalTest = serde_json::from_str(data).unwrap();
        assert_eq!(Some("2017-10-05T15:33:44.5Z".parse().unwrap()), decoded.v);
        assert_eq!(data, serde_json::to_string(&decoded).unwrap());

        let decoded: OptionalTest = serde_json::from_str(r#"{"v":null}"#).unwrap();
        assert_eq!(None, decoded.v);
        assert_eq!(r#"{"v":null}"#, serde_json::to_string(&decoded).unwrap());

        let decoded: OptionalTest = serde_json::from_str("{}").unwrap();
        assert_eq!(None, decoded.v);
    }
}
