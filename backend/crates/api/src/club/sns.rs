//! Amazon SNS publisher for Meadow multiplayer presence lifecycle events.
//!
//! Publishes structured JSON notifications (without parent contact data) to an
//! Amazon SNS topic so separate backend services can react when an explorer
//! joins a household Meadow.

use aws_config::BehaviorVersion;
use aws_sdk_sns::types::MessageAttributeValue;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub const PRESENCE_SNS_TOPIC_ARN_ENV: &str = "WONDERWILDS_PRESENCE_SNS_TOPIC_ARN";
pub const PRESENCE_SNS_ENDPOINT_ENV: &str = "WONDERWILDS_PRESENCE_SNS_ENDPOINT";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PresenceJoinEvent {
    pub schema_version: String,
    pub event_type: String,
    pub room: String,
    pub household_id: String,
    pub profile_id: String,
    pub explorer_name: String,
    pub occurred_at: u64,
}

impl PresenceJoinEvent {
    pub fn meadow_joined(
        room: impl Into<String>,
        household_id: impl Into<String>,
        profile_id: impl Into<String>,
        explorer_name: impl Into<String>,
        occurred_at: u64,
    ) -> Self {
        Self {
            schema_version: "1.0".into(),
            event_type: "meadow.joined".into(),
            room: room.into(),
            household_id: household_id.into(),
            profile_id: profile_id.into(),
            explorer_name: explorer_name.into(),
            occurred_at,
        }
    }
}

pub type PublishFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

pub trait PresenceEventPublisher: Send + Sync {
    fn publish_join(&self, event: PresenceJoinEvent) -> PublishFuture<'_>;
}

#[derive(Default)]
pub struct NoopPresencePublisher;

impl PresenceEventPublisher for NoopPresencePublisher {
    fn publish_join(&self, _event: PresenceJoinEvent) -> PublishFuture<'_> {
        Box::pin(async { Ok(()) })
    }
}

#[derive(Clone)]
pub struct AwsSnsPublisher {
    client: aws_sdk_sns::Client,
    topic_arn: String,
}

impl AwsSnsPublisher {
    pub fn new(client: aws_sdk_sns::Client, topic_arn: String) -> Result<Self, String> {
        validate_topic_arn(&topic_arn)?;
        Ok(Self { client, topic_arn })
    }

    pub fn topic_arn(&self) -> &str {
        &self.topic_arn
    }

    /// Configures an Amazon SNS publisher from `WONDERWILDS_PRESENCE_SNS_TOPIC_ARN`.
    /// Returns `Ok(None)` when the environment variable is unset or empty.
    pub async fn from_env() -> Result<Option<Self>, String> {
        let Some(topic_arn) = env_non_empty(PRESENCE_SNS_TOPIC_ARN_ENV) else {
            return Ok(None);
        };
        let region_from_arn = validate_topic_arn(&topic_arn)?;
        let mut loader = aws_config::defaults(BehaviorVersion::latest());
        if env_non_empty("AWS_REGION").is_none() && env_non_empty("AWS_DEFAULT_REGION").is_none() {
            loader = loader.region(aws_config::Region::new(region_from_arn));
        }
        if let Some(endpoint) = env_non_empty(PRESENCE_SNS_ENDPOINT_ENV) {
            loader = loader.endpoint_url(endpoint);
        }
        let sdk_config = loader.load().await;
        let client = aws_sdk_sns::Client::new(&sdk_config);
        Ok(Some(Self { client, topic_arn }))
    }
}

impl PresenceEventPublisher for AwsSnsPublisher {
    fn publish_join(&self, event: PresenceJoinEvent) -> PublishFuture<'_> {
        Box::pin(async move {
            let payload = serde_json::to_string(&event)
                .map_err(|error| format!("serialize presence join event: {error}"))?;
            let string_attr = |value: &str| {
                MessageAttributeValue::builder()
                    .data_type("String")
                    .string_value(value)
                    .build()
                    .map_err(|error| format!("build SNS attribute: {error}"))
            };
            self.client
                .publish()
                .topic_arn(&self.topic_arn)
                .subject("Wonderwilds Meadow Join")
                .message(payload)
                .message_attributes("eventType", string_attr(&event.event_type)?)
                .message_attributes("room", string_attr(&event.room)?)
                .message_attributes("householdId", string_attr(&event.household_id)?)
                .send()
                .await
                .map(|_| ())
                .map_err(|error| format!("publish SNS presence event: {error}"))
        })
    }
}

pub fn noop_publisher() -> Arc<dyn PresenceEventPublisher> {
    Arc::new(NoopPresencePublisher)
}

fn env_non_empty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

pub fn validate_topic_arn(topic_arn: &str) -> Result<String, String> {
    let parts: Vec<&str> = topic_arn.split(':').collect();
    if parts.len() != 6
        || parts[0] != "arn"
        || !matches!(parts[1], "aws" | "aws-cn" | "aws-us-gov")
        || parts[2] != "sns"
        || parts[3].is_empty()
        || parts[4].len() != 12
        || !parts[4].bytes().all(|byte| byte.is_ascii_digit())
        || parts[5].is_empty()
    {
        return Err("Invalid WONDERWILDS_PRESENCE_SNS_TOPIC_ARN".into());
    }
    Ok(parts[3].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, extract::State, routing::post};
    use std::sync::Mutex;

    #[test]
    fn validates_sns_topic_arns() {
        assert_eq!(
            validate_topic_arn("arn:aws:sns:ap-southeast-2:123456789012:wonderwilds-presence"),
            Ok("ap-southeast-2".into())
        );
        assert!(validate_topic_arn("not-an-arn").is_err());
        assert!(validate_topic_arn("arn:aws:sqs:ap-southeast-2:123456789012:queue").is_err());
        assert!(validate_topic_arn("arn:aws:sns:ap-southeast-2:abc:topic").is_err());
    }

    #[tokio::test]
    async fn publishes_join_event_to_sns_http_endpoint() {
        let captured: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let app = Router::new()
            .route(
                "/",
                post(
                    |State(store): State<Arc<Mutex<Vec<String>>>>, body: String| async move {
                        store.lock().unwrap().push(body);
                        (
                            [(axum::http::header::CONTENT_TYPE, "text/xml")],
                            "<PublishResponse xmlns=\"http://sns.amazonaws.com/doc/2010-03-31/\"><PublishResult><MessageId>msg-test-1</MessageId></PublishResult></PublishResponse>",
                        )
                    },
                ),
            )
            .with_state(captured.clone());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let credentials = aws_sdk_sns::config::Credentials::new(
            "test-access-key",
            "test-secret-key",
            None,
            None,
            "unit-test",
        );
        let config = aws_sdk_sns::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(aws_sdk_sns::config::Region::new("ap-southeast-2"))
            .credentials_provider(credentials)
            .endpoint_url(format!("http://{addr}"))
            .build();
        let client = aws_sdk_sns::Client::from_conf(config);
        let topic_arn = "arn:aws:sns:ap-southeast-2:123456789012:wonderwilds-presence".to_owned();
        let publisher = AwsSnsPublisher::new(client, topic_arn.clone()).unwrap();

        let event = PresenceJoinEvent::meadow_joined(
            "meadow",
            "household-1",
            "profile-fern",
            "Fern",
            1_797_149_000,
        );
        publisher.publish_join(event).await.unwrap();

        server.abort();
        let bodies = captured.lock().unwrap();
        assert_eq!(bodies.len(), 1);
        let body = &bodies[0];
        assert!(body.contains("Action=Publish"));
        assert!(body.contains("wonderwilds-presence"));
        assert!(body.contains("meadow.joined"));
        assert!(body.contains("Fern"));
        assert!(body.contains("eventType"));
    }
}
