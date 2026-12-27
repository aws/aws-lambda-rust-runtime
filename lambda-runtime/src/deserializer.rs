use std::{error::Error, fmt};

use serde::Deserialize;

use crate::{Context, LambdaEvent};

const ERROR_CONTEXT: &str = "failed to deserialize the incoming data into the function's payload type";

/// Event payload deserialization error.
/// Returned when the data sent to the function cannot be deserialized
/// into the type that the function receives.
#[derive(Debug)]
pub(crate) struct DeserializeError {
    inner: serde_path_to_error::Error<serde_json::Error>,
}

impl fmt::Display for DeserializeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.inner.path().to_string();
        if path == "." {
            writeln!(f, "{ERROR_CONTEXT}: {}", self.inner)
        } else {
            writeln!(f, "{ERROR_CONTEXT}: [{path}] {}", self.inner)
        }
    }
}

impl Error for DeserializeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.inner)
    }
}

/// Deserialize the data sent to the function into the type that the function receives.
pub(crate) fn deserialize<T>(body: &[u8], context: Context) -> Result<LambdaEvent<T>, DeserializeError>
where
    T: for<'de> Deserialize<'de>,
{
    // Keeping track of the path has a cost on every value, and the path is only used in the error.
    if let Ok(payload) = T::deserialize(&mut serde_json::Deserializer::from_slice(body)) {
        return Ok(LambdaEvent::new(payload, context));
    }

    // Deserialize the event again to find out where the error is.
    let jd = &mut serde_json::Deserializer::from_slice(body);
    serde_path_to_error::deserialize(jd)
        .map(|payload| LambdaEvent::new(payload, context))
        .map_err(|inner| DeserializeError { inner })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Deserialize)]
    struct Event {
        items: Vec<u8>,
    }

    #[test]
    fn deserialize_event() {
        let event = deserialize::<Event>(br#"{"items": [1, 2]}"#, Context::default()).unwrap();
        assert_eq!(event.payload.items, [1, 2]);
    }

    #[test]
    fn deserialize_error_has_the_path() {
        let err = deserialize::<Event>(br#"{"items": [1, "a"]}"#, Context::default()).unwrap_err();
        assert!(err.to_string().contains("[items[1]] items[1]: invalid type"), "{err}");
    }
}
