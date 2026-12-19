# Fases de implementación del sistema contable

Plan de entregas incrementales para el sistema contable multiempresa de un despacho venezolano. La aplicación es de escritorio y los puestos se conectan por la red local a un servicio API central y una base de datos del despacho; no es SaaS.

El trabajo se detiene al terminar cada fase para presentar un resumen y esperar indicaciones antes de iniciar la siguiente. Las fases 0–3 están completas; la **Fase 4** queda pendiente de indicación. Las reglas fiscales, laborales o contables solo se activarán con fuente, versión, vigencia y aprobación profesional.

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

## Fase 5 — Reportes, cierres y trazabilidad

**Objetivo:** generar reportes reconciliables y controlar cierres de períodos.

**Tareas:**

- Implementar estados financieros y exportaciones aprobadas.
- Permitir rastrear reportes hasta movimientos, asientos y documentos fuente.
- Cerrar períodos; bloquear contabilizaciones ordinarias y permitir reaperturas autorizadas, justificadas y auditadas.
- Registrar parámetros, usuario, fecha y versión del reporte cuando corresponda.

**Criterio de salida:** un período completo puede revisarse, conciliarse y cerrarse de forma controlada.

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

## Criterios transversales de entrega

- Probar aislamiento multiempresa en cada entrega, también con identificadores manipulados y referencias cruzadas.
- Usar representación decimal exacta para importes y transacciones atómicas para operaciones contables.
- Auditar acciones críticas; proteger asientos contabilizados y períodos cerrados.
- No activar reglas legales pendientes de revisión ni sobrescribir condiciones históricas.
- Añadir pruebas unitarias, de integración y autorización proporcionales al riesgo de la fase.
- Antes de producción, definir respaldos, restauración, retención, RPO/RTO, cifrado y responsables operativos.