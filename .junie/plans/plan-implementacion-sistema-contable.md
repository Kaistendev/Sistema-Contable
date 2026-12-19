---
sessionId: session-261218-142329-1uo0
---

# Requisitos

### Objetivo
Implementar progresivamente el sistema contable multiempresa descrito en `Especificacion_requerimientos_sistema_contable_multiempresa.md`, para un despacho que administra empresas venezolanas. La aplicación será de escritorio, usada por varios puestos en una red local; no será SaaS. Rust/Tauri es la preferencia para el cliente de escritorio.

### Alcance
- Cubrir las fases 0–7 de la especificación, desde descubrimiento y plataforma multiempresa hasta ajustes y consolidación.
- Los usuarios iniciales son personal del despacho; los registros y la configuración contable se mantienen separados por empresa.
- Antes de implementar módulos, aprobar arquitectura, modelo de dominio, estrategia de aislamiento y plan de pruebas.
- No se incluyen inicialmente nómina integral, facturación electrónica integrada, presentación automática al SENIAT, integración bancaria automática, inventario avanzado ni consolidación avanzada salvo aprobación posterior.

### Criterios de aceptación globales
- Una organización puede administrar varias empresas sin consultas ni modificaciones cruzadas.
- Los módulos operativos alimentan un núcleo contable común y dejan trazabilidad al documento fuente.
- Los asientos y períodos cerrados están protegidos; las correcciones se realizan mediante procesos auditables.
- Importes con representación decimal exacta; reglas legales con fuente, versión, vigencia y aprobación profesional.
- Cada entrega tiene pruebas funcionales y de integración apropiadas, incluida validación multiempresa.

# Diseño técnico

### Contexto actual
La raíz del proyecto contiene únicamente `Especificacion_requerimientos_sistema_contable_multiempresa.md`; no hay código de aplicación, módulos o patrones existentes que extender. La especificación define las fases 0–7, el dominio y sus restricciones, y prohíbe asumir tecnologías o codificar reglas legales no aprobadas.

### Decisiones acordadas
- Aplicación de escritorio para red local; no SaaS.
- Arquitectura de cliente-servidor: puestos con cliente Tauri → servicio API local central → base de datos en infraestructura del despacho. El servicio central valida permisos, empresa activa y transacciones; los clientes no acceden directamente a la base de datos.
- Rust/Tauri es preferencia para el cliente. El lenguaje del servicio, motor de base de datos, mecanismo de instalación/actualización y autenticación quedan como decisiones de la fase 0, sujetas a aprobación antes de programar.
- El primer marco normativo es Venezuela. No implementar cálculos fiscales, laborales o contables sin fuentes y reglas versionadas y aprobadas.

### Propuesta
Definir primero estructura del repositorio, contratos entre el cliente y el servicio, modelo relacional y matriz de permisos. Construir luego la plataforma multiempresa y el motor de partida doble como base compartida. Los módulos de compras, ventas, tesorería, activos, laboral, costos y ajustes se integran mediante documentos y asientos trazables, sin mantener contabilidades paralelas. El servicio API será el límite de autorización y persistencia para todos los puestos de la red.

### Riesgos y mitigaciones
- **Acceso concurrente o caída del servidor local:** diseñar transacciones, errores de disponibilidad, backups y pruebas de restauración antes del despliegue.
- **Mezcla de datos entre empresas:** validar pertenencia y permisos en el servicio y persistir relaciones con integridad por empresa; probar acceso cruzado en todas las entregas.
- **Normativa no validada:** mantener reglas en borrador/deshabilitadas hasta validación profesional; no usar ejemplos inexistentes como datos reales. Actualmente no hay documentos de referencia disponibles.

# Pruebas

### Estrategia de validación
- Añadir pruebas unitarias, de integración y autorización en los módulos que se implementen; realizar pruebas entre varios clientes contra el servicio local.
- Probar desde las primeras fases que dos empresas de una organización conservan datos, configuración y plan de cuentas separados, incluso ante identificadores manipulados o referencias cruzadas.
- Probar transacciones atómicas, concurrencia, errores de red local, backups y restauración en entorno de prueba.
- Ejecutar casos contables y fiscales con datos sintéticos hasta disponer de documentos anonimizados y validación de profesionales.

### Casos clave
- Rechazar consulta, edición y asociación de registros de otra empresa; rechazar roles sin permiso.
- Rechazar asientos descuadrados, cuentas de otra empresa y contabilizaciones duplicadas; verificar reversos auditables.
- Verificar que períodos cerrados bloqueen contabilizaciones ordinarias y que reaperturas sean autorizadas y auditadas.
- Confirmar que cambios de reglas no alteren documentos históricos y que ninguna regla no aprobada se use en procesos oficiales.
- Conciliar auxiliares, asientos y reportes; comprobar recuperación mediante restauración de respaldo.

# Delivery Steps

### ✓ Step 1: Fase 0–1: validar diseño y establecer plataforma multiempresa
La arquitectura local y la plataforma permiten crear una organización, varias empresas, usuarios autorizados y configuraciones separadas.

- Revisar y convertir la especificación en requisitos priorizados, decisiones pendientes, modelo de dominio/ER, matriz de permisos y criterios de aceptación; obtener aprobación antes de desarrollar la plataforma.
- Definir estructura del repositorio y contratos cliente Tauri–servicio API; seleccionar y documentar tecnologías del servicio y base de datos, instalación en servidor del despacho, autenticación, actualización y operación en red local.
- Implementar organización, empresas, usuarios, roles y permisos; aplicar aislamiento empresarial en el servicio y en las relaciones persistidas.
- Añadir configuración, monedas, ejercicios y períodos, plan de cuentas por empresa y auditoría básica.
- Probar dos clientes conectados al servicio, acceso permitido/denegado entre empresas, concurrencia inicial y validación del criterio de salida de fase 1.

### ✓ Step 2: Fase 2: implementar el motor contable
El núcleo contable registra y consulta asientos balanceados, con estados, reversos y libros básicos.

- Crear asientos manuales y líneas con importes decimales exactos, validación Debe/Haber y pertenencia de las cuentas a la empresa.
- Implementar flujo de estados, contabilización atómica, idempotencia y protección de asientos contabilizados; permitir correcciones mediante reversos.
- Generar Libro Diario, Libro Mayor y balance de comprobación a partir del libro mayor.
- Probar asientos balanceados y descuadrados, duplicados, reversos, referencias cruzadas y conciliación con saldos esperados.

primero los test y luego la implementacion.

una vez terminada detente

### ✓ Step 3: Fase 3: integrar compras, ventas y tributación básica
Los documentos de compra y venta producen auxiliares y asientos trazables mediante reglas versionadas.

- Incorporar terceros, documentos y líneas de compra/venta, impuestos configurables, notas vinculadas y secuencias por empresa.
- Implementar reglas de contabilización y tributarias con fuente, versión, vigencia, aprobación y estados que impidan usar reglas pendientes.
- Generar auxiliares, asientos y libros de compras/ventas como una operación atómica, preservando las condiciones usadas históricamente.
- Probar facturas de compra y venta, impuestos, notas de crédito, reglas actualizadas, ausencia de duplicados y conciliación entre documento, auxiliar y asiento.

primero los test y luego la implementacion.

una vez terminada detente

### * Step 4: Fase 4: añadir tesorería y auxiliares de saldos
Cobros y pagos aplican saldos parcial o totalmente a facturas y concilian con las cuentas de control.

- Implementar cuentas por cobrar/pagar, bancos y caja, cobros/pagos parciales y aplicaciones a una o varias facturas.
- Registrar movimientos y asientos relacionados con integridad transaccional, auditoría e idempotencia.
- Incluir conciliación básica o importación de extractos solo según el alcance aprobado en fase 0.
- Probar aplicaciones parciales/totales, saldos pendientes, duplicados y conciliación de auxiliares con cuentas de control.

primero los test y luego la implementacion.

una vez terminada detente

###   Step 5: Fase 5: completar reportes, cierres y trazabilidad
Los usuarios autorizados generan reportes reconciliables y cierran períodos de forma controlada.

- Implementar estados financieros, exportaciones aprobadas y trazabilidad desde el reporte a movimientos, asientos y documentos origen.
- Añadir cierre de período, bloqueos de contabilización y reaperturas autorizadas con motivo y auditoría.
- Registrar parámetros, usuario, fecha y versión de los reportes generados cuando corresponda.
- Probar un período completo, restricciones sobre períodos cerrados, permisos de reapertura y conciliación de reportes con los registros de origen.

primero los test y luego la implementacion.

una vez terminada detente


###   Step 6: Fase 6: incorporar activos, gestión laboral y costos
Los módulos de activos, laboral y costos mantienen cálculos reproducibles sin alterar el núcleo contable ni inventar reglas.

- Implementar activos fijos, movimientos y depreciación como proceso parametrizado, sujeto a política aprobada.
- Implementar empleados, historial salarial y registros de cálculos laborales; aislar datos sensibles con permisos granulares.
- Incorporar estructuras, componentes y resultados de costos para servicios/producción, con bases de asignación explícitas.
- Versionar metodología y reglas, requerir revisión profesional y probar reproducción de cálculos, permisos laborales y trazabilidad.

primero los test y luego la implementacion.

una vez terminada detente

###   Step 7: Fase 7: implementar ajustes y evaluar consolidación
Los procesos de ajuste fiscal y reexpresión se mantienen separados de la contabilidad histórica y la consolidación solo se habilita si se aprueba.

- Implementar corridas de ajuste con metodología versionada, períodos definidos, índices/fuentes validados y papeles de trabajo trazables.
- Mantener separados los modelos, resultados y reportes de ajustes fiscales y reexpresión financiera.
- Evaluar consolidación multiempresa como alcance sujeto a aprobación, incluyendo eliminaciones intercompañía y controles de acceso, antes de implementarla.
- Probar fuentes y vigencias, reproducibilidad de corridas, separación de resultados, revisión profesional y restauración de respaldos.

primero los test y luego la implementacion.

una vez terminada detente