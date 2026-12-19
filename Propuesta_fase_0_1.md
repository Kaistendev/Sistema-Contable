# Propuesta de diseño: fases 0–1

**Estado:** diseño y stack aprobados; implementación portable autorizada; empaquetado nativo pendiente del sistema operativo del servidor.  
**Fuente:** `Especificacion_requerimientos_sistema_contable_multiempresa.md` y decisiones comunicadas por el propietario del producto.

## 1. Contexto y decisiones confirmadas

- Aplicación de escritorio con Rust/Tauri como preferencia para los puestos del despacho.
- Varios puestos compartirán datos dentro de la red local; no es SaaS.
- Arquitectura elegida: cliente Tauri → servicio API central → base de datos en infraestructura del despacho. Los clientes no se conectan directamente a la base de datos.
- Una instalación inicial representa una sola organización del despacho, que puede administrar varias empresas.
- Aprobado: servicio API central en Rust con Axum, PostgreSQL con SQLx, REST/OpenAPI, interfaz React con TypeScript/Vite y pnpm, cuentas locales con Argon2id y sesiones opacas revocables, instalación como servicio nativo y actualizaciones manuales controladas.
- El sistema operativo del servidor está por definir; el código del API y el esquema de base de datos se mantendrán portables hasta confirmar el destino de instalación.
- Los usuarios iniciales son empleados del despacho; no se habilita acceso a usuarios de las empresas cliente en esta etapa.
- Jurisdicción inicial: Venezuela. No se activarán reglas fiscales, laborales o contables sin fuente, versión, vigencia y aprobación profesional.
- El proyecto cubre las fases 0–7, pero debe avanzar secuencialmente. Esta propuesta cubre exclusivamente el diseño y los criterios previos a construir la plataforma multiempresa.
- No hay documentos anonimizados disponibles por ahora; las pruebas funcionales iniciales utilizarán datos sintéticos.

## 2. Alcance priorizado de fase 0–1

### P0 — necesario para habilitar la plataforma

- Una organización del despacho puede administrar varias empresas legales.
- Mantener usuarios, membresías organizacionales y autorizaciones por empresa.
- Crear, editar, suspender y consultar organizaciones y empresas; guardar la información legal indicada en la especificación.
- Mantener jurisdicción, perfil tributario, marco contable y clasificación de entidad por empresa, sujetos a validación profesional; no implementar cálculos ni codificar reglas legales en esta fase.
- Mantener moneda funcional y monedas habilitadas por empresa, sin fijar tasas legales o de cambio.
- Crear ejercicios con fechas configurables y períodos contables asociados; proteger estados de períodos cerrados.
- Mantener un plan de cuentas independiente por empresa: jerarquía, código, nombre, clase, naturaleza, estado y si acepta movimientos.
- Auditar inicios de sesión y modificaciones críticas de configuración, usuarios, accesos, empresas y períodos.
- Rechazar cualquier consulta o modificación empresarial para la que el usuario no tenga autorización en la empresa propietaria.

### P1 — importante para completar la primera plataforma

- Plantillas opcionales para acelerar la configuración, sin sobrescribir empresas existentes.
- Consulta de bitácora con filtros por usuario, empresa, fecha, módulo y registro.
- Períodos fiscales separados de los contables y políticas versionadas, cuando el alcance de fase 0 sea confirmado.

### Fuera de fase 1

- Asientos, contabilización, reversos y libros contables: fase 2.
- Terceros, facturas, cálculos tributarios, retenciones, tesorería, nómina, activos, costos y ajustes: fases posteriores.
- Consolidación avanzada, usuarios de empresas cliente y cálculos legales automatizados no aprobados.

## 3. Modelo de dominio lógico propuesto

El siguiente modelo refina las entidades de la especificación; no es todavía un esquema de migraciones. Los registros de negocio deben tener claves internas estables. Las relaciones empresariales deben imponer pertenencia a la misma empresa también en la base de datos.

```mermaid
erDiagram
  ORGANIZATION ||--o{ COMPANY : administers
  ORGANIZATION ||--o{ ORGANIZATION_MEMBERSHIP : includes
  USER ||--o{ ORGANIZATION_MEMBERSHIP : joins
  COMPANY ||--o{ COMPANY_ROLE_ASSIGNMENT : grants
  USER ||--o{ COMPANY_ROLE_ASSIGNMENT : receives
  ROLE ||--o{ COMPANY_ROLE_ASSIGNMENT : assigned
  ROLE ||--o{ ROLE_PERMISSION : contains
  PERMISSION ||--o{ ROLE_PERMISSION : grants
  COMPANY ||--o{ COMPANY_CURRENCY : enables
  CURRENCY ||--o{ COMPANY_CURRENCY : available
  COMPANY ||--o{ FISCAL_YEAR : defines
  FISCAL_YEAR ||--o{ ACCOUNTING_PERIOD : contains
  COMPANY ||--o{ CHART_ACCOUNT : owns
  CHART_ACCOUNT ||--o{ CHART_ACCOUNT : parent
  ORGANIZATION ||--o{ AUDIT_EVENT : records
  COMPANY ||--o{ AUDIT_EVENT : scopes
  USER ||--o{ AUDIT_EVENT : performs

  ORGANIZATION {
    uuid id PK
    string name
    string status
    datetime created_at
  }
  USER {
    uuid id PK
    string normalized_email UK
    string credential_reference
    string status
    datetime created_at
  }
  ORGANIZATION_MEMBERSHIP {
    uuid organization_id PK,FK
    uuid user_id PK,FK
    string status
    datetime valid_from
    datetime valid_until
  }
  COMPANY {
    uuid id PK
    uuid organization_id FK
    string legal_name
    string trade_name
    string tax_identifier
    string country_code
    string functional_currency_code
    string status
  }
  ROLE {
    uuid id PK
    uuid organization_id FK
    string code
    string name
  }
  PERMISSION {
    uuid id PK
    string module
    string action
  }
  ROLE_PERMISSION {
    uuid role_id PK,FK
    uuid permission_id PK,FK
  }
  COMPANY_ROLE_ASSIGNMENT {
    uuid organization_id PK,FK
    uuid company_id PK,FK
    uuid user_id PK,FK
    uuid role_id PK,FK
    datetime valid_from PK
    datetime valid_until
  }
  CURRENCY {
    string code PK
    string name
    integer minor_unit_digits
  }
  COMPANY_CURRENCY {
    uuid company_id PK,FK
    string currency_code PK,FK
    boolean is_functional
    boolean enabled
  }
  FISCAL_YEAR {
    uuid id PK
    uuid company_id FK
    date start_date
    date end_date
    string status
  }
  ACCOUNTING_PERIOD {
    uuid id PK
    uuid company_id FK
    uuid fiscal_year_id FK
    date start_date
    date end_date
    string status
    uuid closed_by FK
    datetime closed_at
  }
  CHART_ACCOUNT {
    uuid id PK
    uuid company_id FK
    uuid parent_account_id FK
    string code
    string name
    string account_class
    string normal_balance
    boolean allows_posting
    string status
  }
  AUDIT_EVENT {
    uuid id PK
    uuid organization_id FK
    uuid company_id FK
    uuid actor_user_id FK
    string action
    string entity_type
    string entity_id
    datetime occurred_at
    string reason
  }
```

### Restricciones del modelo

- Todas las claves primarias serán identificadores internos; RIF, código de cuenta y números visibles no serán claves primarias.
- Cada empresa tendrá una clave única compuesta `(organization_id, id)`. Las asignaciones de acceso referenciarán tanto organización como empresa para impedir asociar un usuario a una empresa de otra organización.
- Cada asignación de rol referenciará una membresía `(organization_id, user_id)` activa, la empresa `(organization_id, company_id)` y un rol de la misma organización; `valid_from` permite conservar historial al modificar asignaciones.
- Los registros de empresa expondrán una clave única `(company_id, id)`. Las claves foráneas compuestas garantizarán que períodos, ejercicios, monedas habilitadas, cuentas y futuras operaciones relacionadas pertenezcan a la misma empresa.
- Código de cuenta único por empresa; código igual permitido en empresas distintas. La cuenta padre debe pertenecer a la misma empresa; impedir ciclos jerárquicos y movimientos en cuentas agrupadoras.
- Períodos no deben exceder el ejercicio asociado ni solaparse dentro de la empresa. Un período cerrado no se vuelve a abrir sin permiso específico, motivo y auditoría.
- Una asignación empresarial requiere membresía activa del usuario en la organización; se permiten varios roles y empresas por usuario.
- La bitácora es append-only para el flujo ordinario. No registrar contraseñas, secretos ni valores personales innecesarios en los datos de antes/después.
- `credential_reference` representa el mecanismo de credenciales a definir en arquitectura; nunca se almacenará una contraseña en texto plano.

## 4. Aislamiento y autorización multiempresa

1. El servicio autentica al usuario y obtiene sus membresías y roles vigentes desde el servidor.
2. Cada solicitud de negocio requiere contexto de empresa; la empresa seleccionada por el cliente es solo una solicitud, no una prueba de autorización.
3. Antes de leer, crear, editar o exportar, el servicio valida membresía activa, acceso a esa empresa y permiso para módulo/acción/recurso. Las comprobaciones se aplican también a descargas y búsquedas por identificador.
4. Toda consulta usa filtros de organización y empresa del contexto autorizado. Las operaciones de escritura validan la misma pertenencia y aplican constraints/foreign keys compuestas en persistencia.
5. Se rechazan referencias cruzadas incluso si el cliente manipula IDs de empresa, cuenta, período, rol o registro relacionado. Los errores no deben revelar la existencia de recursos ajenos.
6. El cliente no recibe credenciales de base de datos. No hay acceso directo de Tauri al motor de datos ni confianza en botones ocultos como control de seguridad.
7. El cambio de empresa invalida el contexto anterior en la interfaz; el servidor revalida cada llamada, sin reutilizar permisos de otra empresa.

La aplicación de una sola base de datos compartida con `company_id` y restricciones compuestas es la propuesta inicial. RLS u otra defensa adicional se decidirá según el motor aprobado; no reemplaza las comprobaciones del servicio.

## 5. Matriz inicial de roles y permisos

Los permisos se conceden por organización/empresa, módulo y acción (`view`, `create`, `edit`, `submit`, `approve`, `post`, `reverse`, `close`, `reopen`, `export`, `manage`). Los perfiles siguientes son plantillas iniciales; el propietario puede asignar permisos distintos por empresa. En fase 1 no existen aún acciones de contabilización (`post`) porque el motor es fase 2.

| Área | Propietario de organización | Administrador de empresa | Contador | Asistente contable | Auditor/consulta |
|---|---|---|---|---|---|
| Organización y empresas | Administrar | Ver; administrar solo si se delega | Ver empresas asignadas | Ver empresas asignadas | Ver según autorización |
| Usuarios y membresías | Administrar la organización | Administrar accesos de sus empresas, si se delega | Sin administración por defecto | Sin administración | Sin administración |
| Configuración de empresa | Administrar | Administrar empresa asignada | Ver; cambios solo con permiso | Ver solo lo requerido | Ver solo lo requerido |
| Monedas y ejercicios/períodos | Administrar | Crear y configurar | Consultar; cerrar solo con permiso explícito | Consultar | Consultar |
| Plan de cuentas | Administrar acceso | Administrar o delegar | Crear/editar cuentas | Consultar; edición no concedida por defecto | Consultar |
| Auditoría | Consultar organización | Consultar empresas delegadas | Sin acceso por defecto | Sin acceso | Consultar según alcance |
| Datos laborales futuros | Sin acceso automático | Sin acceso automático | Sin acceso automático | Sin acceso automático | Sin acceso automático |

No se asignan permisos de aprobación, contabilización, reversión o reapertura por ser “administrador” de forma implícita. La segregación entre quien registra y quien aprueba/contabiliza será configurable y auditada cuando se implementen esos flujos.

## 6. Estados y auditoría de configuración

- Organización, empresa y usuario: `active` / `suspended` / `inactive` (sin borrado destructivo de entidades con historia).
- Ejercicio y período: `open` / `closed`; cierre guarda actor, fecha y motivo. Reapertura requiere permiso, justificación y evento auditable.
- Cuenta: `active` / `inactive`; una cuenta usada en el futuro no se elimina físicamente.
- Moneda habilitada: `enabled` / `disabled`; la moneda funcional activa no se cambia retroactivamente mediante edición ordinaria.
- Todo cambio crítico genera evento con actor, empresa si aplica, fecha UTC, acción, tipo/ID de entidad, motivo cuando aplique, resultado y campos modificados minimizados. Registrar accesos/autenticación sin guardar secretos.
- Campos `before/after` se limitarán a datos necesarios; excluir credenciales y aplicar redacción a información personal sensible.

## 7. Arquitectura, contrato cliente-servidor y operación

```mermaid
flowchart LR
  A[Cliente escritorio Tauri 1] -->|API autenticada por red local| S[Servicio central]
  B[Cliente escritorio Tauri 2] -->|API autenticada por red local| S
  S -->|conexión privada| D[(Base de datos del despacho)]
```

### Base aprobada y decisiones técnicas pendientes

- Cliente: Tauri con interfaz React + TypeScript, Vite y pnpm, aprobados. Se usará la plantilla oficial actual de Tauri; la versión exacta se fijará en el lockfile.
- Servicio: API REST central en Rust con Axum, aprobado, para mantener el control de autorización en un punto central.
- Persistencia: PostgreSQL con SQLx, aprobado; las consultas SQL, constraints y transacciones serán explícitas.
- Una instalación administra una organización y varias empresas. El servidor no ofrecerá acceso cruzado a organizaciones independientes.
- Contrato cliente-servidor aprobado: HTTP/JSON REST con OpenAPI versionado en `docs/openapi/v1.yaml`; la versión inicial cubre las rutas y recursos de fase 1.
- Workspace Rust separado en cliente Tauri, servicio API, dominio, aplicación, infraestructura, migraciones y pruebas, aprobado como estructura base.
- Autenticación aprobada: cuentas locales, Argon2id y sesiones opacas revocables con estado en servidor. MFA, recuperación de credenciales y requisitos de contraseña deben definirse antes de producción.
- Instalación del API como servicio nativo del sistema operativo y distribución manual controlada de versiones, aprobadas. El sistema operativo no está elegido; se implementa y prueba el servicio portablemente y se difiere el instalador específico.
- TLS de producción, certificados, actualizaciones y recuperación deben definirse antes de desplegar; credenciales de base de datos solo en el servidor. El servicio y el motor deben poder respaldarse y restaurarse de forma coordinada.

El sistema operativo del servidor y los puestos, certificados para cifrado en la LAN, topología de red, retención de respaldos y valores RPO/RTO/rendimiento siguen pendientes. No se inventarán objetivos numéricos. El modo de desarrollo podrá ejecutarse como proceso; el modo de producción deberá usar TLS y servicio de fondo del SO seleccionado.

### Bibliotecas aprobadas y controles pendientes

- API HTTP: `axum` sobre el ecosistema Tokio/Tower, aprobado para rutas REST, validación de solicitudes y middleware.
- Acceso a PostgreSQL: `sqlx`, aprobado para escribir SQL explícito, transacciones y migraciones.
- Cliente Tauri: plantilla oficial actual Tauri + React/TypeScript, con Vite y pnpm aprobados.
- Contraseñas locales: `Argon2id`, aprobado, con sal por contraseña y parámetros calibrados mediante pruebas en el servidor objetivo; OWASP publica valores mínimos de referencia. Sesiones opacas revocables almacenadas en el servidor, aprobadas.
- El primer usuario administrador se creará mediante un proceso de bootstrap explícito de un solo uso, sin credenciales por defecto incrustadas.

Decisiones pendientes: MFA, política de sesión, recuperación de credenciales y procedimiento de certificados. No son bloqueantes para la implementación portable de la fase 1; sí deben resolverse antes de producción.

Referencias técnicas consultadas:

- Axum: https://docs.rs/axum/latest/axum/
- SQLx: https://docs.rs/sqlx/latest/sqlx/
- Crear proyectos Tauri: https://v2.tauri.app/start/create-project/
- Vite: https://vite.dev/guide/
- OWASP, almacenamiento de contraseñas: https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html

### Estructura propuesta del repositorio

```text
Cargo.toml                         # workspace Rust
apps/desktop/src-tauri/            # contenedor Tauri; nunca conecta directo a PostgreSQL
apps/desktop/ui/                  # interfaz React + TypeScript
services/api/                      # HTTP API y composición de dependencias
crates/domain/                     # entidades, invariantes y tipos de dominio
crates/application/                # casos de uso y autorización
crates/infrastructure/             # persistencia y adaptadores
migrations/postgresql/             # esquema versionado
tests/integration/                 # API, base de datos, permisos e aislamiento
docs/openapi/                      # contrato publicado
ops/                               # instalación, actualización, copias y restauración
```

Se aprobó separar el cliente del servidor en el workspace para poder instalar y actualizar cada producto por separado. React + TypeScript, Vite y pnpm están seleccionados; la versión concreta de Tauri y los certificados de red se fijarán en el diseño de implementación.

### Contrato HTTP inicial

- Prefijo `/api/v1`; JSON UTF-8 y contrato OpenAPI como fuente publicada para cliente y servicio (decisión aprobada).
- Las llamadas autenticadas usan `Authorization: Bearer <token_opaco>`. El servidor valida usuario, membresía, empresa, recurso y permiso en cada solicitud.
- Rutas iniciales incluidas en fase 1:

| Operación | Método y ruta | Alcance/condición |
|---|---|---|
| Iniciar/cerrar sesión | `POST /api/v1/auth/sessions`, `DELETE /api/v1/auth/sessions/current` | Credenciales locales; token opaco revocable en el servidor. |
| Perfil y contraseña | `GET /api/v1/users/me`, `POST /api/v1/users/me/password` | Cambio obligatorio para contraseñas temporales. |
| Usuarios y roles | `GET/POST /api/v1/users`, `PATCH /api/v1/users/{user_id}`, `GET/POST /api/v1/roles`, `PUT /api/v1/roles/{role_id}/permissions` | Administración organizacional auditada. |
| Empresas | `GET/POST /api/v1/companies`, `GET/PATCH /api/v1/companies/{company_id}` | Solo empresas de la organización instalada. |
| Membresías y roles | `GET/POST /api/v1/companies/{company_id}/members`, `PUT /api/v1/companies/{company_id}/members/{user_id}/roles`, `PUT /api/v1/organization/members/{user_id}/roles` | Asignaciones validadas por organización/empresa y auditadas. |
| Configuración y monedas | `GET/PATCH /api/v1/companies/{company_id}`, `GET/PUT /api/v1/companies/{company_id}/currencies` | Empresa autorizada; no aplicar reglas legales automáticamente. |
| Ejercicios y períodos | `GET/POST /api/v1/companies/{company_id}/fiscal-years`, `GET/POST /api/v1/companies/{company_id}/fiscal-years/{year_id}/periods` | Fechas y relaciones validadas en servicio y base de datos. |
| Estado de período | `POST /api/v1/companies/{company_id}/periods/{period_id}/close`, `POST /api/v1/companies/{company_id}/periods/{period_id}/reopen` | Permiso explícito; reapertura exige motivo y auditoría. |
| Plan de cuentas | `GET/POST /api/v1/companies/{company_id}/accounts`, `GET/PATCH /api/v1/companies/{company_id}/accounts/{account_id}` | Restricciones de jerarquía, códigos únicos y claves foráneas por empresa. |
| Bitácora | `GET /api/v1/companies/{company_id}/audit-events`, `GET /api/v1/organization/audit-events` | Solo lectura, paginada y autorizada por empresa/organización. |

- Respuestas de error siguen un formato JSON estable con código, mensaje seguro, identificador de correlación y errores de campo opcionales. No revelan si existe un recurso de otra empresa; duplicados/estados incompatibles producen conflicto y datos inválidos errores de validación.
- Listados paginados y limitados por permiso/empresa; orden y filtros permitidos quedan documentados en OpenAPI. Toda operación crítica se audita en el servidor.
- No se permite borrar datos con historial de forma destructiva. La UI muestra éxito solo cuando el servidor confirma la transacción; no se guardan credenciales de base de datos en el cliente.

Este contrato se mantiene en `docs/openapi/v1.yaml` y debe actualizarse junto con cada cambio de endpoint. Las rutas adicionales quedan fuera de fase 1 y requieren una actualización del contrato.

### Despliegue local recomendado, sujeto a confirmación

- Servicio API y PostgreSQL se ejecutan en el equipo servidor del despacho; PostgreSQL acepta conexiones solo desde el servicio, no desde la LAN ni los clientes.
- El API se ejecuta como servicio de fondo del sistema operativo y expone únicamente la interfaz/red local autorizada. Comunicación cliente-servidor cifrada; el procedimiento de emisión, instalación y renovación de certificados se debe definir según el sistema operativo.
- Cada cliente Tauri se instala como aplicación de escritorio y utiliza el nombre/IP del servidor configurado. No guardar datos contables oficiales en una base local del cliente.
- Autenticación seleccionada: cuentas locales del despacho con Argon2id y sesiones opacas revocables. Tokens del cliente se guardan en el almacén seguro del sistema operativo cuando esté disponible; MFA, recuperación y política de expiración quedan por definir antes de producción.
- Actualización manual controlada seleccionada: versiones de servidor y cliente coordinadas, instaladores firmados, respaldo antes de actualizar la base y procedimiento de recuperación. Las migraciones no se ejecutan sin control de compatibilidad.
- Respaldo cifrado y restauración de prueba son requisitos de operación; destino, retención, RPO/RTO y responsable no se pueden fijar sin datos del despacho.

## 8. Plan de pruebas y criterios de aceptación de fase 1

### Casos obligatorios

1. Crear una organización y dos empresas con planes de cuentas diferentes; comprobar separación de configuración y lecturas.
2. Asignar un usuario a una sola empresa y otro a ambas; validar exactamente lo que puede leer y modificar cada uno.
3. Manipular el identificador de empresa en URL, cuerpo, filtros y relaciones; rechazar acceso y modificación cruzados.
4. Intentar vincular una cuenta, período, rol o empresa de otra compañía; el servicio y la base de datos rechazan la operación.
5. Permitir el mismo código de cuenta en empresas distintas y rechazar duplicados dentro de una empresa.
6. Denegar accesos de usuarios suspendidos, membresías vencidas y permisos insuficientes; ocultar botones no basta y la API también debe denegar.
7. Verificar que cambiar empresa en un cliente no conserva datos ni autorización previos.
8. Cambios de configuración, asignaciones y cierres generan auditoría con actor/fecha/empresa; los logs no contienen contraseñas ni secretos.
9. Probar dos clientes simultáneos contra el servicio: altas concurrentes, conflictos de unicidad y consistencia transaccional.
10. Probar periodos superpuestos, fechas fuera del ejercicio, intento de borrar datos referenciados y reapertura sin permiso.

### Criterio de salida

- Organización, empresas, usuarios, roles, permisos, configuración, monedas, ejercicios, períodos y planes de cuentas disponibles por servicio central.
- Aislamiento multiempresa probado mediante integración y constraints persistidos, incluidos IDs manipulados y referencias cruzadas.
- Auditoría de acciones críticas, pruebas de concurrencia inicial y documentación para instalar/operar el servicio y conectar dos clientes.
- No se activa cálculo normativo; no se usan ejemplos reales inexistentes.
- Pruebas de respaldo/restauración y procedimientos operativos definidos antes de producción, con objetivos RPO/RTO aprobados por el despacho.

## 9. Decisiones de producto pendientes

Priorizar antes de cerrar arquitectura y backlog:

1. Acordado: una organización por instalación; diseño de dominio, aislamiento, permisos y pruebas aprobado.
2. Acordado: API en Rust y base de datos PostgreSQL.
3. Sistema operativo del servidor por definir; identificar equipo disponible y confirmar sistema objetivo antes de empaquetar el servicio.
4. Acordado: React + TypeScript, workspace de repositorio, REST/OpenAPI, cuentas locales, servicio nativo y actualizaciones manuales.
5. Acordado: Axum, SQLx, Vite, pnpm, Argon2id y sesiones opacas revocables.
6. Definir MFA, recuperación de credenciales, política de sesión y certificados para la red local antes de producción.
7. Definir formato/estructura del plan de cuentas inicial y quién lo valida profesionalmente. No hay ejemplos anonimizados disponibles.
8. Confirmar frecuencia de períodos contables por defecto (se recomienda generación mensual configurable, sin impedir ejercicios no calendario) y política para abrir/cerrar/reabrir.
9. Definir volúmenes esperados, objetivos medibles de rendimiento/disponibilidad y retención, RPO/RTO, respaldos externos y responsables de operación.
10. Definir si se importarán históricos y saldos iniciales en una entrega posterior, y formatos de exportación requeridos.

**Alcance autorizado:** implementar la plataforma en modo portable conforme a este diseño aprobado. El empaquetado/instalador nativo del servidor, certificados de producción, MFA y objetivos de continuidad permanecen pendientes hasta conocer la infraestructura del despacho.