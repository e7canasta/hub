use std::{net::SocketAddr, sync::Arc};

use mana_app::AppState;
use mana_http::{
    audit_handlers, build_router_with_handlers, cobertura_handlers, cuidado_handlers,
    engine_handlers, historia_handlers, identity_handlers, internal_handlers,
    observation_handlers, poblacion_handlers, politica_handlers, residence_handlers,
    streams_handlers, vigilancia_handlers, HubConfig,
};
use mana_nats::topics::{consumers, topics};
use thiserror::Error;
use tokio::net::TcpListener;
use tracing::{info, info_span, warn};

#[derive(Debug, Error)]
enum HubError {
    #[error("config: {0}")]
    Config(String),
    #[error("database: {0}")]
    Database(String),
    #[error("nats: {0}")]
    Nats(String),
    #[error("http: {0}")]
    Http(String),
    #[error("seed: {0}")]
    Seed(String),
    #[error("persist: {0}")]
    Persist(String),
}

impl From<mana_app::AppFailure> for HubError {
    fn from(e: mana_app::AppFailure) -> Self {
        Self::Seed(e.to_string())
    }
}

impl From<mana_http::ConfigError> for HubError {
    fn from(e: mana_http::ConfigError) -> Self {
        Self::Config(e.to_string())
    }
}

impl From<mana_app::AppInitError> for HubError {
    fn from(e: mana_app::AppInitError) -> Self {
        Self::Database(e.to_string())
    }
}

impl From<mana_http::HubError> for HubError {
    fn from(e: mana_http::HubError) -> Self {
        Self::Http(e.to_string())
    }
}

impl From<mana_nats::NatsError> for HubError {
    fn from(e: mana_nats::NatsError) -> Self {
        Self::Nats(e.to_string())
    }
}

impl From<std::io::Error> for HubError {
    fn from(e: std::io::Error) -> Self {
        Self::Http(e.to_string())
    }
}

#[tokio::main]
async fn main() -> Result<(), HubError> {
    mana_nats::init_tracing("info");

    let config = HubConfig::from_env()?;
    let database_url =
        std::env::var("MANA_HUB_DATABASE_URL").unwrap_or_else(|_| "hub.sqlite".to_owned());
    let nats_url = std::env::var("NATS_URL").ok();
    let seed_demo = seed_demo_enabled();
    let seed_residence = seed_residence_enabled();

    if let Some(ref token) = config.server_token {
        mana_app::identidad::set_server_token(token.clone());
        info!("server-to-server token configurado");
    }

    let _startup = info_span!("startup").entered();
    info!(
        port = %config.port,
        host = %config.host,
        database = %database_url,
        nats = nats_url.as_deref().unwrap_or("none"),
        seed_demo,
        seed_residence,
        "mana-hub arrancando"
    );

    let state = std::sync::Arc::new(if let Some(ref url) = nats_url {
        AppState::with_nats(&database_url, url).await?
    } else {
        AppState::new(&database_url)?
    });

    if let Some(broker) = state.nats() {
        {
            let broker = broker.clone();
            let state_clone = state.clone();
            tokio::spawn(async move {
                if let Err(e) = run_scene_subscriber(broker, state_clone).await {
                    warn!(error = %e, "scene subscriber failed");
                }
            });
            info!("evt_scene subscriber iniciado");
        }

        {
            let broker = broker.clone();
            let state_clone = state.clone();
            tokio::spawn(async move {
                if let Err(e) = run_notif_subscriber(broker, state_clone).await {
                    warn!(error = %e, "notif subscriber failed");
                }
            });
            info!("evt_notif subscriber iniciado");
        }
    }

    if seed_demo {
        state.seed_demo()?;
        info!("usuarios demo sembrados");
    }
    if seed_residence {
        state.seed_demo_residence()?;
        info!("residencia demo sembrada");
    }

    let mut handlers = identity_handlers(state.clone());
    handlers.extend(audit_handlers(state.clone()));
    handlers.extend(residence_handlers(state.clone()));
    handlers.extend(poblacion_handlers(state.clone()));
    handlers.extend(cobertura_handlers(state.clone()));
    handlers.extend(cuidado_handlers(state.clone()));
    handlers.extend(historia_handlers(state.clone()));
    handlers.extend(politica_handlers(state.clone()));
    handlers.extend(vigilancia_handlers(state.clone()));
    handlers.extend(observation_handlers(state.clone()));
    handlers.extend(streams_handlers(state.clone()));
    handlers.extend(internal_handlers(state.clone()));
    handlers.extend(engine_handlers(state));

    let listener = TcpListener::bind((config.host.as_str(), config.port)).await?;
    let address = listener.local_addr()?;
    let app = build_router_with_handlers(config, handlers)?;

    drop(_startup);
    info!(%address, "mana-hub escuchando");

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

async fn run_scene_subscriber(
    broker: mana_nats::SharedBroker,
    state: Arc<AppState>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut subscriber = broker
        .subscribe_scene(consumers::HUB_SCENE)
        .await?;

    info!("subscribed to {}", topics::EVT_SCENE);

    while let Some(scene_event) = subscriber.next().await {
        info!(
            event_type = ?&scene_event.event_type,
            bed_id = %scene_event.bed_id,
            "received scene event"
        );

        let pool = state.pool();
        let event = scene_event.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|e| {
                HubError::Persist(format!("Failed to get DB connection: {}", e))
            })?;
            mana_observation::persist_scene_event(&mut conn, &event).map_err(|e| {
                HubError::Persist(format!("Failed to persist scene event: {}", e))
            })
        })
        .await
        .map_err(|e| HubError::Persist(format!("Task join error: {}", e)))?
        .map_err(|e| HubError::Persist(format!("Persist error: {}", e)))?;
    }

    Ok(())
}

async fn run_notif_subscriber(
    broker: mana_nats::SharedBroker,
    state: Arc<AppState>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut subscriber = broker
        .subscribe_notif(consumers::HUB_NOTIF)
        .await?;

    info!("subscribed to {}", topics::EVT_NOTIF);

    while let Some(notification) = subscriber.next().await {
        info!(
            category = %notification.category,
            bed_id = %notification.bed_id,
            "received notification"
        );

        let pool = state.pool();
        let notif = notification.clone();
        let notif_id = format!("notif-{}", uuid::Uuid::new_v4());
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|e| {
                HubError::Persist(format!("Failed to get DB connection: {}", e))
            })?;
            mana_observation::persist_notification_event(
                &mut conn,
                &notif_id,
                &notif.category,
                &notif.bed_id,
                notif.resident_id.as_deref(),
                &notif.event_type,
                &notif.timestamp,
                notif.rule_id.as_deref(),
                notif.risk_level.as_deref(),
                &serde_json::to_string(&notif).unwrap_or_default(),
            ).map_err(|e| {
                HubError::Persist(format!("Failed to persist notification: {}", e))
            })
        })
        .await
        .map_err(|e| HubError::Persist(format!("Task join error: {}", e)))?
        .map_err(|e| HubError::Persist(format!("Persist error: {}", e)))?;
    }

    Ok(())
}

fn seed_residence_enabled() -> bool {
    flag("MANA_HUB_SEED_RESIDENCE")
}

fn seed_demo_enabled() -> bool {
    flag("MANA_HUB_SEED_DEMO")
}

fn flag(var: &str) -> bool {
    std::env::var(var)
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false)
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};

        let mut terminate = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }

    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }

    info!("Shutdown signal received");
}
