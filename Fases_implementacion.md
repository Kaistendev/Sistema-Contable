# Fases de implementación del sistema contable

Plan de entregas incrementales para el sistema contable multiempresa de un despacho venezolano. La aplicación es de escritorio y los puestos se conectan por la red local a un servicio API central y una base de datos del despacho; no es SaaS.

El trabajo se detiene al terminar cada fase para presentar un resumen y esperar indicaciones antes de iniciar la siguiente. Las fases 0–7 están implementadas; queda pendiente ejecutar las pruebas de integración de las fases 4–7 contra una base PostgreSQL desechable y probar respaldos/restauración. Las reglas fiscales, laborales o contables solo se activarán con fuente, versión, vigencia y aprobación profesional.

## Fase 0 — Descubrimiento y validación

**Objetivo:** revisar requisitos, alcance, actores y decisiones pendientes antes de construir módulos.

**Tareas:**

- Confirmar modelo despacho–organización–empresas, usuarios, jurisdicción inicial y procesos incluidos.
- Identificar contradicciones, campos faltantes y decisiones de negocio pendientes, priorizadas por impacto.
- Recopilar ejemplos anonimizados de facturas, libros, formatos y reportes; mientras no estén disponibles, usar datos sintéticos.
- Revisar plan de cuentas, políticas y requisitos con un profesional contable/tributario cuando correspondan.
- Proponer modelo lógico/ER, matriz de permisos, arquitectura, aislamiento multiempresa y estrategia de pruebas.
- Definir migración futura de saldos iniciales y backlog ordenado por dependencias.

**Criterio de salida:** alcance, arquitectura, modelo de datos, aislamiento y plan de pruebas revisados y aprobados; backlog priorizado.

## Fase 1 — Plataforma y núcleo multiempresa

**Objetivo:** permitir que una organización administre empresas, usuarios y configuración separada con aislamiento verificable.

**Tareas:**

- Definir workspace, contrato versionado Tauri–API, tecnologías, autenticación, instalación del servidor, actualizaciones y operación en red local.
- Implementar organización, empresas, usuarios, roles, permisos y asignaciones por empresa.
- Aislar lecturas y escrituras en el servicio y reforzar relaciones por empresa con claves foráneas compuestas.
- Añadir configuración, monedas, ejercicios y períodos, planes de cuentas independientes y auditoría básica.
- Probar autorización y referencias cruzadas manipuladas, concurrencia inicial y clientes conectados al mismo servicio.

**Criterio de salida:** una organización crea varias empresas; usuarios autorizados ven únicamente sus empresas; configuración y planes de cuentas permanecen separados.

## Fase 2 — Motor contable

**Objetivo:** registrar asientos balanceados como núcleo compartido de los módulos posteriores.

**Tareas:**

- Implementar asientos manuales y líneas con importes decimales exactos y validación Debe/Haber.
- Validar que las cuentas pertenezcan a la empresa y al período correspondiente.
- Añadir estados, contabilización atómica, idempotencia y protección de asientos contabilizados.
- Permitir correcciones mediante reversos auditables.
- Generar Libro Diario, Libro Mayor y balance de comprobación desde el libro mayor.

**Criterio de salida:** asientos balanceados correctos, descuadrados/referencias cruzadas rechazados, reversos trazables e informes conciliados.

**Estado:** completada. Incluye importes exactos `NUMERIC(28,8)` sin redondeo, límites de dominio de ocho decimales, estados `draft/posted/reversed`, claves idempotentes, validación de cuentas y períodos, reversos con motivo auditado, y reportes por fechas. La aplicación Tauri permite registrar y contabilizar asientos y consultar los tres libros básicos.

primero los test y luego la implementacion.

una vez terminada detente

## Fase 3 — Compras, ventas y tributación básica

**Objetivo:** registrar documentos comerciales una sola vez y producir auxiliares y asientos trazables.

**Tareas:**

- Incorporar terceros, compras, ventas, líneas, documentos vinculados y secuencias por empresa.
- Configurar impuestos y retenciones sin tasas codificadas como constantes.
- Versionar reglas con fuente, vigencia, aprobación y estados que impidan usar reglas pendientes.
- Generar auxiliares, asientos y libros de compras/ventas como una operación atómica.
- Preservar las condiciones aplicadas a cada documento histórico.

**Criterio de salida:** cada documento aprobado/contabilizado produce auxiliares y asientos sin duplicados, conciliables con el documento origen.

**Estado:** completada. Incluye terceros con roles cliente/proveedor por empresa, reglas de impuestos y retenciones versionadas con fuente, vigencia y aprobación, documentos de compra/venta con secuencia empresarial y notas vinculadas, captura histórica de reglas, auxiliar inicial de saldos, contabilización atómica e idempotente, vínculo al asiento fuente y libros de compras/ventas. La conversión a moneda funcional usa tasa explícita y precisión decimal exacta, sin redondeo. La UI Tauri ofrece formularios y flujo de revisión; el contrato está en `docs/openapi/v1.yaml`.

**Verificación:** cinco pruebas de integración PostgreSQL cubren terceros multirol y aislamiento, rechazo de reglas sin fuente o pendientes, compra local, venta en moneda extranjera, notas vinculadas, versiones históricas, idempotencia, asientos y libros conciliados; también pasan formato Rust y build React/Vite.

**Límites:** no se incluyen tasas legales venezolanas, documentos de referencia anonimizados ni validación profesional de reglas reales. Las reglas se asignan por empresa y tipo de operación; aún no se configuran por tercero/condición fiscal ni se aplican varias reglas simultáneas por línea. Tampoco se implementaron comprobantes ni reportes separados de retenciones. No habilitar procesos fiscales oficiales hasta contar con aprobación normativa y completar esos casos de uso.

primero los test y luego la implementacion.

una vez terminada detente

## Fase 4 — Tesorería y auxiliares

**Objetivo:** registrar cobros y pagos y mantener saldos pendientes conciliados.

**Tareas:**

- Implementar cuentas por cobrar/pagar, bancos y caja.
- Registrar cobros y pagos parciales o totales, aplicables a una o varias facturas.
- Mantener movimientos, asientos, auditoría e idempotencia de forma transaccional.
- Incorporar conciliación básica o importación de extractos solo si se aprueba su alcance.

**Criterio de salida:** aplicaciones, saldos pendientes y auxiliares concilian con las cuentas de control.

**Estado:** implementación completada. Incluye cuentas de banco/caja enlazadas al plan contable, saldos abiertos por cobrar/pagar, cobros y pagos parciales o totales aplicables a varios documentos, transferencias, asientos contabilizados, auditoría, permisos e idempotencia transaccional. La aplicación muestra saldos y movimientos; el diario conserva el vínculo al movimiento fuente.

**Verificación:** pasan las pruebas unitarias del API (incluidos precisión decimal y límites de escala), compilan las pruebas de integración de cobros parciales, idempotencia, sobreaplicación, aislamiento multiempresa y transferencias; también pasan `cargo fmt --all` y el build TypeScript/Vite. Las pruebas PostgreSQL no se ejecutaron porque `TEST_DATABASE_URL` no está configurada.

**Límites:** la tasa de cobro/pago debe coincidir con la del documento y no se reconocen diferencias cambiarias; no se han añadido saldos iniciales de bancos/caja, importación de extractos ni conciliación bancaria. Los saldos de tesorería reflejan los movimientos registrados por el módulo.

## Fase 5 — Reportes, cierres y trazabilidad

**Objetivo:** generar reportes reconciliables y controlar cierres de períodos.

**Tareas:**

- Implementar estados financieros y exportaciones aprobadas.
- Permitir rastrear reportes hasta movimientos, asientos y documentos fuente.
- Cerrar períodos; bloquear contabilizaciones ordinarias y permitir reaperturas autorizadas, justificadas y auditadas.
- Registrar parámetros, usuario, fecha y versión del reporte cuando corresponda.

**Criterio de salida:** un período completo puede revisarse, conciliarse y cerrarse de forma controlada.

**Estado:** implementación completada. Incluye estado de resultados por período y estado de situación acumulado a la fecha, saldos por clase contable, resultado acumulado, diferencia de balance visible y líneas trazables a asientos, documentos comerciales y movimientos de tesorería. Las ejecuciones guardan filtros, usuario, fecha, moneda y versión en snapshots inmutables; pueden recuperarse por identificador y exportarse a CSV con metadatos. La UI presenta los estados y mantiene el flujo de cierre/reapertura con motivo; el cierre bloquea la contabilización ordinaria y la reapertura requiere permiso y deja auditoría.

**Verificación:** pasan las pruebas unitarias del API, incluido clasificación de reportes y protección del CSV; compilan las pruebas de integración PostgreSQL para snapshots, balance, referencias fuente, exportación, auditoría y reaperturas justificadas. También pasan formato Rust y build TypeScript/Vite. Las pruebas PostgreSQL no se ejecutaron porque `TEST_DATABASE_URL` no está configurada.

**Límites:** la clasificación financiera depende de las clases `asset`, `liability`, `equity`, `revenue`/`income` y `expense`/`cost` configuradas en el plan de cuentas; deben validarse con un profesional antes de usar datos reales. El estado de situación usa movimientos acumulados hasta la fecha final; los formatos exportables se limitan a CSV y no se certifica cumplimiento de un marco contable o formato legal específico.

primero los test y luego la implementacion.

una vez terminada detente

## Fase 6 — Activos, gestión laboral y costos

**Objetivo:** incorporar cálculos reproducibles sin alterar el núcleo contable ni inventar reglas.

**Tareas:**

- Gestionar activos, movimientos y depreciación con políticas aprobadas.
- Mantener empleados, historial salarial y resultados de cálculos laborales con permisos granulares.
- Implementar estructuras y asignaciones de costos para servicios/producción con bases explícitas.
- Versionar metodologías y reglas; requerir revisión profesional y preservar trazabilidad.

**Criterio de salida:** cálculos reproducibles y trazables, accesos laborales restringidos y reglas validadas por especialistas.

**Estado:** implementación completada. Incluye metodologías versionadas con fuente, vigencia, aprobación y protección inmutable; activos y mejoras enlazados a movimientos fuente; calendarios de depreciación mensual que distribuyen exactamente las fracciones a ocho decimales y conservan snapshots idempotentes. Incluye empleados y salarios con permisos laborales separados, captura inmutable de resultados laborales revisados externamente y estructuras/corridas de costo con componentes, cantidades, tarifas, bases de asignación y versiones auditables. La UI de empresa permite operar los tres módulos; los importes usan monedas habilitadas por empresa.

**Verificación:** pasan las pruebas unitarias del API, incluidas distribución exacta de depreciación, depreciación de mejoras y rechazo de costo unitario que requeriría redondeo. Compila la prueba de integración PostgreSQL que cubre permisos, aislamiento, aprobación de metodología, mejora, calendario idempotente, historial salarial, resultado laboral y corrida de costos; también pasan formato Rust y build TypeScript/Vite. No se ejecutó contra PostgreSQL porque `TEST_DATABASE_URL` no está configurada.

**Límites:** solo se registra el tipo de movimiento `improvement`; disposiciones, deterioro y revaluaciones quedan pendientes. Los calendarios no generan asientos contables automáticamente. El módulo laboral conserva resultados calculados y revisados fuera del sistema, sin automatizar prestaciones, vacaciones, liquidaciones ni normativa. La aprobación guarda una referencia de revisión, pero no verifica la acreditación del aprobador. El costo unitario se rechaza si no cabe exactamente en ocho decimales; no se redondea.

primero los test y luego la implementacion.

una vez terminada detente

## Fase 7 — Ajustes y evaluación de consolidación

**Objetivo:** mantener ajustes fiscales y reexpresión separados de la contabilidad histórica; evaluar la consolidación solo si se aprueba.

**Tareas:**

- Implementar corridas de ajuste con metodología versionada, períodos definidos, fuentes e índices validados y papeles de trabajo trazables.
- Mantener separados los modelos y reportes de ajustes fiscales y reexpresión financiera.
- Evaluar consolidación multiempresa, eliminaciones intercompañía y permisos antes de decidir su implementación.
- Probar vigencias, reproducibilidad, revisión profesional, respaldos y restauración.

**Criterio de salida:** resultados separados de la contabilidad histórica, metodología versionada y revisión profesional documentada; la consolidación requiere aprobación específica.

primero los test y luego la implementacion.

una vez terminada detente

**Estado:** implementación completada con alcance parametrizado. Incluye metodologías distintas y versionadas para ajuste fiscal y reexpresión, observaciones de índices con fuente/referencia y aprobación profesional documentada, y corridas por período cerrado con papeles de trabajo enlazados a líneas contabilizadas de la misma empresa. Los importes de origen se validan contra el mayor; las corridas son idempotentes, preservan índices/metodología/importes usados y requieren revisión antes de marcarse revisadas. Los modelos y consultas se separan por tipo, y ningún resultado modifica asientos, el mayor ni los reportes financieros históricos. La consolidación multiempresa no se implementa: queda sujeta a aprobación específica.

**Verificación:** pasan las pruebas unitarias de cálculo exacto y rechazo de precisión no representable, `cargo fmt --all --check`, compilación de la integración PostgreSQL y build TypeScript/Vite. No se ejecutó la integración ni se verificaron respaldos/restauración porque `TEST_DATABASE_URL` no está configurada y no hay un entorno de respaldo desechable disponible.

**Límites:** solo está implementado el método genérico `indexed_amount` con aritmética exacta a ocho decimales; no hay fórmulas fiscales venezolanas, índices oficiales precargados ni validación externa de referencias. Las bases deben coincidir exactamente con una línea del mayor contabilizado, los períodos deben estar cerrados y se rechaza cualquier resultado que requiera redondeo. La acreditación profesional depende del proceso y permisos del despacho; el sistema guarda la referencia, pero no verifica la licencia del revisor. La consolidación y sus eliminaciones intercompañía no están aprobadas ni implementadas.

## Criterios transversales de entrega

- Probar aislamiento multiempresa en cada entrega, también con identificadores manipulados y referencias cruzadas.
- Usar representación decimal exacta para importes y transacciones atómicas para operaciones contables.
- Auditar acciones críticas; proteger asientos contabilizados y períodos cerrados.
- No activar reglas legales pendientes de revisión ni sobrescribir condiciones históricas.
- Añadir pruebas unitarias, de integración y autorización proporcionales al riesgo de la fase.
- Antes de producción, definir respaldos, restauración, retención, RPO/RTO, cifrado y responsables operativos.