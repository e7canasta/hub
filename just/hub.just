# just/hub.just
# Ciclo de vida del binario mana-hub y su base SQLite.
# Se importa desde just/justfile; usa sus variables.

# Compila mana-hub y el CLI mana en release.
hub-build:
    cd {{hub_root}} && cargo build --release -p mana-hub -p mana-cli

# Arranca mana-hub en segundo plano si no corre ya.
hub-start:
    #!/usr/bin/env bash
    set -euo pipefail
    TD="$(cd {{hub_root}} && {{cargo_target_cmd}})/release"
    hub_bin="$TD/mana-hub"
    if [ ! -x "$hub_bin" ]; then
      echo "falta el binario, corre: just hub-build"
      exit 1
    fi
    if [ -f {{pid_file}} ] && kill -0 "$(cat {{pid_file}})" 2>/dev/null; then
      echo "mana-hub ya corre (pid $(cat {{pid_file}}))"
      exit 0
    fi
    # El hub resuelve rutas relativas (config/alarm-catalog.toml) desde el cwd,
    # asi que se arranca desde hub_root.
    cd {{hub_root}}
    MANA_HUB_DATABASE_URL="{{database_url}}" \
    API_PORT={{hub_port}} \
    API_HOST={{hub_host}} \
    MANA_HUB_SEED_DEMO={{seed_demo}} \
    RUST_LOG="{{rust_log}}" \
    nohup "$hub_bin" > {{log_file}} 2>&1 &
    echo "$!" > {{pid_file}}
    # Espera a que el puerto responda antes de declararlo listo.
    for i in $(seq 1 30); do
      if curl -fsS http://localhost:{{hub_port}}/health >/dev/null 2>&1; then
        echo "mana-hub arrancado en :{{hub_port}} (pid $(cat {{pid_file}})) -> {{log_file}}"
        exit 0
      fi
      sleep 0.5
    done
    echo "mana-hub no respondio en /health; revisar {{log_file}}"
    exit 1

# Detiene mana-hub con SIGTERM y limpia el pidfile.
hub-stop:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ ! -f {{pid_file}} ]; then
      echo "no hay pidfile, nada que detener"
      exit 0
    fi
    pid="$(cat {{pid_file}})"
    if kill -0 "$pid" 2>/dev/null; then
      kill "$pid"
      echo "SIGTERM enviado a $pid"
    else
      echo "pid $pid no estaba vivo"
    fi
    rm -f {{pid_file}}

# Reinicia el hub.
hub-restart: hub-stop hub-start

# Muestra pid y consulta /health.
hub-status:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -f {{pid_file}} ] && kill -0 "$(cat {{pid_file}})" 2>/dev/null; then
      echo "pid $(cat {{pid_file}}) vivo"
    else
      echo "mana-hub NO corre"
    fi
    echo "health: $(curl -fsS {{hub_url}}/health || echo FALLO)"
    echo "rutas:  $(curl -fsS {{hub_url}}/__hub/rutas || echo FALLO)"

# Borra la base SQLite (detiene el hub primero).
db-reset:
    just hub-stop
    rm -f "{{database_url}}" "{{database_url}}-wal" "{{database_url}}-shm"
    echo "base eliminada: {{database_url}}"

# Base fresca: borra y arranca el hub de nuevo.
db-fresh: db-reset hub-start

# Abre sqlite3 sobre la base del hub.
db-shell:
    sqlite3 "{{database_url}}"
