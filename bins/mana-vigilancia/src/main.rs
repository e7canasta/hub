use std::sync::Arc;

use mana_hub_client::{HubClient, CreateAlertRequest, AlertLevel, HubClientError};
use mana_nats::{NatsBroker, NotificationEvent, NatsError, topics::{topics, consumers}};
use thiserror::Error;
use tokio::sync::broadcast;
use tracing::{info, warn};

#[derive(Debug, Error)]
enum VigilanciaError {
    #[error("nats: {0}")]
    Nats(String),
    #[error("hub: {0}")]
    Hub(#[from] HubClientError),
}

impl From<NatsError> for VigilanciaError {
    fn from(e: NatsError) -> Self {
        Self::Nats(e.to_string())
    }
}

struct VigilanciaEngine {
    broker: Arc<NatsBroker>,
    hub: HubClient,
}

impl VigilanciaEngine {
    fn new(broker: Arc<NatsBroker>, hub: HubClient) -> Self {
        Self { broker, hub }
    }

    async fn run(&self, shutdown: broadcast::Sender<()>) -> Result<(), VigilanciaError> {
        info!("Vigilancia worker starting");

        let mut subscriber = self.broker
            .subscribe_notif(consumers::VIGILANCIA_NOTIF)
            .await?;

        let mut rx = shutdown.subscribe();

        info!("Subscribed to {}", topics::EVT_NOTIF);

        loop {
            tokio::select! {
                Some(notification) = subscriber.next() => {
                    self.process_notification(notification).await;
                }
                _ = rx.recv() => {
                    info!("Shutdown signal received, draining...");
                    break;
                }
            }
        }

        info!("Vigilancia worker stopped");
        Ok(())
    }

    async fn process_notification(&self, notification: NotificationEvent) {
        let bed_id = &notification.bed_id;

        info!(
            category = %notification.category,
            bed_id = %bed_id,
            "Processing notification"
        );

        if notification.category == "alarm" {
            match self.hub.create_alert(&CreateAlertRequest {
                bed_id: bed_id.to_string(),
                resident_id: notification.resident_id.clone(),
                rule_id: notification.rule_id.clone().unwrap_or_else(|| "unknown".to_string()),
                level: AlertLevel::High,
                title: format!("{} event detected", notification.event_type),
                detail: Some(format!("Category: {}", notification.category)),
            }).await {
                Ok(alert) => {
                    info!(
                        alert_id = %alert.alert.get("id").and_then(|v| v.as_str()).unwrap_or("unknown"),
                        bed_id = %bed_id,
                        "Alert created"
                    );
                }
                Err(e) => {
                    warn!(
                        error = %e,
                        bed_id = %bed_id,
                        "Failed to create alert"
                    );
                }
            }
        } else {
            info!(
                category = %notification.category,
                bed_id = %bed_id,
                "Non-alarm notification, skipping"
            );
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), VigilanciaError> {
    mana_nats::init_tracing("info");

    let nats_url = std::env::var("NATS_URL")
        .unwrap_or_else(|_| "nats://localhost:4222".to_string());
    let hub_url = std::env::var("HUB_URL")
        .unwrap_or_else(|_| "http://localhost:8780".to_string());

    info!(nats = %nats_url, hub = %hub_url, "mana-vigilancia arrancando");

    let (broker, shutdown) = mana_nats::connect_nats(&nats_url).await?;
    let hub = HubClient::new(&hub_url);

    info!("connected to NATS");

    let engine = VigilanciaEngine::new(broker, hub);
    engine.run(shutdown).await?;

    Ok(())
}
