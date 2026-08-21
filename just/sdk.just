# just/sdk.just
# Trabajo con el SDK: escenas del runner y el CLI mana.
# El ciclo completo recorre el dominio en el orden del roadmap:
# identidad -> residencia -> poblacion -> cobertura -> cuidado ->
# historia -> politica -> vigilancia -> observacion.

# Valida una escena sin ejecutarla.
sdk-scene-validate file:
    "$(cd {{hub_root}} && {{cargo_target_cmd}})/release/mana-hub" scene validate --file={{file}}

# Carga/ejecuta una escena contra el hub.
sdk-scene-load file:
    "$(cd {{hub_root}} && {{cargo_target_cmd}})/release/mana-hub" scene load --file={{file}} --base-url={{hub_url}}

# Ejecuta el CLI mana con argumentos libres.
#   just sdk-cli identidad me
#   just sdk-cli observacion reporte
sdk-cli *args:
    MANA_HUB_URL={{hub_url}} "$(cd {{hub_root}} && {{cargo_target_cmd}})/release/mana-hub" {{args}}

# Corre el ciclo completo de dominio en orden, contra el hub activo.
ciclo:
    #!/usr/bin/env bash
    set -euo pipefail
    TD="$(cd {{hub_root}} && {{cargo_target_cmd}})/release"
    cli="$TD/mana-cli"
    url="{{hub_url}}"
    scenes="{{scenes_dir}}"
    echo "== ciclo de dominio (escenas blueprint) =="
    "$cli" scene load --file="$scenes/identidad-smoke.json"      --base-url="$url"
    "$cli" scene load --file="$scenes/residencia-blueprint.json" --base-url="$url"
    "$cli" scene load --file="$scenes/streams-blueprint.json"    --base-url="$url"
    "$cli" scene load --file="$scenes/poblacion-blueprint.json"  --base-url="$url"
    "$cli" scene load --file="$scenes/cobertura-blueprint.json"  --base-url="$url"
    "$cli" scene load --file="$scenes/cuidado-blueprint.json"    --base-url="$url"
    "$cli" scene load --file="$scenes/historia-blueprint.json"   --base-url="$url"
    "$cli" scene load --file="$scenes/politica-blueprint.json"   --base-url="$url"
    "$cli" scene load --file="$scenes/vigilancia-blueprint.json" --base-url="$url"
    "$cli" scene load --file="$scenes/observacion-blueprint.json" --base-url="$url"
    echo "== ciclo completo =="

# Regresion completa: cada escena sobre su propia base fresca. Aisla los
# asserts de listas globales (profiles.0, alerts.length) que colisionan si se
# corre todo sobre una sola base. Es el metodo correcto para el "gate" de
# regresion (11/11 sobre base limpia por escena).
regression:
    #!/usr/bin/env bash
    set -uo pipefail
    TD="$(cd {{hub_root}} && {{cargo_target_cmd}})/release"
    cli="$TD/mana-cli"
    url="{{hub_url}}"
    scenes="{{scenes_dir}}"
    scenes_list=(identidad-smoke residencia-blueprint streams-blueprint poblacion-blueprint cobertura-blueprint cuidado-blueprint historia-blueprint politica-blueprint vigilancia-blueprint observacion-blueprint motores-alarmas-blueprint motores-alarmas-reloj manantial-blueprint)
    pass=0; fail=0
    for s in "${scenes_list[@]}"; do
      just db-fresh >/dev/null 2>&1
      if "$cli" scene load --file="$scenes/$s.json" --base-url="$url" >/tmp/reg-"$s".log 2>&1; then
        echo "PASS  $s"; pass=$((pass+1))
      else
        echo "FAIL  $s"; fail=$((fail+1))
        grep -i "assert\|esperaba\|obtuvo\|status" /tmp/reg-"$s".log | head -3
      fi
    done
    echo "----"
    echo "PASS=$pass FAIL=$fail"

# Base fresca y ciclo completo de una sola vez (demo secuencial, una sola base).
ciclo-fresco: db-fresh ciclo
