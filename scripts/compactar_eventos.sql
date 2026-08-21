-- Compacta el log JSONL de eventos del canal engine<->hub a Parquet y lo
-- registra en una base DuckDB para analitica / auditoria de event-sourcing.
--
-- Uso (donde DuckDB este disponible, p.ej. CI o prod):
--   duckdb mana_engine_events.db < scripts/compactar_eventos.sql
--   # o bien, solo generar el Parquet:
--   duckdb -c ".read scripts/compactar_eventos.sql"
--
-- El log lo produce mana-engine cuando existe MANA_ENGINE_EVENT_LOG=<path>:
-- cada linea es {ts, dir, kind, payload}, donde:
--   dir=in  -> lo que Hub empuja al engine (EngineEvent: detector/tick).
--              - detector: lleva resident_id, bed_id y el state (p.ej.
--                laying_in_bed / standing). Es la entrada que dispara evaluar.
--              - tick: pulso de barrido del reloj; NO lleva resident_id/bed_id
--                (es un scan global), por eso no entra en la timeline por escena.
--   dir=out -> lo que el engine emite (SceneEvent) y Hub materializa: los
--              CAMBIOS DE ESCENA (decisiones), con disparo (evento/barrido),
--              from_state -> to_state y la lista de alertas. Es el artefacto
--              que se audita.
-- El campo top-level `ts` es epoch-ms (entero) y es la clave de orden.
-- El `payload` se lee como STRUCT, no JSON: se accede por campo y se desanida
-- `payload.alerts` con UNNEST(... AS t(a)).
--
-- Para apuntar a otro archivo, editar 'engine-events.jsonl' abajo.

-- 1) Cargar el JSONL combinado (una linea por evento).
CREATE OR REPLACE TABLE eventos AS
SELECT ts, dir, kind, payload
FROM read_json_auto('engine-events.jsonl');

-- 2) Compactar a Parquet (zstd): formato columnar eficiente para analitica.
COPY (SELECT * FROM eventos)
    TO 'engine-events.parquet' (FORMAT PARQUET, COMPRESSION ZSTD);

-- 3) Registrar el Parquet como tabla consultable (idempotente).
CREATE OR REPLACE TABLE eventos AS
SELECT * FROM read_parquet('engine-events.parquet');

-- 4) Proyectar los dos streams por separado.
CREATE OR REPLACE TABLE eventos_in      AS SELECT * FROM eventos WHERE dir = 'in';
CREATE OR REPLACE TABLE cambios_escena  AS SELECT * FROM eventos WHERE dir = 'out';

-- 5) Tabla aplanada de alertas emitidas: el "hecho" de event-sourcing.
CREATE OR REPLACE TABLE alertas AS
SELECT
    e.ts,
    to_timestamp(e.ts::DOUBLE / 1000) AS momento,
    e.payload.resident_id             AS residente,
    e.payload.bed_id                  AS cama,
    e.payload.disparo                 AS disparo,
    a.rule_id                         AS rule_id,
    a.level                           AS level,
    a.evidence_kind                   AS evidence_kind,
    e.payload.from_state              AS desde,
    e.payload.to_state                AS hasta
FROM cambios_escena e, UNNEST(e.payload.alerts) AS t(a);

-- 6) Timeline por escena: el engine discrimina por CAMA (su stream natural),
--    no por residente. La cama es la identidad de la escena; el residente es un
--    atributo de ese momento y se puede cortar despues (GROUP BY resident_id).
--    Solo entran detector (entrada) y scene (cambio); los tick son scan global
--    (no llevan cama) y quedan fuera.
CREATE OR REPLACE VIEW timeline_escena AS
SELECT
    ts,
    to_timestamp(ts::DOUBLE / 1000)   AS momento,
    payload.bed_id                    AS cama,
    payload.resident_id               AS residente,
    dir,
    kind,
    payload.disparo                  AS disparo,
    payload.from_state               AS desde,
    payload.to_state                 AS hasta,
    (SELECT list(a.rule_id ORDER BY a.rule_id)
     FROM UNNEST(payload.alerts) AS t(a)) AS reglas
FROM eventos
WHERE payload.bed_id IS NOT NULL
ORDER BY cama, ts;

-- 7) Analitica de ejemplo.

-- Volumen por direccion y tipo de evento.
SELECT dir, kind, count(*) AS n
FROM eventos
GROUP BY dir, kind
ORDER BY dir, kind;

-- Timeline de cada escena (orden cronologico).
SELECT * FROM timeline_escena;

-- Resumen por cama (escena): ventana temporal y conteos.
SELECT
    cama,
    max(residente)                                          AS residente,
    min(momento)                                            AS primer_evento,
    max(momento)                                            AS ultimo_evento,
    count(*) FILTER (WHERE dir = 'in')                       AS entradas,
    count(*) FILTER (WHERE dir = 'out')                      AS cambios,
    count(*) FILTER (WHERE disparo = 'barrido')              AS cambios_por_reloj,
    count(*) FILTER (WHERE reglas IS NOT NULL)               AS con_alerta
FROM timeline_escena
GROUP BY cama
ORDER BY cama;

-- Permanencias detectadas por el reloj (Disparo::Barrido / dwell_window).
SELECT count(*) AS permanencias_por_reloj
FROM eventos
WHERE dir = 'out'
  AND payload.disparo = 'barrido';
