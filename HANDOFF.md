# Handoff para la proxima sesion

Este archivo permite continuar la implementacion sin volver a recorrer todo el
repositorio ni reabrir decisiones ya tomadas.

## 1. Objetivo del usuario

Construir dentro de `hub/` un system of record nuevo en Rust, modular y capaz de
crecer por bounded contexts. La base SQLite es nueva: no hay datos de
produccion que preservar ni migracion de filas del Node.

La API publica se conserva cuando su semantica es clara porque ya existe un
cliente React/TanStack real. El modelo interno de datos no se copia si tiene
defectos. Un cambio de contrato se hace junto con el cliente, los schemas, las
escenas y los tests.

El usuario quiere una implementacion pragmatica, no una nueva ronda de

## 2. Regla de fuentes

### Autoridad del hub

Estos archivos dentro de `hub/` son la autoridad de diseno:

- `docs/roadmap.md`: orden y criterios de salida.
- `docs/arquitectura/memoria-diseno.md`: capas, dependencias y reglas de
  arquitectura.
- `docs/contextos/README.md`: indice y ownership.
- `docs/contextos/ctx-*.md`: modelo de cada bounded context.
- `docs/contextos/observacion.md`: evidencia y proyecciones de sensores.
- `docs/contextos/plataforma.md`: configuracion tipada del proceso.
- `docs/contextos/ownership.toml`: ownership machine-readable de 32 tablas.
- `docs/contrato/openapi.yaml`: contrato manual actual. Hoy cubre health e
  identidad; crece fase a fase.
- `docs/contrato/README.md`: reglas de contrato.
- `rutas.toml`: estado runtime de migracion de rutas.
- `docs/funcional/north-star.md`: separacion por funcionalidad, dominio y
  bounded context para hacer crecer el Registro.
- `docs/funcional/casos-uso/`: casos de uso funcionales actualmente activos por
  bounded context.
- `docs/funcional/modelo-dominio/`: mapeo por contexto entre dominio, casos de
  uso y modelo de datos.

### Referencias externas

- `api/`: comportamiento anterior y reglas que vale la pena verificar.
- `packages/api-client/`: operaciones que consumen las aplicaciones.
- `packages/contracts/`: schemas TypeScript que validan respuestas.
- `scenes/`: recorridos y datos reproducibles.
- `api/seed-data/`: datos demo y usuarios.

Estas referencias no mandan sobre el modelo interno. El Node no es la
especificacion de dominio.

### Lo que no se debe usar como autoridad

No reabrir ni copiar decisiones del arbol `project/`. Ese arbol contiene una
propuesta anterior con decisiones que el usuario no comparte. El material
copiado en `hub/docs/archivo/` es historico.

## 3. Estado actual

### Ya hecho

- Existe el workspace Cargo en `hub/`.
- Existen los crates stub de `mana-kernel`, `mana-wire`, `mana-app`,
  `mana-http`, `mana-ingest` y los nueve `ctx-*`.
- `mana-http` ya funciona como puerta/proxy y lee `rutas.toml`.
- `xtask verificar-contextos` ya verifica que ningun `ctx-*` dependa de otro
  `ctx-*`.
- Se escribio el roadmap, la memoria de diseno, los modelos por contexto y el
  contrato inicial dentro de `hub/`.
- Se actualizo `hub/README.md` para apuntar a la documentacion nueva y dejar
  claro que OpenAPI no se genera desde Rust.
- Se actualizo la plantilla de contexto.
- Se implemento el primer slice de `ctx-identidad`: dominio, Argon2id,
  sesiones bearer, capabilities, store Diesel y migraciones SQLite.
- Se implementaron los DTOs manuales de `mana-wire` y los casos de uso de
  `mana-app`.
- `mana-http` ya registra handlers Rust para login, me, logout, usuarios y
  auditoria.
- `mana-app` y `mana-http` tienen composicion pequena y modulos separados por
  contexto/responsabilidad; identidad vive en `identidad.rs`/`identity.rs`.
- El contrato OpenAPI tiene un agregador y specs autocontenidas en
  `docs/contrato/modulos/`.
- `mana-sdk` contiene el cliente Rust y el runner declarativo de escenas por
  contexto; tambien expone auditoria y
  `scenes/identidad-smoke.json` prueba identidad + auditoria end-to-end, y
  `scenes/residencia-blueprint.json` cubre RES-01..RES-08 (requiere base
  fresca por los casos de duplicado).
- `mana-cli` provee el binario `mana` con comandos por dominio (identidad,
  auditoria, residencia, escenas), sesion en `~/.mana/token` (0600) y vistas
  dedicadas como el grid ASCII del planograma.
- `ctx-auditoria` ya posee dominio append-only, store Diesel, migracion `0002_audit`
  y filtros con limite de servidor.
- `mana-storage` centraliza el pool SQLite, PRAGMAs, conexiones y runner generico
  de migraciones; los contextos siguen siendo duenos de sus migraciones.
- `ctx-residencia` tiene implementado el slice F2.1 de facilities, wings, rooms y
  beds: dominio, newtypes distintos para `StreamKey`/`MonitorKey`, store Diesel,
  migracion `0003_residencia`, unicidad activa y validacion de padres retirados.
- `ctx-residencia` tambien posee planograma y regiones de privacidad
  (migracion `0004_residencia_api`): guardado por reemplazo de version activa,
  validacion de coordenadas normalizadas y maximo de 8 regiones.
- `mana-app`, `mana-http` y `mana-sdk` ya tienen commands, read models, handlers y
  cliente para ese slice. El handler tiene un test HTTP Rust con una tabla de
  rutas Rust aislada.
- Las 18 rutas de residencia de `rutas.toml` ya sirven desde Rust (`sirve =
"rust"`), incluidos `GET/PUT /wings/:wingId/planogram`,
  `GET/PUT /rooms/:roomId/privacy-regions` y `GET /beds` (read model de cama con
  ubicacion). `GET /wings` agrega `bed_count`. Node sigue sirviendo cobertura
  (turnos, grupos de staff, cobertura), vigilia, poblacion y el resto de los
  contextos pendientes.
- `mana-app` coordina identidad y auditoria en la misma transaccion SQLite para
  `user.created` y `user.updated`; el read model enriquece `actor_name`.
- `mana-http` registra `GET /api/v1/audit-log` en Rust y `mana-wire` mantiene sus
  DTOs manuales.
- `mana-hub` construye SQLite y ejecuta migraciones; si `MANA_HUB_SEED_DEMO` es
  `1`, `true` o `yes`, tambien siembra usuarios demo.
- `rutas.toml` migro siete rutas de identidad, una de auditoria, las
  dieciocho de residencia y ocho de poblacion a `sirve = "rust"` (33 en total).
- Hay pruebas de dominio, store, app, router, login end-to-end y rate limit.
- El fallback Node puede leer sesiones Rust en modo solo lectura durante la
  migracion, para que una ruta Node mantenga la identidad del bearer.
- Mientras queden mutaciones Node, `api/platform.js` conserva la auditoria local
  y replica la misma entrada en el `audit_log` Rust cuando
  `MANA_HUB_DATABASE_URL` apunta al hub; en rollback Node sigue leyendo su copia.
- `ctx-poblacion` implementa el slice F3: residentes (padron + ciclo de vida),
  asignaciones residente-cama (agregado de asociacion) y atributos con
  provenance. Dominio puro, store Diesel, migraciones `0005_poblacion` y
  `0006_poblacion_api` (indices parciales unicos `WHERE ends_at IS NULL`).
  17 tests de dominio/persistencia incluyendo concurrencia.
- Las 8 rutas de poblacion de `rutas.toml` ya sirven desde Rust:
  `residents.list.get`, `residents.detail.get`, `residents.create.post`,
  `residents.update.patch`, `residents.discharge.post`,
  `residents.assignments.get`, `residents.assignments.create.post`,
  `beds.assignment.delete`.
- `mana-app/poblacion.rs` orquesta la saga transaccional de asignaciones
  (Poblacion + Residencia + Auditoria en la misma conexion). El error mapping
  distingue 409 (Conflict/FreeBed/AlreadyDischarged/AlreadyClosed) de 422
  (validacion).
- `mana-sdk` tiene el cliente (`poblacion.rs`) y 9 acciones de poblacion en
  el runner de escenas. `scenes/poblacion-blueprint.json` prueba el flujo
  end-to-end completo (28 pasos).
- `mana-cli` tiene el dominio `poblacion` con 6 verbos: residentes, residente,
  alta, asignar, liberar, egreso.
- El contrato OpenAPI incluye `docs/contrato/modulos/poblacion.yaml` (8 paths,
  schemas y errores).
- F8 observacion, F9 retiro de Node y F10 reconciliacion del contrato estan
  completos: 86 rutas Rust, 0 Node, OpenAPI sin rutas sin documentar.
- F11.0 politica clinica y F11.1 motor de alarmas estan completos.
- `mana-motores` contiene el catalogo puro, recomendacion y evaluacion de
  alarmas. No depende de Diesel, `mana-storage`, Observacion ni ningun `ctx-*`.
- `mana-motores::decidir` contiene autopilot: evidencia minima, cooldown,
  subida automatica, bajada propuesta y skip explicable. `mana-app` lo conecta
  al calculo de recomendacion y persiste solo `Apply` con actor `autopilot`.
- `GET /api/v1/alarm-presets` expone el envelope completo por residente:
  residente, perfil, reglas efectivas, recomendacion y `autopilot_decision`.
  Las respuestas de perfil conservan `preset` como forma legado y agregan
  `profile` para el contrato actual.
- `mana-app` conserva la hidratacion, el lazo transaccional y la traduccion a
  `ctx-vigilancia`; los contextos siguen siendo dueños de sus datos.
- Specs de producto: `docs/especificacion/motores/`. Demos:
  `cargo run -p mana-motores --example recomendacion`, `alarmas` y `autopilot`.
- Escena: `crates/mana-sdk/scenes/motores-alarmas-blueprint.json` pasa contra
  un hub real.
- 209 tests en el workspace, clippy 0 warnings, fmt clean, xtask OK.

### Todavia no hecho

- Implementar el scheduler durable de F11.2 para permanencias, entregas y
  escalamiento.
- Evaluar NATS y Parquet/DuckDB solo despues de medir el lazo local.

El siguiente objetivo de codigo es F11.2, el reloj. No mezclarlo con la extraccion
de autopilot ni con infraestructura de transporte.

## 4. Estado del worktree

El root conserva cambios previos del usuario y otros trabajos. El workspace
`hub/` tiene los cortes anteriores, `mana-storage` y el slice F2.1 de
residencia; no mezclar cambios no relacionados.

Reglas para la proxima sesion:

- No ejecutar `git reset`, `git checkout`, `git clean` ni comandos destructivos.
- No revertir cambios del root.
- No hacer commit ni push salvo pedido explicito.
- No asumir que un archivo no trackeado es descartable.
- Trabajar dentro de `hub/` y tocar el cliente solo cuando el contrato o una
  prueba lo exija.

## 5. Arquitectura fijada

### Modular monolith primero

Los bounded contexts son crates separados dentro de un unico `mana-hub`.
No son microservicios por tabla. Esto conserva transacciones SQLite atomicas,
operacion simple en edge y limites verificables por Cargo.

Separar procesos solo cuando haya una razon de ciclo de vida, carga, runtime,
retencion o fallo independiente. Los candidatos futuros son observacion,
Parquet/DuckDB, NATS y workers temporales.

### Capas

```text
axum handler
    -> mana-http       transporte y mapeo wire
    -> mana-app        casos de uso, transacciones y cruces
    -> ctx-*/lib.rs    casos de uso de un contexto
       -> domain       invariantes puras
       -> store        Diesel, filas y mapeos
```

Reglas:

1. `mana-http` no hace negocio ni toca SQLite.
2. `mana-app` es el unico lugar que puede importar mas de un `ctx-*`.
3. Un `ctx-*` no importa otro `ctx-*`.
4. `mana-kernel` contiene IDs, tiempo y errores transversales, no negocio.
5. `mana-wire` contiene DTOs del contrato, no dominio ni filas. `mana-app` no
   depende de `mana-wire`; `mana-http` mapea wire a commands/views de aplicacion.
6. Las filas Diesel nunca salen de su crate.
7. `mana-app/src/lib.rs` y `mana-http/src/lib.rs` son compositores. Cada contexto
   migrado agrega su modulo de casos de uso y su modulo de transporte; no se crean
   stubs vacios para rutas que aun sirve Node.
8. Traits solo en puertos reales: reloj, IDs, auditoria, transporte o seams de
   test. No crear un trait por cada servicio por costumbre.

### Tipos

Hay cuatro poblaciones separadas:

- Dominio: tipos puros e invariantes en `ctx-*/domain`.
- Wire: DTOs manuales en `mana-wire`, alineados con OpenAPI.
- Fila: structs privadas de Diesel en `ctx-*/store`.
- Read models: composiciones de `mana-app` para las pantallas.

No usar `utoipa`, `ts-rs` ni `schemars`. No generar tipos TypeScript desde Rust.
OpenAPI es un contrato manual e independiente.

### Persistencia

- Una sola SQLite para el Registro.
- Cada contexto posee sus tablas y sus migraciones.
- Foreign keys solo hacia tablas del mismo contexto.
- Referencias entre contextos son IDs opacos y se validan mediante puertos en
  `mana-app` dentro de la misma transaccion.
- Diesel es sync. La frontera async/sync se cruza una vez con
  `spawn_blocking` y un pool `r2d2`.
- `mana-storage` es la unica infraestructura compartida que conoce pool, PRAGMAs
  y ejecucion generica de migraciones; cada `ctx-*` conserva sus filas y sus
  migraciones embebidas.
- Pragmas: `foreign_keys=ON`, `journal_mode=WAL`, `busy_timeout` y
  `synchronous=NORMAL`.
- Las migraciones Diesel comparten la tabla global de versiones de SQLite; cada
  contexto usa una version numerica unica (`0001_identity`, `0002_audit`, ...).
- JSON solo para payload crudo, metadata de auditoria o parametros realmente
  catalog-driven. No usar blobs para residentes, asignaciones o estados que
  deben consultarse.

## 6. Ownership de datos

El mapa completo esta en `docs/contextos/ownership.toml`.

| Owner            | Tablas                                                                                                        |
| ---------------- | ------------------------------------------------------------------------------------------------------------- |
| `ctx-identidad`  | `users`, `auth_sessions`                                                                                      |
| `ctx-auditoria`  | `audit_log`                                                                                                   |
| `ctx-residencia` | `facilities`, `wings`, `rooms`, `beds`, `planogram_placements`, `room_privacy_regions`                        |
| `ctx-poblacion`  | `residents`, `resident_bed_assignments`, `resident_attributes`                                                |
| `ctx-cobertura`  | `staff_groups`, `staff_group_members`, `facility_shifts`, `unit_shift_coverages`                              |
| `ctx-cuidado`    | `rounds`, `round_tasks`, `care_notes`                                                                         |
| `ctx-historia`   | `incident_detections`, `incident_reviews`                                                                     |
| `ctx-politica`   | `alarm_profile_versions`                                                                                      |
| `ctx-vigilancia` | `alerts`, `alert_transitions`, `alert_escalations`, `notification_deliveries`, `notification_delivery_events` |
| `observacion`    | `sensor_events`, `current_bed_states`, `sleep_summaries`, `mobility_summaries`, `bathroom_summaries`          |

No crear `system_parameters(key, value_json)` generico. La configuracion de
proceso es tipada por structs, variables de entorno y TOML versionado.

## 7. Contrato HTTP

El archivo actual es `docs/contrato/openapi.yaml`.

### Principios

- OpenAPI se escribe a mano y se versiona.
- Rust y TypeScript son consumidores independientes.
- El cliente existente se actualiza junto con cambios de contrato.
- Los cambios internos de SQLite no deben romper la API.
- La ruta publica es `/api/v1`.
- IDs publicos son strings opacos.
- Timestamps publicos son ISO-8601 UTC.
- Errores usan `{ "error": { "code", "message", "fields?" } }`.

### Operaciones ya documentadas para el primer slice

- `GET /health`
- `POST /api/v1/auth/login`
- `GET /api/v1/auth/me`
- `POST /api/v1/auth/logout`
- `GET /api/v1/users?include_inactive=1`
- `POST /api/v1/users`
- `PATCH /api/v1/users/{userId}`
- `GET /api/v1/audit-log?limit=100&entity_type=user&entity_id=...`

### Forma de identidad

Login devuelve:

```json
{
  "token": "opaque-token",
  "expires_at": "2026-08-18T20:00:00.000Z",
  "user": {
    "id": "user-1",
    "username": "gaston",
    "display_name": "Gaston",
    "role": "supervisor",
    "features": [],
    "permissions": [],
    "capabilities": []
  }
}
```

`features` y `permissions` son dos nombres wire que se conservan porque el
cliente los consume. Internamente hay una sola fuente derivada.

`AdminUser` devuelve `active` como booleano en el contrato nuevo. El cliente
actual acepta booleano o numero.

## 8. Modelo de `ctx-identidad`

### Agregados

- `User`: username normalizado, nombre, role, job title, password hash y retiro.
- `Session`: hash de token, usuario y expiracion.

### Tablas

```text
users
  id             TEXT PRIMARY KEY
  username       TEXT NOT NULL UNIQUE       -- lowercase normalizado
  display_name   TEXT NOT NULL
  role           TEXT NOT NULL               -- supervisor | staff
  job_title      TEXT NULL
  password_hash  TEXT NOT NULL               -- PHC Argon2id
  retired_at     TEXT NULL
  retired_by     TEXT NULL
  created_at     TEXT NOT NULL
  updated_at     TEXT NOT NULL

auth_sessions
  token_hash     BLOB PRIMARY KEY            -- 32 bytes SHA-256
  user_id        TEXT NOT NULL
  expires_at     TEXT NOT NULL
  created_at     TEXT NOT NULL
  last_seen_at   TEXT NULL
```

La base es nueva, por lo que la implementacion puede usar Argon2id en formato
PHC sin compatibilidad con hashes viejos. El token claro nunca se persiste.
El token puede generarse con 32 bytes criptograficamente aleatorios y viajar
como base64url.

### Invariantes

1. Username unico despues de trim y lowercase.
2. Usuario retirado no puede autenticar.
3. Sesion vencida no autentica.
4. Solo se persiste `token_hash`.
5. Role y job title son ejes independientes.
6. Capabilities vienen del role y de la configuracion habilitada del proceso.
7. Logout devuelve `204` aunque la sesion ya no exista.
8. Rate limit de login: cinco intentos por IP en 60 segundos, inicialmente en
   memoria en la capa HTTP.

### Capabilities

Portar manualmente las listas de `api/auth.js` al dominio Rust. No persistirlas
como filas en la primera version. El role gobierna el conjunto base y
`API_ENABLED_CAPABILITIES`/configuracion equivalente aplica la interseccion.

Las capacidades mas relevantes del primer slice son:

- `master.structure.read`
- `master.structure.write`
- `audit.read`
- `residents.list.read`
- `residents.snapshot.read`
- `residents.write`

No resolver alcance por residencia dentro de `Role`; ese tema se decide en
`mana-app` cuando la topologia multi-residencia sea necesaria.

## 8.1. Modelo de `ctx-auditoria`: completado

### Agregado y tabla

`AuditEntry` es append-only. `audit_log` conserva `actor_id` opaco sin foreign
key a `users`, para que la evidencia sobreviva al retiro de un actor:

```text
audit_log
  id             TEXT PRIMARY KEY
  actor_id       TEXT NULL
  action         TEXT NOT NULL
  entity_type    TEXT NOT NULL
  entity_id      TEXT NOT NULL
  metadata_json  TEXT NOT NULL DEFAULT '{}'
  created_at     TEXT NOT NULL
```

`AuditRecord` valida labels no vacios y metadata JSON de hasta 16 KiB. El store
asigna el ID y el timestamp del servidor. No existe operacion de update/delete.

### Integracion del primer slice

`mana-app` abre la transaccion y pasa la misma conexion a identidad y auditoria.
Crear y actualizar usuarios escriben exactamente una entrada junto con la
mutacion; si una parte falla, SQLite revierte ambas. El listado exige
`audit.read`, limita a 500 entradas y enriquece el actor desde identidad sin
copiar ese nombre mutable en `audit_log`.

La ruta publica es `GET /api/v1/audit-log`; el SDK y la escena de identidad la
ejercitan sin exponer passwords ni tokens.

## 9. Primer sprint de codigo: completado

El primer sprint quedo implementado y validado. La secuencia realizada fue la
que sigue; usarla como mapa de lo que ya existe, no como lista para repetir.

### Paso 1 - Base de persistencia: completado

- Agregar dependencias de workspace para Diesel SQLite, migraciones, `r2d2`,
  hashing, random y encoding necesarios.
- Crear la configuracion de SQLite y el pool.
- Implementar migraciones embebidas por contexto con orden determinista desde
  `mana-hub`.
- Mantener la frontera sync/async en `mana-app`.
- Mantener `mana-http` como proxy para rutas aun no migradas.

### Paso 2 - Dominio de identidad: completado

Crear dentro de `ctx-identidad`:

```text
src/domain/
  user.rs
  session.rs
  role.rs
  capability.rs
  password.rs
src/store/
  schema.rs
  rows.rs
  users.rs
  sessions.rs
migrations/0001_identity/
  up.sql
  down.sql
src/lib.rs
```

El dominio no importa Diesel, serde, axum ni Tokio. Los mappers convierten
`UserRow`/`SessionRow` a agregados y los mantienen privados.

### Paso 3 - Wire manual: completado

Crear DTOs Rust manuales para los schemas de `openapi.yaml`:

- `LoginRequest`
- `LoginResponse`
- `AuthUser`
- `AdminUser`
- `CreateUserRequest`
- `UpdateUserRequest`
- envelope de error

No reutilizar structs de dominio como DTOs.

### Paso 4 - Casos de uso: completado

Implementar en `ctx-identidad` o mediante una fachada de `mana-app`:

- login;
- authenticate/me;
- logout;
- listar usuarios;
- crear usuario;
- actualizar usuario;
- retirar/reactivar usuario;
- cambiar password.

La autorizacion se resuelve en HTTP/app y se pasa como actor autenticado y
capabilities. `ctx-identidad` no importa otro contexto.

### Paso 5 - Handlers y rutas: completado

- Registrar handlers Rust en `mana-http`.
- Extender `rutas.toml` solo para las rutas realmente registradas.
- Pasar las operaciones implementadas del primer slice a `sirve = "rust"` cuando
  esten registradas.
- Dejar el resto en Node/proxy.
- Mantener `/health`, readiness y contador de rutas funcionando.

### Paso 6 - Seed nuevo: completado

Crear seed Rust minimo para los usuarios demo de
`api/seed-data/demo-master.js`:

- `gaston`, role `supervisor`, password demo configurable;
- `staff`, role `staff`, password demo configurable.

No leer ni copiar la SQLite del Node. La base Rust arranca vacia y se siembra
con IDs estables de demo cuando `MANA_HUB_SEED_DEMO=1` esta habilitado. No
sembrar credenciales demo implicitamente en un despliegue.

## 10. Aceptacion del primer sprint

### Dominio y store

- `cargo test --workspace` verde.
- Tests unitarios de username, role, capabilities, password y sesiones.
- Tests de migracion sobre SQLite temporal.
- Prueba de token hash de exactamente 32 bytes.
- No hay password ni token claro en `Debug`/logs.

### HTTP

- Login valido devuelve `200` con forma OpenAPI.
- Password invalido devuelve `401 INVALID_CREDENTIALS`.
- Body invalido devuelve `400 INVALID_JSON`.
- Campos faltantes devuelven `422 VALIDATION_ERROR`.
- Login rate limit devuelve `429 RATE_LIMITED`.
- Me sin token devuelve `401 UNAUTHENTICATED`.
- Me con token vencido devuelve `401`.
- Logout devuelve `204` y revoca el token.
- Users sin capability devuelve `403 FORBIDDEN`.
- Crear username duplicado devuelve `409 CONFLICT`.
- `include_inactive=1` incluye retirados; el listado normal no.
- Crear y actualizar usuarios dejan una entrada de auditoria en la misma
  transaccion; la lectura exige `audit.read` y respeta el limite maximo.

### Contrato y cliente

- Validar `docs/contrato/openapi.yaml`.
- Ejecutar los tests del paquete de contratos y del api-client contra el hub.
- No cambiar el cliente para acomodar filas o nombres internos.
- Si el wire debe cambiar, actualizar OpenAPI y el cliente en el mismo cambio.

### Arquitectura

- `cargo run -p xtask -- verificar-contextos` verde.
- Ningun `ctx-*` depende de otro.
- Ninguna fila Diesel sale de `ctx-identidad`.
- Ninguna fila Diesel sale de `ctx-auditoria`.
- Ningun handler contiene una regla de dominio.
- El proxy sigue atendiendo todas las rutas no migradas.

Estado actual: los criterios de identidad y auditoria estan cubiertos por los
tests de `ctx-identidad`, `ctx-auditoria`, `mana-app` y `mana-http`; el workspace
tambien pasa formato, clippy y el verificador de contextos.

## 11. Despues de identidad

Orden obligatorio:

1. Completar `ctx-residencia`: retiro explicito de estructura y ocupacion en el
   read model de camas (depende de `ctx-poblacion`); las rutas publicas ya
   migraron a Rust.
2. `ctx-poblacion`, con `BedAssignment` como agregado de asociacion.
3. Cruce en `mana-app` que limpia `current_bed_states` al mudar ocupante.
4. `ctx-cobertura` y `ctx-cuidado`.
5. Observacion e `ctx-historia` separados por ciclo de vida.
6. `ctx-politica` con perfiles temporales y catalogo TOML. ✅
7. `ctx-vigilancia` con estados tipados, entregas y escalamiento. ✅

No implementar primero Politica o Vigilancia aunque sean el nucleo. Primero hay
que probar el molde mecanico y los cruces con los contextos de soporte.

## 12. Decisiones que siguen abiertas, pero no bloquean identidad

- Un despliegue puede ser una residencia unica o atender varias. No esconder
  esa eleccion en capabilities; resolverla antes de autorizar estructura en F2.
- La observacion empieza como adapter dentro del hub y luego puede extraerse a
  NATS/Parquet/DuckDB.
- El scheduler de permanencias puede comenzar en proceso y luego pasar a un
  worker durable.
- La OpenAPI se amplia por fase. No declarar endpoints no implementados.

Ninguna de estas preguntas requiere otra ronda de arquitectura para empezar
`ctx-residencia`.

## 13. Comandos de control

Desde `hub/`:

```bash
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p xtask -- verificar-contextos
```

Desde el root, cuando el handler Rust este activo:

```bash
pnpm test
```

No hacer commit automaticamente. Al terminar el siguiente corte, informar:

- archivos implementados;
- rutas Rust activas y rutas aun en Node;
- schema/migraciones creadas;
- tests ejecutados;
- decisiones nuevas, solo si fueron inevitables.
