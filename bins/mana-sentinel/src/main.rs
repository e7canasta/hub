use std::sync::Arc;

use mana_engine_v2::SceneEvent;
use mana_hub_client::{HubClient, CreateIncidentRequest, PatchIncidentRequest, CreateAlertRequest, IncidentStatus as HubIncidentStatus, AlertLevel};
use mana_nats::{NatsBroker, topics::{topics, consumers}};
use mana_sentinel::evaluator::{CategorizedEvent, EventCategory};
use mana_sentinel::incident::{IncidentManager, IncidentStatus, IncidentEventType};
use mana_sentinel::rule_engine::RuleEngine;
use ctx_politica::AlarmCatalog;
use thiserror::Error;
use tokio::sync::broadcast;
use tracing::{info, warn, error};

#[derive(Debug, Error)]
enum SentinelError {
    #[error("nats: {0}")]
    Nats(String),
    #[error("hub: {0}")]
    Hub(String),
    #[error("catalog: {0}")]
    Catalog(String),
}

impl From<mana_nats::NatsError> for SentinelError {
    fn from(e: mana_nats::NatsError) -> Self {
        Self::Nats(e.to_string())
    }
}

impl From<mana_hub_client::HubClientError> for SentinelError {
    fn from(e: mana_hub_client::HubClientError) -> Self {
        Self::Hub(e.to_string())
    }
}

struct SentinelEngine {
    broker: Arc<NatsBroker>,
    rule_engine: RuleEngine,
    incident_manager: IncidentManager,
    hub: HubClient,
}

impl SentinelEngine {
    fn new(broker: Arc<NatsBroker>, hub: HubClient, catalog: AlarmCatalog) -> Self {
        Self {
            broker,
            rule_engine: RuleEngine::new(catalog),
            incident_manager: IncidentManager::new(),
            hub,
        }
    }

    async fn run(&mut self, shutdown: broadcast::Sender<()>) -> Result<(), SentinelError> {
        info!("Sentinel worker starting");

        let mut scene_subscriber = self.broker
            .subscribe_scene(consumers::SENTINEL_SCENE)
            .await?;

        let mut policy_subscriber = self.broker
            .subscribe_policy(consumers::SENTINEL_POLICY)
            .await?;

        let mut rx = shutdown.subscribe();

        info!("Subscribed to {} and {}", topics::EVT_SCENE, topics::EVT_POLICY);

        loop {
            tokio::select! {
                Some(scene_event) = scene_subscriber.next() => {
                    self.process_scene_event(scene_event).await;
                }
                Some(policy_event) = policy_subscriber.next() => {
                    self.process_policy_event(policy_event).await;
                }
                _ = rx.recv() => {
                    info!("Shutdown signal received, draining...");
                    break;
                }
            }
        }

        info!("Sentinel worker stopped");
        Ok(())
    }

    async fn process_policy_event(&self, event: mana_nats::publisher::PolicyEvent) {
        info!(
            event_type = %event.event_type,
            resident_id = %event.resident_id,
            policy_type = %event.policy_type,
            "Processing policy event"
        );

        match load_catalog() {
            Ok(_catalog) => {
                info!("Policy event received, catalog will be reloaded on next evaluation");
            }
            Err(e) => {
                warn!(error = %e, "Failed to reload catalog");
            }
        }
    }

    async fn process_scene_event(&mut self, scene_event: SceneEvent) {
        let bed_id = &scene_event.bed_id;

        info!(
            event_type = ?&scene_event.event_type,
            bed_id = %bed_id,
            "Processing scene event"
        );

        let categorized = self.rule_engine.evaluate(&scene_event, None).await;

        info!(
            category = ?categorized.category,
            bed_id = %bed_id,
            rule = ?categorized.rule_id,
            reason = %categorized.reason,
            "Event categorized"
        );

        if let Some(incident) = self.incident_manager.open_incident_for_bed(bed_id) {
            let incident_id = incident.id.clone();
            self.handle_existing_incident(&incident_id, &scene_event).await;
        } else if categorized.category == EventCategory::Alarm {
            self.create_new_incident(bed_id, &scene_event, &categorized).await;
        }

        if categorized.category != EventCategory::Off {
            self.publish_notification(bed_id, &scene_event, &categorized).await;
        }
    }

    async fn handle_existing_incident(&mut self, incident_id: &str, scene_event: &SceneEvent) {
        if let Err(e) = self.incident_manager.add_event(
            incident_id,
            IncidentEventType::SceneEvent,
            serde_json::to_value(scene_event).unwrap_or_default(),
        ) {
            warn!(error = %e, incident_id = incident_id, "Failed to add event to incident timeline");
        }

        if let Some(staff_info) = &scene_event.accompanied_by {
            let staff_id = &staff_info.staff_id;
            if let Some(incident) = self.incident_manager.get_incident(incident_id) {
                match incident.status {
                    IncidentStatus::WaitingForStaff => {
                        self.handle_staff_arrival(incident_id, staff_id).await;
                    }
                    IncidentStatus::StaffOnSite if scene_event.accompanied_by.is_none() => {
                        self.handle_staff_departure(incident_id, staff_id).await;
                    }
                    _ => {}
                }
            }
        }
    }

    async fn handle_staff_arrival(&mut self, incident_id: &str, staff_id: &str) {
        if let Err(e) = self.incident_manager.staff_arrived(incident_id, staff_id) {
            warn!(error = %e, "Failed to process staff arrival");
            return;
        }
        info!(incident_id = incident_id, staff_id = staff_id, "Staff arrived at incident");
        if let Err(e) = self.hub.patch_incident(incident_id, &PatchIncidentRequest {
            status: HubIncidentStatus::StaffOnSite,
            staff_id: Some(staff_id.to_string()),
        }).await {
            warn!(error = %e, "Failed to patch incident in Hub");
        }
    }

    async fn handle_staff_departure(&mut self, incident_id: &str, staff_id: &str) {
        if let Err(e) = self.incident_manager.staff_departed(incident_id, staff_id) {
            warn!(error = %e, "Failed to process staff departure");
            return;
        }
        info!(incident_id = incident_id, staff_id = staff_id, "Staff departed from incident");
        if let Err(e) = self.hub.patch_incident(incident_id, &PatchIncidentRequest {
            status: HubIncidentStatus::Closed,
            staff_id: None,
        }).await {
            warn!(error = %e, "Failed to patch incident in Hub");
        }
    }

    async fn create_new_incident(&mut self, bed_id: &str, scene_event: &SceneEvent, categorized: &CategorizedEvent) {
        let resident_id = scene_event.resident_id.clone();
        let rule_id = categorized.rule_id.clone().unwrap_or_default();

        let incident = match self.incident_manager.create_incident(
            bed_id,
            resident_id.as_deref(),
            &rule_id,
            scene_event,
        ) {
            Ok(incident) => incident,
            Err(e) => {
                error!(error = %e, bed_id = bed_id, "Failed to create incident");
                return;
            }
        };

        info!(incident_id = %incident.id, bed_id = bed_id, "New incident created");

        if let Err(e) = self.hub.create_incident(&CreateIncidentRequest {
            bed_id: bed_id.to_string(),
            resident_id: resident_id.clone(),
            preset: categorized.reason.clone(),
            status: HubIncidentStatus::CollectingEvidence,
        }).await {
            warn!(error = %e, "Failed to create incident in Hub");
        }

        if let Err(e) = self.hub.create_alert(&CreateAlertRequest {
            bed_id: bed_id.to_string(),
            resident_id,
            rule_id,
            level: AlertLevel::High,
            title: "Incident created".to_string(),
            detail: Some(format!("Incident for bed {}", bed_id)),
        }).await {
            warn!(error = %e, "Failed to create alert in Hub");
        }

        if let Err(e) = self.broker.publish_notif(
            categorized.category.as_str(),
            bed_id,
            scene_event.resident_id.as_deref(),
            scene_event,
        ).await {
            error!(error = %e, bed_id = bed_id, "Failed to publish notification event");
        }
    }

    async fn publish_notification(&self, bed_id: &str, scene_event: &SceneEvent, categorized: &CategorizedEvent) {
        if let Err(e) = self.broker.publish_notif(
            categorized.category.as_str(),
            bed_id,
            scene_event.resident_id.as_deref(),
            scene_event,
        ).await {
            error!(error = %e, bed_id = bed_id, "Failed to publish notification event");
        }
    }
}

fn load_catalog() -> Result<AlarmCatalog, SentinelError> {
    AlarmCatalog::load().map_err(|e| SentinelError::Catalog(e.to_string()))
}

#[tokio::main]
async fn main() -> Result<(), SentinelError> {
    mana_nats::init_tracing("info");

    let nats_url = std::env::var("NATS_URL")
        .unwrap_or_else(|_| "nats://localhost:4222".to_string());
    let hub_url = std::env::var("HUB_URL")
        .unwrap_or_else(|_| "http://localhost:8780".to_string());

    let _startup = tracing::info_span!("startup").entered();
    info!(nats = %nats_url, hub = %hub_url, "mana-sentinel arrancando");

    let catalog = load_catalog()?;
    info!("Alarm catalog loaded");

    let (broker, shutdown) = mana_nats::connect_nats(&nats_url).await?;
    let hub = HubClient::new(&hub_url);

    info!("connected to NATS");

    let mut engine = SentinelEngine::new(broker, hub, catalog);
    engine.run(shutdown).await?;

    Ok(())
}
