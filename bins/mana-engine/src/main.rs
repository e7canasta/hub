use std::sync::Arc;

use mana_engine_v2::DigitalTwin;
use mana_engine_worker::EngineWorker;
use tokio::sync::RwLock;
use tracing::info_span;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    mana_nats::init_tracing("info");

    let nats_url = std::env::var("NATS_URL")
        .unwrap_or_else(|_| "nats://localhost:4222".to_string());

    let _startup = info_span!("startup").entered();
    tracing::info!(nats = %nats_url, "mana-engine arrancando");

    let (broker, shutdown) = mana_nats::connect_nats(&nats_url).await?;
    let twin = Arc::new(RwLock::new(DigitalTwin::new()));

    tracing::info!("connected to NATS");

    let worker = EngineWorker::new(broker, twin);
    worker.run(shutdown).await?;

    Ok(())
}
