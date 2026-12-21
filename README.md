# Sistema Contable multiempresa

Aplicación de escritorio para un despacho contable venezolano. Los clientes Tauri se conectan por la red local al servicio central; ningún cliente tiene conexión directa con PostgreSQL.

## Alcance implementado

Esta entrega implementa las fases 0–7: plataforma multiempresa y auditoría; contabilidad, compras/ventas y tesorería; reportes y cierres; activos, laboral, costos; y corridas de ajustes fiscales y reexpresión separadas del mayor. La conciliación bancaria, la importación de extractos y la consolidación multiempresa no forman parte del alcance aprobado.

Stack aprobado: Rust/Axum, PostgreSQL/SQLx, Tauri con React/TypeScript, Vite y pnpm. El sistema operativo del servidor aún no está decidido; el API puede ejecutarse como proceso portable y se difiere el instalador como servicio nativo específico.

## Requisitos para desarrollo

- Rust estable compatible con `rust-version` de `Cargo.toml`.
- PostgreSQL en una base de datos de desarrollo desechable.
- Node.js y pnpm.
- WebView2 Runtime para ejecutar el cliente Tauri en Windows.

No se incluyen credenciales ni datos de empresas reales. El archivo `.env` local está excluido de Git; `.env.example` contiene solo valores de muestra. El bootstrap inicial pide la contraseña de forma interactiva y no acepta una contraseña por defecto.

## Preparar el servidor de desarrollo

Completa las credenciales de PostgreSQL en `.env` (o copia `.env.example`). `DATABASE_URL` identifica la base y el usuario de la aplicación; `DATABASE_ADMIN_URL` debe poder conectarse a PostgreSQL y crear bases de datos (`CREATEDB`). El rol indicado en `DATABASE_URL` debe existir y será el propietario de la nueva base. Codifica en URL los caracteres especiales de las contraseñas.

```powershell
if (-not (Test-Path .env)) { Copy-Item .env.example .env }
# Edita .env con las credenciales locales antes de iniciar.
```

Al ejecutar cualquier comando, el API crea la base si falta y aplica automáticamente las migraciones. `DATABASE_ADMIN_URL` puede apuntar a cualquier base del mismo servidor; el inicializador conecta a la base administrativa `postgres`. Si no se define, se intenta usar el usuario de `DATABASE_URL`, que entonces debe tener permiso `CREATEDB`.

Para probar la aplicación con datos sintéticos, deja `APP_ENV=development`, configura `DEMO_SEED_DATA=true` y una contraseña propia de al menos 12 caracteres en `DEMO_ADMIN_PASSWORD`. Al iniciar `serve` por primera vez en una base vacía, se crea una organización, empresa, monedas, año y períodos fiscales, cuentas contables y un asiento balanceado. El administrador debe cambiar su contraseña al ingresar. El seed no sobrescribe bases inicializadas y se rechaza fuera del entorno `development`; mantenlo desactivado para producción.

Sin seed de demostración, crea una organización y el administrador inicial. El proceso solicita y confirma la contraseña sin mostrarla:

```powershell
cargo run -p accounting-api -- bootstrap-admin --organization-name 'Despacho' --email 'admin@example.local' --display-name 'Administrador'
```

Inicia el API en loopback para desarrollo local:

```powershell
cargo run -p accounting-api -- serve
```

HTTP solo se permite en una dirección loopback. Para escuchar en la LAN se deben configurar juntos `TLS_CERT_FILE` y `TLS_KEY_FILE`; el servicio rechaza enlaces no loopback sin ambos archivos. La emisión/renovación de certificados y la instalación como servicio del sistema operativo se documentarán al confirmarse el equipo servidor. La base PostgreSQL debe aceptar conexiones únicamente desde el servicio API.

## Ejecutar el cliente

Instala dependencias del workspace y compila la interfaz:

```powershell
pnpm install
pnpm --dir apps/desktop/ui run build
```

Para iniciar la aplicación Tauri en desarrollo:

```powershell
pnpm --dir apps/desktop run dev
```

En la pantalla de acceso se indica la dirección del API. El token de sesión se mantiene en memoria y se descarta al cerrar la aplicación; no se guarda en `localStorage`. Las cuentas creadas por el administrador deben cambiar su contraseña temporal antes de usar el resto del sistema.

## Validación

Pruebas unitarias y de rutas sin base de datos:

```powershell
cargo test
cargo fmt --all --check
```

La prueba de integración necesita una base PostgreSQL desechable, aislada y accesible por `TEST_DATABASE_URL`:

```powershell
$env:TEST_DATABASE_URL = 'postgres://usuario:contraseña@127.0.0.1:5432/sistema_contable_test'
cargo test -p accounting-api --features postgres-integration --test platform_integration
```

La integración crea datos sintéticos y valida permisos, aislamiento, períodos, asientos balanceados, idempotencia concurrente, reversos y conciliación básica. No apuntes `TEST_DATABASE_URL` a una base con información real.

Para ejecutar explícitamente las pruebas integradas de las fases 2 a 7:

```powershell
cargo test -p accounting-domain --test journal
cargo test -p accounting-api --features postgres-integration --test accounting_integration
cargo test -p accounting-api --features postgres-integration --test commercial_integration
```

La integración comercial valida terceros multirol, reglas pendientes/aprobadas, compra/venta en moneda funcional y extranjera, notas vinculadas, idempotencia, capturas históricas, asientos y libros conciliados.

La cobertura de tesorería, reportes, activos, laboral, costos y ajustes verifica cálculos decimales, cierres/reaperturas auditados, snapshots, trazabilidad, permisos e aislamiento; las pruebas integradas requieren `TEST_DATABASE_URL`. Las corridas de fase 7 requieren períodos cerrados, metodologías e índices aprobados y líneas de asiento contabilizadas; permanecen como papeles de trabajo revisables y no modifican el mayor ni los estados financieros históricos.

El contrato REST/OpenAPI está en `docs/openapi/v1.yaml`.
El plan completo de fases y criterios de salida está en `Fases_implementacion.md`.

## Límites y decisiones pendientes

- Las reglas tributarias son configurables y solo se usan después de aprobación con fuente, versión y vigencia; no se incluyen tasas legales venezolanas predefinidas ni se garantiza cumplimiento fiscal. La aprobación profesional y la fuente legal real son responsabilidad del despacho; los datos de pruebas son sintéticos.
- En esta entrega las reglas aplican por empresa y tipo de operación, con una regla por línea; la selección por tercero/condición fiscal, varias reglas simultáneas, comprobantes y reportes separados de retenciones son trabajo pendiente antes de cubrir esos casos de uso.
- La conversión a moneda funcional usa la tasa ingresada y aritmética decimal exacta; no aplica redondeo ni determina tasas oficiales. Documentos en moneda funcional requieren tasa 1.
- Los cobros/pagos requieren aplicaciones completas a documentos de igual moneda y tasa; no se calculan diferencias cambiarias ni se registran saldos iniciales de banco/caja. Los saldos de tesorería reflejan los movimientos del módulo; no hay importación de extractos ni conciliación bancaria.
- Los ajustes solo admiten el método genérico de indexación exacta con observaciones y fuentes ingresadas y aprobadas por el despacho. No incluyen fórmulas fiscales venezolanas, índices oficiales precargados, validación externa de fuentes ni contabilización de resultados; consolidación y eliminaciones intercompañía siguen pendientes de aprobación.
- Se requiere revisión profesional del perfil normativo, las reglas tributarias y el plan de cuentas antes de usar datos reales.
- El sistema operativo del servidor, MFA, recuperación de credenciales, certificados de producción, respaldos, RPO/RTO y actualizaciones nativas quedan pendientes de decisión del despacho.
- No desplegar en producción antes de definir certificados, reglas de firewall, respaldos y restauración probada.