# hub · el system of record en Rust

Este árbol es el SoR. Es un desplegable propio, con su workspace, su CI y su
unit de systemd, y **no comparte build con `src-tauri/`** (que es el desktop) ni
con el `package.json` de la raíz (que son los paneles).

```
paneles / bridge / IA cells
            │
            ▼
  mana-hub  :8780     ← HTTP API + SQLite
       │
       ├──→ evt_perception ──→ mana-engine (DigitalTwin FSM)
       │                           │
       │                           ▼
       │                       evt_scene
       │                           │
       │                    ┌──────┴──────┐
       │                    │             │
       │              mana-sentinel   mana-hub (persist)
       │              (rules/incidents)    │
       │                    │             ▼
       │                    │      evt_notif
       │                    │             │
       │                    │      mana-vigilancia
       │                    │      (notifications)
       │                    │             │
       │                    └──────┬──────┘
       │                           │
       │                    Hub HTTP API (alerts)
       ▼
  SQLite propio
```

---

## Qué es esto y qué no

**Es** el dueño del Registro: identidad, estructura, población, cobertura,
cuidado, historia, política y vigilancia. Recibe comandos, conserva estado, y
decide qué significa un evento y a quién hay que avisarle.

**No es** un servidor de video —el stream va directo de las IA cells a los
paneles—, ni la capa analítica —eso es Parquet y DuckDB, que leen eventos y no
el Registro.

`api/` en la raíz **ya no participa**. El estrangulamiento termino en F9: las 85
rutas de `rutas.toml` se sirven desde Rust, el proxy se borro, y la tabla
**rechaza `sirve = "node"` al arrancar**. El fallback dejo de ser algo que se
pueda reintroducir por descuido.

---

## Empezar

```bash
cargo build                                   # desde hub/
cargo test --workspace
cargo clippy --all-targets -- -D warnings
cargo run -p xtask -- verificar-contextos     # la regla de contextos
```

Para una base local con usuarios demo:

```bash
MANA_HUB_SEED_DEMO=1 cargo run -p mana-hub
```

El SDK Rust y su CLI viven en el mismo paquete general, con módulos por
contexto. La primera escena de contrato ejercita identidad end-to-end:

```bash
cargo run -p mana-sdk --bin mana -- scene validate --file=../scenes/identidad-smoke.json
cargo run -p mana-sdk --bin mana -- scene load --file=../scenes/identidad-smoke.json
```

Levantar el sistema entero (desde la raíz del repo, no desde acá):

```bash
pnpm install && pnpm db:seed:demo && pnpm dev:all
```

```bash
curl http://localhost:8780/health        # liveness, cuerpo histórico de la API
curl http://localhost:8780/__hub/ready   # readiness del hub (ya no sondea upstream)
curl http://localhost:8780/__hub/rutas   # avance de la migración
```

| Variable                   | Qué                                     | Default                         |
| -------------------------- | --------------------------------------- | ------------------------------- |
| `API_PORT`                 | Puerto público del hub                  | `8780`                          |
| `API_HOST`                 | Interfaz                                | `0.0.0.0`                       |
| `MANA_HUB_DATABASE_URL`    | SQLite del hub                          | `hub.sqlite`                    |
| `MANA_HUB_SEED_DEMO`       | Siembra `gaston` y `staff`              | desactivado                     |
| `API_ENABLED_CAPABILITIES` | Capabilities activas separadas por coma | baseline del role               |

**Rollback:** ya no hay rollback a Node. El esquema del Registro es propio y el
proceso viejo no lo entiende, asi que volver atras es desplegar una version
anterior del hub, no otro proceso.

---

## El mapa de crates

```
crates/
  mana-kernel/     ids, instantes, errores, retiro. NADA de negocio
  mana-wire/       DTOs manuales del contrato OpenAPI

  ctx-identidad/   genérico   usuarios, sesiones, capabilities
  ctx-auditoria/   genérico   traza de mutaciones
  ctx-residencia/  soporte    plantas, habitaciones, camas, planograma
  ctx-poblacion/   soporte    residentes, asignaciones, egresos
  ctx-cobertura/   soporte    grupos de staff, turnos, coberturas
  ctx-cuidado/     soporte    rondas, tareas, notas
  ctx-historia/    soporte    incidentes, veredictos, resúmenes
  ctx-politica/    NÚCLEO     perfiles de alarma, niveles, overrides
  ctx-vigilancia/  NÚCLEO     alertas, acuse, atención, escalamiento

  mana-app/        casos de uso; ÚNICO lugar donde dos contextos se cruzan
  mana-http/       transporte axum; mapea wire <-> app
  mana-sdk/        cliente Rust, CLI `mana` y runner de escenas por contexto
  mana-nats/       broker NATS JetStream, publisher, subscriber
  mana-observation/ sensor events, state tracking, summaries
  mana-engine-v2/  DigitalTwin, FSM, SceneEvent
  mana-engine-worker/ NATS subscriber for engine
  mana-sentinel/   rule evaluation, incident management
  mana-vigilancia-worker/ notification processing
  mana-hub-client/ HTTP client for workers
bins/
  mana-hub/        HTTP API server + SQLite
  mana-engine/     DigitalTwin engine (pure NATS)
  mana-sentinel/   alarm evaluation worker
  mana-vigilancia/ notification processing worker
  xtask/           chequeos de arquitectura que corren en CI
```

La composición interna también es por contexto. `mana-app/src/lib.rs` y
`mana-http/src/lib.rs` sólo declaran módulos, reexportan el contrato interno y
ensamblan el proceso. La lógica de identidad vive en
`mana-app/src/identidad.rs`; sus handlers y mapeos wire viven en
`mana-http/src/identity.rs`. La consulta de auditoria vive en
`mana-app/src/auditoria.rs` y `mana-http/src/audit.rs`. Los módulos transversales
de HTTP (`routes`, `platform` y `response`) permanecen separados de los
contextos. Al migrar otro contexto se agrega su módulo en ambas capas y se
registra en el compositor; no se crean módulos vacíos para rutas que todavía
sirve Node.

**Núcleo, soporte, genérico** no es decoración: dice dónde gastar. En el núcleo
se gasta el sistema de tipos, la exhaustividad y los tests de propiedades. En
soporte, CRUD honesto y aburrido. En genérico, lo más aburrido posible — si
mañana se compra, mejor.

---

## Cuatro reglas que rompen el build

1. **Ningún `ctx-*` declara otro `ctx-*`.** Los contextos se cruzan sólo en
   `mana-app`. Lo verifica `xtask verificar-contextos`.
2. **`mana-kernel` no sabe de negocio.** Ids, tiempo, errores, retiro. Es el
   basurero natural de todo diseño por contextos y sólo se mantiene chico si se
   declara chico.
3. **`rutas.toml` es vinculante.** Una entrada `sirve = "rust"` sin handler
   registrado **impide arrancar el binario**.
4. **Los códigos de error salen de `mana-kernel::Fallo`**, no de literales. El
   vocabulario es uno solo y consistente en todo el workspace.

---

## Dónde vive cada cosa

| Necesitás                                         | Andá a                                                                       |
| ------------------------------------------------- | ---------------------------------------------------------------------------- |
| Cómo se compila, cómo se corre, el mapa de crates | Este archivo                                                                 |
| **Qué hace un contexto y qué posee**              | [`docs/contextos/`](docs/contextos/)                                         |
| Qué rutas existen y quién las sirve               | `rutas.toml`                                                                 |
| Reglas de arquitectura y capas                    | [`docs/arquitectura/memoria-diseno.md`](docs/arquitectura/memoria-diseno.md) |
| Arquitectura del sistema (4 binaries, NATS)       | [`docs/reference/architecture.md`](docs/reference/architecture.md)           |
| Modelo de datos (34 tablas, DDL)                  | [`docs/reference/data-model.md`](docs/reference/data-model.md)              |
| Contrato HTTP                                     | [`docs/contrato/`](docs/contrato/)                                           |
| Qué puede hacer hoy cada contexto y módulo        | [`docs/funcional/`](docs/funcional/)                                         |

**La frontera:** `hub/docs/` documenta el diseño del SoR que se va a
implementar. `api/`, `packages/` y `scenes/` son referencias y consumidores.
Los documentos del árbol `project/` no son autoridad para este workspace.

---

## El contrato

El hub implementa un contrato independiente; los paneles lo consumen. Que
vivan en el mismo repositorio es logística y permite cambios coordinados, no
significa que compartan tipos internos.

La forma del contrato es un **OpenAPI escrito a mano** y versionado en el repo.
Los DTOs Rust y los schemas TypeScript se mantienen como implementaciones y
validadores independientes. No se genera el contrato desde Rust ni se importan
tipos del servidor en los clientes.

El OpenAPI cubre **sólo lo que el hub sirve de verdad**. Crece contexto por
contexto, exactamente al ritmo que `rutas.toml` se vacía. Si las operaciones del
OpenAPI y las entradas `rust` de `rutas.toml` divergen, alguien migró una ruta
sin documentarla.

---

## Cómo se incorpora un contexto

1. Escribir su modelo en `docs/contextos/`: qué posee, qué casos de uso tiene y
   qué invariantes.
2. Escribir sus escenas en `scenes/contextos/<contexto>/`, **contra Node**.
3. Modelar el dominio: invariantes en los constructores, estados como tipos, sin IO.
4. Implementar store y migraciones propias del crate.
5. Registrar los handlers y pasar sus rutas a `sirve = "rust"` en `rutas.toml`.
6. Publicar sus operaciones en el OpenAPI manual y actualizar el cliente **en el mismo PR**.
7. Correr las escenas contra el hub. Las mismas, sin editarlas.
8. Actualizar el modelo del contexto y la bitácora de la fase.

El paso 7 es el criterio de aceptación: **las mismas escenas que pasaban contra
Node tienen que pasar contra el hub, sin tocarlas.** Una escena habla de casos de
uso, no de formas de respuesta, y por eso sobrevive a que el modelo cambie.
