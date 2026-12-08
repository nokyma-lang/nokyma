# Contratos de Módulos Nokyma (`.nk`), Documentación `///` y API REST

> Generado automáticamente por `nokymac doc` verificando mediante compilación todos los bloques de ejemplo ```` ```nokyma ````.

## 1. Superficie HTTP/1.1 REST (PetShop CQRS + Outbox)

| Método | Ruta | Seguridad | Códigos HTTP | Handler |
| :--- | :--- | :--- | :--- | :--- |
| **`GET`** | `/health` | Público (Lectura CQRS / Health) | `200` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |
| **`GET`** | `/admin/stats` | Público (Lectura CQRS / Health) | `200` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |
| **`GET`** | `/pets` | Público (Lectura CQRS / Health) | `200` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |
| **`GET`** | `/pets/{id}` | Público (Lectura CQRS / Health) | `200` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |
| **`POST`** | `/outbox/flush` | Público (Lectura CQRS / Health) | `200` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |
| **`POST`** | `/pets` | Público (Lectura CQRS / Health) | `200`, `201`, `400`, `404` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |
| **`PUT`** | `/pets/{id}` | Público (Lectura CQRS / Health) | `200`, `201`, `400`, `404` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |
| **`DELETE`** | `/pets/{id}` | Público (Lectura CQRS / Health) | `200`, `201`, `400`, `404` | `atender_peticion_rest` (`demo/pet_shop/handlers.nk`) |

## 2. Manifiestos Semánticos y Ejemplos Compilados por Módulo

### `demo/aot_benchmarks/fib_collatz.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/aot_benchmarks/fib_collatz.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Benchmark algorítmico recursivo + iterativo con contratos verificados en compilación nativa AOT.
fn fib(n: Int) -> Int
fn collatz_acumulado(limite: Int) -> Int
  requires limite > 0
fn main() -> Int
```

### `demo/aot_benchmarks/matmul_simd.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/aot_benchmarks/matmul_simd.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Benchmark de álgebra matricial densa 256x256 con reutilización Perceus in-place y matmul SIMD por bloques.
fn main() -> Float
```

### `demo/concurrency_pool/main.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/concurrency_pool/main.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Multi-threaded Fan-Out / Fan-In Worker Pool with Bounded Backpressure.
/// Compiles and runs natively on BOTH `nokymac run` (VM) and `nokymac build --native` (C11 pthreads ELF).
task job_feeder(jobs: Channel[Int], total_jobs: Int, worker_count: Int) -> Unit
task compute_worker(worker_id: Int, jobs: Channel[Int], results: Channel[Int]) -> Unit
fn main() -> Int
```

### `demo/concurrent_pipeline.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/concurrent_pipeline.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
adt ResultadoTrabajo = Exito(Int) | Error(String)
fn calcular_carga(id: Int) -> Int
  requires id >= 0
  ensures result > 0
task trabajador(id: Int, salida: Channel[ResultadoTrabajo]) -> Unit
fn main() -> Int
```

### `demo/hello_world.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/hello_world.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
fn calcular_factor(base: Int, umbral: Int) -> Int
  requires base > 0
  ensures result > 0
fn main(data: unique Tensor) -> unique Tensor
  requires data.length > 0
  ensures result.length > 0
```

### `demo/interfaces_and_contracts/main.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/interfaces_and_contracts/main.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
type MontoPositivo = Int where value > 0
adt ResultadoPago = Aprobado(String) | Rechazado(String)
struct PasarelaLocal = { comercio: String, tarifa: Int }
struct PasarelaCripto = { red: String }
interface PasarelaPago {
  fn cobrar(self: borrow Self, orden_id: String, monto: MontoPositivo) -> ResultadoPago
    requires orden_id.length > 0
  fn comision_fija(self: borrow Self) -> Int
    ensures result >= 0
}
impl PasarelaPago for PasarelaLocal [cobrar, comision_fija]
impl PasarelaPago for PasarelaCripto [cobrar, comision_fija]
fn extraer_recibo(r: ResultadoPago) -> String
fn main() -> String
```

### `demo/linearity_and_refinements.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/linearity_and_refinements.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
type PositiveInt = Int where value > 0
type Porcentaje = Float where value >= 0 and value <= 100
fn inspeccionar_tensor(data: borrow Tensor) -> Int
fn escalar_cantidad(cantidad: PositiveInt, factor: PositiveInt) -> PositiveInt
fn main(data: unique Tensor) -> unique Tensor
  requires data.length > 0
  ensures result.length > 0
```

### `demo/loop_and_contracts.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/loop_and_contracts.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
struct Resumen = { etiqueta: String, puntuacion: Float }
fn clasificar_lote(total: Int) -> String
  requires total >= 0
  ensures result.length > 0
fn sumar_filtrados(limite: Int) -> Int
  requires limite > 0
  ensures result > 0
fn main() -> Resumen
```

### `demo/matrix_compute/main.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/matrix_compute/main.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
struct CapaDensa = { pesos: Matrix, sesgo: Matrix }
interface CapaInferencia {
  fn inferir(self: borrow Self, entrada: Matrix) -> unique Matrix
}
impl CapaInferencia for CapaDensa [inferir]
task ejecutar_inferencia(canal: Channel[Float], lote: unique Matrix, pesos: unique Matrix, sesgo: unique Matrix) -> Unit
fn main() -> String
```

### `demo/mcp_agent_contracts/main.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/mcp_agent_contracts/main.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
type NivelConfianza = Float where value >= 0 and value <= 1
struct DetectorAnomalias = { id_modelo: String, escala: Float }
interface HerramientaAgente {
  fn nombre_herramienta(self: borrow Self) -> String
    ensures result.length > 0
  fn puntuar_riesgo(self: borrow Self, caracteristicas: Matrix, pesos: Matrix) -> NivelConfianza
    requires caracteristicas.length > 0
}
impl HerramientaAgente for DetectorAnomalias [nombre_herramienta, puntuar_riesgo]
fn main() -> String
```

### `demo/modular_app/main.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/modular_app/main.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
fn main() -> String
```

### `demo/modular_app/math_utils.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/modular_app/math_utils.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
type EscalaPositiva = Int where value > 0
adt ReporteLote = Exito(Int) | Vacio
fn calcular_media(valores: List[Int]) -> Float
  requires valores.length > 0
task procesar_lote(canal: Channel[ReporteLote], escala: unique EscalaPositiva, base: Int) -> Unit
```

### `demo/multi_agent_mesh/main.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `HttpListener, KvStore, QueueCap`
- **Capacidades instanciadas:** `KvStore, NetCap, QueueCap`

```nokyma
# Nokyma AI Contract Header: demo/multi_agent_mesh/main.nk
security_profile: CAPABILITY_GATED (required=[HttpListener, KvStore, QueueCap], minted=[KvStore, NetCap, QueueCap])
task gateway_rest(srv: HttpListener, cola: QueueCap, secreto: String) -> Unit
fn consumir_cola_en_db(cola: QueueCap, store: KvStore) -> String
fn main() -> String
```

### `demo/native_tests/math_and_i18n_test.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/native_tests/math_and_i18n_test.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
adt PriceResult = Ok(Int) | Err(String)
/// Pure helper tested by native `test` blocks.
fn add(a: Int, b: Int) -> Int
/// Parses a JSON payload using the `?` early-propagation operator.
fn parse_price_cents(raw: String) -> PriceResult
```

### `demo/pet_shop/create_pet.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `PgCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: demo/pet_shop/create_pet.nk
security_profile: CAPABILITY_GATED (required=[PgCap], minted=[])
/// Adaptador transaccional PostgreSQL 16 + Transactional Outbox con cero re-parseo JSON.
struct RepoPostgresOutbox = { pg: PgCap }
impl CommandStorePets for RepoPostgresOutbox [registrar_mascota, actualizar_mascota, eliminar_mascota]
/// Inicializa de forma idempotente las tablas `pets` y `outbox_events` en PostgreSQL.
fn init_pg_schema(pg: PgCap) -> Bool
```

### `demo/pet_shop/domain.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/pet_shop/domain.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Precio estrictamente positivo para cualquier mascota registrada en el catálogo.
type PrecioMascota = Float where value > 0
/// Nombre no vacío verificado por contrato estático/dinámico.
type NombreMascota = String where value.length > 0
/// Entidad canónica del dominio PetShop compartida entre el modelo relacional (PG) y la vista CQRS (MongoDB).
/// ```nokyma
/// let m = Mascota { id: "pet-1", name: "Luna", category: "cat", price: 95.0, status: "available" }
/// let canon = serializar_mascota_vista(m)
/// ```
struct Mascota = { id: String, name: String, category: String, price: Float, status: String }
/// Estructura estándar de error HTTP serializada sin escapes manuales mediante `http_json`.
struct ApiError = { error: String }
/// Error HTTP localizado negociado vía cabecera `Accept-Language` (RFC 4647).
struct LocalizedApiError = { error: String, lang: String, message: String }
/// Métricas operativas CQRS en tiempo real (`GET /admin/stats`): escritura PG vs lectura MongoDB vs Outbox.
struct AdminStats = { pets_pg: Int, pets_view: Int, outbox_pending: Int, stage: String }
/// Cotización multi-divisa exacta ISO 4217 formateada por locale (`GET /pets/{id}/quote?currency=EUR`).
struct PetQuote = { id: String, price: Float, currency: String, formatted: String, locale: String }
/// Estado de salud pública del microservicio (`GET /health`).
struct HealthStatus = { ok: Bool, service: String }
/// Resultado de drenar eventos pendientes del Transactional Outbox hacia MongoDB.
struct OutboxFlushResult = { flushed: Int }
/// Confirmación tipada de baja lógica/física de una mascota (`DELETE /pets/{id}`).
struct DeletePetResult = { deleted: Bool, id: String }
/// Acuse de apagado ordenado del servidor HTTP.
struct ShutdownAck = { shutdown: Bool }
/// Resultado algebraico (ADT sin excepciones) de cualquier comando de escritura sobre PostgreSQL.
adt CmdResult = CmdOk(Int, Mascota) | CmdDeleted(DeletePetResult) | CmdErr(Int, ApiError)
/// Contrato Liskov del almacén transaccional de escritura (PostgreSQL + Outbox).
/// Recibe `borrow JsonDoc` pre-parseado una única vez en la frontera HTTP (`O(log K)`, cero re-parseo).
interface CommandStorePets {
  /// Inserta o actualiza una mascota y registra su evento `PET_UPSERTED` en la misma `unique PgTx`.
  fn registrar_mascota(self: borrow Self, id: String, doc: borrow JsonDoc) -> CmdResult
    requires id.length > 0
  /// Actualiza una mascota existente o revierte automáticamente la `unique PgTx` si no existe.
  fn actualizar_mascota(self: borrow Self, id: String, doc: borrow JsonDoc) -> CmdResult
    requires id.length > 0
  /// Elimina una mascota y emite `PET_DELETED` en `outbox_events` de forma atómica.
  fn eliminar_mascota(self: borrow Self, id: String) -> CmdResult
    requires id.length > 0
}
/// Contrato Liskov del modelo de lectura desacoplado CQRS sobre MongoDB.
interface QueryViewPets {
  /// Recupera el documento proyectado en `pets_view` por su identificador `_id`.
  fn obtener_por_id(self: borrow Self, id: String) -> String
    requires id.length > 0
  /// Devuelve el catálogo completo proyectado en MongoDB como array JSON canónico.
  fn listar_catalogo(self: borrow Self) -> String
}
/// Valida que un importe cumpla el tipo refinado `PrecioMascota` (`> 0.0`).
/// ```nokyma
/// let p = validar_precio_dominio(49.99)
/// ```
fn validar_precio_dominio(p: PrecioMascota) -> Float
  ensures result > 0
/// Valida que un nombre cumpla el tipo refinado `NombreMascota` (`length > 0`).
/// ```nokyma
/// let nombre = validar_nombre_dominio("Kira")
/// ```
fn validar_nombre_dominio(n: NombreMascota) -> String
  ensures result.length > 0
/// Serializa una `Mascota` a JSON RFC 8259 canónico (claves ordenadas alfabéticamente).
fn serializar_mascota_vista(m: Mascota) -> String
```

### `demo/pet_shop/e2e_verify.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `HttpListener, MongoCap, PgCap`
- **Capacidades instanciadas:** `EnvCap, MongoCap, NetCap, PgCap`

```nokyma
# Nokyma AI Contract Header: demo/pet_shop/e2e_verify.nk
security_profile: CAPABILITY_GATED (required=[HttpListener, MongoCap, PgCap], minted=[EnvCap, MongoCap, NetCap, PgCap])
task loop_servidor_e2e(srv: HttpListener, pg: PgCap, mongo: MongoCap, secreto: String) -> Unit
fn extraer_http(res: HttpResult) -> String
fn main() -> String
```

### `demo/pet_shop/enterprise_v1.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `ClockCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: demo/pet_shop/enterprise_v1.nk
security_profile: CAPABILITY_GATED (required=[ClockCap], minted=[])
/// Validates a PetShop create/update payload cumulatively and returns a localized HTTP 400 JSON
/// in 8 languages (en, es, fr, de, pt, it, ja, zh) when any field fails.
fn validate_pet_payload_i18n(pet_id: String, name: String, owner_email: String, price_cents: Int, lang: String) -> String
/// Authorizes an administrative PetShop request using RFC 7519 JWT + RBAC + stateless RequestContext.
/// Returns `"OK:<trace_id>:<sub_id>"` when authorized, or a localized 401/403 JSON payload.
fn authorize_admin_request(clock: ClockCap, token: String, jwt_secret: String, accept_lang: String, trace_id: String) -> String
/// Builds a generic `Page[String]` of pet names filtered by a max length using closures.
fn paginate_short_names(names: List[String], max_len: Int, page: Int, page_size: Int) -> Page[String]
```

### `demo/pet_shop/handlers.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `HttpListener, HttpReply, MongoCap, PgCap`
- **Capacidades instanciadas:** `EnvCap, FsCap`

```nokyma
# Nokyma AI Contract Header: demo/pet_shop/handlers.nk
security_profile: CAPABILITY_GATED (required=[HttpListener, HttpReply, MongoCap, PgCap], minted=[EnvCap, FsCap])
/// Traduce una clave de error HTTP desde `demo/pet_shop/i18n/<lang>.json` (con fallback determinista a `en`).
fn traducir_error_api(code: String, lang: String) -> String
/// Responde un error HTTP estructurado y localizado según `Accept-Language`.
fn responder_error_i18n(reply: unique HttpReply, status: Int, code: String, lang: String) -> Unit
/// Envía al cliente HTTP el resultado tipado de un comando de escritura y ejecuta opcionalmente el relay Outbox.
fn responder_cmd(reply: unique HttpReply, res: CmdResult, pg: PgCap, mongo: MongoCap, auto_relay: Bool, lang: String) -> Unit
/// Extrae el parámetro `{id}` desde rutas `/pets/{id}`.
fn extraer_id_ruta_pets(ruta: String) -> String
/// Returns deterministic ISO 4217 FX rate from EUR using native `Map[String, String]`.
fn tasa_desde_eur(currency: String) -> String
/// Extrae la divisa desde una ruta `/pets/{id}/quote?currency=USD` (por defecto `EUR`).
fn extraer_divisa_quote(ruta: String) -> String
/// Extrae el `{id}` desde una ruta `/pets/{id}/quote...` (devuelve `""` si no es ruta `/quote`).
fn extraer_id_ruta_quote(ruta: String) -> String
/// Enrutador HTTP/1.1 REST vertical de PetShop CQRS con negociación `Accept-Language` (RFC 4647),
/// métricas CQRS (`GET /admin/stats`) y cotización multi-divisa exacta (`GET /pets/{id}/quote`).
fn atender_peticion_rest(srv: HttpListener, repo_cmd: RepoPostgresOutbox, vista_qry: VistaMongoPets, secreto: String, auto_relay: Bool) -> Bool
```

### `demo/pet_shop/outbox_relay.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `MongoCap, PgCap`
- **Capacidades instanciadas:** `ninguna`

```nokyma
# Nokyma AI Contract Header: demo/pet_shop/outbox_relay.nk
security_profile: CAPABILITY_GATED (required=[MongoCap, PgCap], minted=[])
/// Proyección de lectura CQRS respaldada por MongoDB 7 (`OP_MSG` + `BSON`).
struct VistaMongoPets = { mongo: MongoCap }
impl QueryViewPets for VistaMongoPets [obtener_por_id, listar_catalogo]
/// Drena hasta 50 eventos no publicados de `outbox_events` usando `pg_query_doc` + `jdoc_at` en `O(N)`
/// (cero serialización SQL->texto y cero re-parseo cuadrático) y los proyecta hacia MongoDB `pets_view`.
/// ```nokyma
/// fn sincronizar_lectura(pg: PgCap, mongo: MongoCap) -> Int {
///     return procesar_outbox_batch(pg, mongo)
/// }
/// ```
fn procesar_outbox_batch(pg: PgCap, mongo: MongoCap) -> Int
  ensures result >= 0
```

### `demo/pet_shop/server.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `ninguna`
- **Capacidades instanciadas:** `ConfigCap, EnvCap, FsCap, MongoCap, NetCap, PgCap`

```nokyma
# Nokyma AI Contract Header: demo/pet_shop/server.nk
security_profile: CAPABILITY_GATED (required=[], minted=[ConfigCap, EnvCap, FsCap, MongoCap, NetCap, PgCap])
fn main() -> String
```

### `demo/result_and_lists.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/result_and_lists.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
adt Resultado = Ok(Int) | Err(String)
fn division_segura(a: Int, b: Int) -> Resultado
fn extraer_o_cero(r: Resultado) -> Int
  ensures result >= 0
fn main() -> Int
```

### `demo/secure_agents/main.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `ninguna`
- **Capacidades instanciadas:** `NetCap`

```nokyma
# Nokyma AI Contract Header: demo/secure_agents/main.nk
security_profile: CAPABILITY_GATED (required=[], minted=[NetCap])
task agente_planificador(bus: Channel[String], secreto: String) -> Unit
task agente_intruso_mitm(bus: Channel[String], paquete_interceptado: String) -> Unit
fn main() -> String
```

### `demo/signed_packages/app/main.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/signed_packages/app/main.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Consumidor protegido por `nokyma.policy.json`: el compilador verifica firma Ed25519,
/// hash canónico del AST y ausencia total de capacidades (`PURE_COMPUTATION`) antes de compilar.
fn main() -> String
```

### `demo/signed_packages/vendor/pure_pricing/lib.nk` — `PURE_COMPUTATION` (cero capacidades de E/S)

```nokyma
# Nokyma AI Contract Header: demo/signed_packages/vendor/pure_pricing/lib.nk
security_profile: PURE_COMPUTATION (zero I/O capabilities)
/// Paquete oficial de cálculo de tarifas (`PURE_COMPUTATION` garantizado por firma Ed25519).
type ImportePositivo = Float where value > 0
/// Aplica descuento por volumen e impuesto estándar devolviendo el total redondeado.
fn cotizar_pedido(base: ImportePositivo, unidades: Int) -> Float
  requires unidades > 0
  ensures result > 0
```

### `demo/transactional_pet_shop/main.nk` — `CAPABILITY_GATED`

- **Capacidades requeridas en firmas:** `KvStore`
- **Capacidades instanciadas:** `KvStore`

```nokyma
# Nokyma AI Contract Header: demo/transactional_pet_shop/main.nk
security_profile: CAPABILITY_GATED (required=[KvStore], minted=[KvStore])
type PrecioValido = Float where value > 0
struct Mascota = { id: String, nombre: String, categoria: String, precio: PrecioValido }
adt RespuestaApi = Creado(String) | NoAutorizado(String) | DatosInvalidos(String)
fn handle_create_pet(store: KvStore, secreto: String, sobre_firmado: String, min_seq: Int) -> RespuestaApi
fn describir(r: RespuestaApi) -> String
fn main() -> String
```

