use crate::request::LambdaRequest;
#[cfg(feature = "alb")]
use aws_lambda_events::alb::AlbTargetGroupRequest;
#[cfg(feature = "apigw_rest")]
use aws_lambda_events::apigw::ApiGatewayProxyRequest;
#[cfg(feature = "apigw_http")]
use aws_lambda_events::apigw::ApiGatewayV2httpRequest;
#[cfg(feature = "apigw_websockets")]
use aws_lambda_events::apigw::ApiGatewayWebsocketProxyRequest;
#[cfg(feature = "vpc_lattice")]
use aws_lambda_events::vpc_lattice::VpcLatticeRequestV2;

use serde::{
    de::{Error, IgnoredAny, MapAccess, Visitor},
    Deserialize,
};
use serde_json::value::RawValue;
use std::fmt;

const ERROR_CONTEXT: &str = "this function expects a JSON payload from Amazon API Gateway, Amazon Elastic Load Balancer, or AWS Lambda Function URLs, but the data doesn't match any of those services' events";

#[cfg(feature = "pass_through")]
const PASS_THROUGH_ENABLED: bool = true;

/// Fields of `requestContext` that tell the supported events apart.
///
/// Each field is required by at least one of the event types, so an event type can be skipped
/// when a field that it requires is missing: deserializing into it would always fail.
#[derive(Clone, Copy, Deserialize)]
#[serde(field_identifier, rename_all = "camelCase")]
enum ContextField {
    /// Required by API Gateway REST APIs
    HttpMethod,
    /// Required by API Gateway HTTP APIs and Lambda Function URLs
    Http,
    /// Required by Application Load Balancers
    Elb,
    /// Required by API Gateway WebSocket APIs
    ConnectedAt,
    /// Required by VPC Lattice
    ServiceNetworkArn,
    #[serde(other)]
    Other,
}

/// The set of [`ContextField`]s found in the `requestContext` of an event.
struct ContextFields(u8);

impl ContextFields {
    /// Used when `requestContext` can't be inspected, so that every event type is tried.
    const UNKNOWN: Self = Self(u8::MAX);

    /// Look for `requestContext`, without reading the event past it.
    fn find(data: &str) -> Self {
        let mut found = None;
        let mut deserializer = serde_json::Deserializer::from_str(data);
        // The result only says whether the event was read to its end, `found` has the answer.
        let _ = serde::Deserializer::deserialize_map(&mut deserializer, EventVisitor(&mut found));
        found.unwrap_or(Self::UNKNOWN)
    }

    fn may_have(&self, field: ContextField) -> bool {
        self.0 & (1 << field as u8) != 0
    }
}

impl<'de> Deserialize<'de> for ContextFields {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct ContextVisitor;

        impl<'de> Visitor<'de> for ContextVisitor {
            type Value = ContextFields;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a request context")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut fields = 0;
                while let Some((field, IgnoredAny)) = map.next_entry::<ContextField, _>()? {
                    fields |= 1 << field as u8;
                }
                Ok(ContextFields(fields))
            }
        }

        deserializer.deserialize_map(ContextVisitor)
    }
}

struct EventVisitor<'a>(&'a mut Option<ContextFields>);

impl<'de> Visitor<'de> for EventVisitor<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an event")
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        #[derive(Deserialize)]
        #[serde(field_identifier, rename_all = "camelCase")]
        enum EventField {
            /// The first field of API Gateway REST API events, which is the first type to be tried
            Resource,
            RequestContext,
            #[serde(other)]
            Other,
        }

        while let Some(field) = map.next_key()? {
            match field {
                EventField::RequestContext => {
                    *self.0 = Some(map.next_value()?);
                    break;
                }
                EventField::Resource => break,
                EventField::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for LambdaRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw_value: Box<RawValue> = Box::<RawValue>::deserialize(deserializer)?;
        let data = raw_value.get();

        // Trying the wrong type is not cheap: it fails after reading `requestContext`, or the whole event.
        let context = ContextFields::find(data);

        #[cfg(feature = "apigw_rest")]
        if context.may_have(ContextField::HttpMethod) {
            if let Ok(res) = serde_json::from_str::<ApiGatewayProxyRequest>(data) {
                return Ok(LambdaRequest::ApiGatewayV1(res));
            }
        }
        #[cfg(feature = "apigw_http")]
        if context.may_have(ContextField::Http) {
            if let Ok(res) = serde_json::from_str::<ApiGatewayV2httpRequest>(data) {
                return Ok(LambdaRequest::ApiGatewayV2(res));
            }
        }
        #[cfg(feature = "alb")]
        if context.may_have(ContextField::Elb) {
            if let Ok(res) = serde_json::from_str::<AlbTargetGroupRequest>(data) {
                return Ok(LambdaRequest::Alb(res));
            }
        }
        #[cfg(feature = "apigw_websockets")]
        if context.may_have(ContextField::ConnectedAt) {
            if let Ok(res) = serde_json::from_str::<ApiGatewayWebsocketProxyRequest>(data) {
                return Ok(LambdaRequest::WebSocket(res));
            }
        }
        #[cfg(feature = "vpc_lattice")]
        if context.may_have(ContextField::ServiceNetworkArn) {
            if let Ok(res) = serde_json::from_str::<VpcLatticeRequestV2>(data) {
                return Ok(LambdaRequest::VpcLatticeV2(res));
            }
        }
        #[cfg(feature = "pass_through")]
        if PASS_THROUGH_ENABLED {
            return Ok(LambdaRequest::PassThrough(data.to_string()));
        }

        Err(Error::custom(ERROR_CONTEXT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_apigw_rest() {
        let data = include_bytes!("../../lambda-events/src/fixtures/example-apigw-request.json");

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize apigw rest data");
        match req {
            LambdaRequest::ApiGatewayV1(req) => {
                assert_eq!("12345678912", req.request_context.account_id.unwrap());
            }
            other => panic!("unexpected request variant: {other:?}"),
        }
    }

    #[test]
    fn test_deserialize_apigw_http() {
        let data = include_bytes!("../../lambda-events/src/fixtures/example-apigw-v2-request-iam.json");

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize apigw http data");
        match req {
            LambdaRequest::ApiGatewayV2(req) => {
                assert_eq!("123456789012", req.request_context.account_id.unwrap());
            }
            other => panic!("unexpected request variant: {other:?}"),
        }
    }

    #[test]
    fn test_deserialize_sam_rest() {
        let data = include_bytes!("../../lambda-events/src/fixtures/example-apigw-sam-rest-request.json");

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize SAM rest data");
        match req {
            LambdaRequest::ApiGatewayV1(req) => {
                assert_eq!("123456789012", req.request_context.account_id.unwrap());
            }
            other => panic!("unexpected request variant: {other:?}"),
        }
    }

    #[test]
    fn test_deserialize_sam_http() {
        let data = include_bytes!("../../lambda-events/src/fixtures/example-apigw-sam-http-request.json");

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize SAM http data");
        match req {
            LambdaRequest::ApiGatewayV2(req) => {
                assert_eq!("123456789012", req.request_context.account_id.unwrap());
            }
            other => panic!("unexpected request variant: {other:?}"),
        }
    }

    #[test]
    fn test_deserialize_alb() {
        let data = include_bytes!(
            "../../lambda-events/src/fixtures/example-alb-lambda-target-request-multivalue-headers.json"
        );

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize alb rest data");
        match req {
            LambdaRequest::Alb(req) => {
                assert_eq!(
                    "arn:aws:elasticloadbalancing:us-east-1:123456789012:targetgroup/lambda-target/abcdefgh",
                    req.request_context.elb.target_group_arn.unwrap()
                );
            }
            other => panic!("unexpected request variant: {other:?}"),
        }
    }

    #[test]
    fn test_deserialize_apigw_websocket() {
        let data =
            include_bytes!("../../lambda-events/src/fixtures/example-apigw-websocket-request-without-method.json");

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize apigw websocket data");
        match req {
            LambdaRequest::WebSocket(req) => {
                assert_eq!("CONNECT", req.request_context.event_type.unwrap());
            }
            other => panic!("unexpected request variant: {other:?}"),
        }
    }

    #[test]
    fn test_deserialize_vpc_lattice() {
        let data = include_bytes!("../../lambda-events/src/fixtures/example-vpc-lattice-v2-request.json");

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize vpc lattice data");
        match req {
            LambdaRequest::VpcLatticeV2(req) => {
                assert_eq!(
                    "arn:aws:vpc-lattice:ap-southeast-2:123456789012:targetgroup/tg-6d0ecf831eec9f09",
                    req.request_context.target_group_arn
                );
            }
            other => panic!("unexpected request variant: {other:?}"),
        }
    }

    #[test]
    #[cfg(feature = "pass_through")]
    fn test_deserialize_bedrock_agent() {
        let data = include_bytes!("../../lambda-events/src/fixtures/example-bedrock-agent-runtime-event.json");

        let req: LambdaRequest =
            serde_json::from_slice(data).expect("failed to deserialize bedrock agent request data");
        match req {
            LambdaRequest::PassThrough(req) => {
                assert_eq!(String::from_utf8_lossy(data), req);
            }
            other => panic!("unexpected request variant: {:?}", other),
        }
    }

    #[test]
    #[cfg(feature = "pass_through")]
    fn test_deserialize_sqs() {
        let data = include_bytes!("../../lambda-events/src/fixtures/example-sqs-event.json");

        let req: LambdaRequest = serde_json::from_slice(data).expect("failed to deserialize sqs event data");
        match req {
            LambdaRequest::PassThrough(req) => {
                assert_eq!(String::from_utf8_lossy(data), req);
            }
            other => panic!("unexpected request variant: {:?}", other),
        }
    }

    #[test]
    fn test_find_context_fields() {
        let fields = |data| ContextFields::find(data).0;
        let only = |field: ContextField| 1 << field as u8;

        assert_eq!(
            only(ContextField::Http),
            fields(r#"{"a": [1], "requestContext": {"http": {"method": "GET"}}}"#)
        );
        assert_eq!(
            only(ContextField::Elb),
            fields(r#"{"requestContext": {"\u0065lb": {}}, "body": "{}"}"#)
        );
        assert_eq!(0, fields(r#"{"requestContext": {}}"#));

        // every event type has to be tried when the context is missing or is not an object
        for data in [
            "{}",
            "[]",
            r#"{"requestContext": null}"#,
            r#"{"requestContext": ["a"]}"#,
            r#"{"resource": "/", "requestContext": {}}"#,
        ] {
            assert_eq!(ContextFields::UNKNOWN.0, fields(data), "{data}");
        }
    }

    #[test]
    fn test_deserialize_context_after_body() {
        let data = include_str!("../../lambda-events/src/fixtures/example-alb-lambda-target-request-headers-only.json");
        let event: serde_json::Map<String, serde_json::Value> = serde_json::from_str(data).unwrap();
        let context = &event["requestContext"];
        let data =
            format!(r#"{{"httpMethod": "GET", "body": "{{\"requestContext\": {{}}}}", "requestContext": {context}}}"#);

        let req: LambdaRequest = serde_json::from_str(&data).expect("failed to deserialize alb data");
        assert!(
            matches!(req, LambdaRequest::Alb(_)),
            "unexpected request variant: {req:?}"
        );
    }
}
