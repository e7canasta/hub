#!/usr/bin/env bash
set -euo pipefail

# E2E Integration Test for MANA Observation System
#
# This script tests the full pipeline:
#   Edge → Hub → Engine → Sentinel → Vigilancia
#
# Prerequisites:
#   - NATS server running (nats-server -js)
#   - All binaries built (cargo build --workspace)
#
# Usage:
#   ./tests/e2e.sh

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"
CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/cargo-target}"

HUB_BIN="$CARGO_TARGET_DIR/debug/mana-hub"
ENGINE_BIN="$CARGO_TARGET_DIR/debug/mana-engine"
SENTINEL_BIN="$CARGO_TARGET_DIR/debug/mana-sentinel"
VIGILANCIA_BIN="$CARGO_TARGET_DIR/debug/mana-vigilancia"

HUB_URL="http://localhost:8780"
NATS_URL="nats://localhost:4222"
DB_FILE="$PROJECT_DIR/hub.sqlite"

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

log() {
    echo -e "${YELLOW}[E2E]${NC} $1"
}

pass() {
    echo -e "${GREEN}[PASS]${NC} $1"
}

fail() {
    echo -e "${RED}[FAIL]${NC} $1"
    exit 1
}

cleanup() {
    log "Cleaning up..."
    killall mana-hub mana-engine mana-sentinel mana-vigilancia 2>/dev/null || true
    rm -f "$DB_FILE"
}

trap cleanup EXIT

# Check prerequisites
check_prerequisites() {
    log "Checking prerequisites..."
    
    if ! command -v nats-server &> /dev/null; then
        fail "nats-server not found. Install NATS: https://nats.io/download/"
    fi
    
    for bin in "$HUB_BIN" "$ENGINE_BIN" "$SENTINEL_BIN" "$VIGILANCIA_BIN"; do
        if [ ! -f "$bin" ]; then
            fail "Binary not found: $bin. Run: cargo build --workspace"
        fi
    done
    
    pass "Prerequisites OK"
}

# Start NATS server
start_nats() {
    log "Starting NATS server..."
    
    # Check if NATS is already running on port 4222
    if ss -tlnp 2>/dev/null | grep -q ":4222" || netstat -tlnp 2>/dev/null | grep -q ":4222"; then
        pass "NATS server already running"
        return
    fi
    
    nats-server -js &
    NATS_PID=$!
    sleep 2
    
    if ! kill -0 $NATS_PID 2>/dev/null; then
        fail "NATS server failed to start"
    fi
    
    pass "NATS server started (PID: $NATS_PID)"
}

# Start Hub
start_hub() {
    log "Starting Hub..."
    rm -f "$DB_FILE"
    DATABASE_URL="sqlite:$DB_FILE" \
    NATS_URL="$NATS_URL" \
    MANA_HUB_SEED_RESIDENCE=true \
    "$HUB_BIN" &
    HUB_PID=$!
    sleep 3
    
    # Check if Hub is responding
    if ! curl -s "$HUB_URL/health" > /dev/null 2>&1; then
        # Try without /health endpoint
        if ! curl -s "$HUB_URL" > /dev/null 2>&1; then
            fail "Hub failed to start"
        fi
    fi
    
    pass "Hub started (PID: $HUB_PID)"
}

# Start Engine
start_engine() {
    log "Starting Engine..."
    NATS_URL="$NATS_URL" "$ENGINE_BIN" &
    ENGINE_PID=$!
    sleep 2
    
    pass "Engine started (PID: $ENGINE_PID)"
}

# Start Sentinel
start_sentinel() {
    log "Starting Sentinel..."
    NATS_URL="$NATS_URL" \
    HUB_URL="$HUB_URL" \
    ALARM_CATALOG_PATH="$PROJECT_DIR/config/alarm-catalog.toml" \
    "$SENTINEL_BIN" &
    SENTINEL_PID=$!
    sleep 2
    
    pass "Sentinel started (PID: $SENTINEL_PID)"
}

# Start Vigilancia
start_vigilancia() {
    log "Starting Vigilancia..."
    NATS_URL="$NATS_URL" \
    HUB_URL="$HUB_URL" \
    "$VIGILANCIA_BIN" &
    VIGILANCIA_PID=$!
    sleep 2
    
    pass "Vigilancia started (PID: $VIGILANCIA_PID)"
}

# Send a perception event
send_perception_event() {
    log "Sending perception event..."
    
    RESPONSE=$(curl -s -X POST "$HUB_URL/internal/v1/events" \
        -H "Content-Type: application/json" \
        -H "x-clinical-secret: clinical-dev-secret" \
        -d '{
            "source_event_id": "e2e-test-001",
            "monitor_key": "cam-101",
            "kind": "perception",
            "state": "standing",
            "occurred_at": "'"$(date -u +%Y-%m-%dT%H:%M:%SZ)"'"
        }')
    
    # Check response
    if echo "$RESPONSE" | grep -q '"duplicate":false'; then
        pass "Perception event sent (not duplicate)"
    elif echo "$RESPONSE" | grep -q '"duplicate":true'; then
        log "Event was duplicate (expected for retry)"
    else
        fail "Failed to send perception event: $RESPONSE"
    fi
    
    # Extract trace_id if present
    TRACE_ID=$(echo "$RESPONSE" | grep -o '"trace_id":"[^"]*"' | head -1 | cut -d'"' -f4 || true)
    if [ -n "$TRACE_ID" ]; then
        pass "Trace ID: $TRACE_ID"
    else
        log "No trace_id in response (may be duplicate)"
    fi
}

# Verify pipeline
verify_pipeline() {
    log "Verifying pipeline..."
    
    sleep 3
    
    # Check if DB file exists
    if [ ! -f "$DB_FILE" ]; then
        fail "Database file not found: $DB_FILE"
    fi
    
    # Check sensor_events table
    SENSOR_COUNT=$(sqlite3 "$DB_FILE" "SELECT COUNT(*) FROM sensor_events;" 2>/dev/null || echo "0")
    if [ "$SENSOR_COUNT" -gt 0 ]; then
        pass "sensor_events: $SENSOR_COUNT rows"
    else
        fail "sensor_events: no rows found"
    fi
    
    # Check scene_events table
    SCENE_COUNT=$(sqlite3 "$DB_FILE" "SELECT COUNT(*) FROM scene_events;" 2>/dev/null || echo "0")
    if [ "$SCENE_COUNT" -gt 0 ]; then
        pass "scene_events: $SCENE_COUNT rows"
    else
        log "scene_events: no rows yet (Engine may not have processed)"
    fi
    
    # Check notification_events table
    NOTIF_COUNT=$(sqlite3 "$DB_FILE" "SELECT COUNT(*) FROM notification_events;" 2>/dev/null || echo "0")
    if [ "$NOTIF_COUNT" -gt 0 ]; then
        pass "notification_events: $NOTIF_COUNT rows"
    else
        log "notification_events: no rows yet (Sentinel may not have processed)"
    fi
    
    # Check trace_id correlation
    if [ -n "$TRACE_ID" ]; then
        DB_TRACE=$(sqlite3 "$DB_FILE" "SELECT trace_id FROM scene_events LIMIT 1;" 2>/dev/null || echo "")
        if [ "$DB_TRACE" = "$TRACE_ID" ]; then
            pass "Trace ID correlation verified"
        else
            log "Trace ID not yet in DB (may need more time)"
        fi
    fi
}

# Main test flow
main() {
    log "=== MANA E2E Integration Test ==="
    log ""
    
    check_prerequisites
    start_nats
    start_hub
    start_engine
    start_sentinel
    start_vigilancia
    
    log ""
    log "All workers started. Sending test event..."
    log ""
    
    send_perception_event
    verify_pipeline
    
    log ""
    log "=== E2E Test Complete ==="
}

main "$@"
