# Especificación de requisitos y análisis funcional

## Sistema integral de gestión contable, tributaria, laboral y de costos multiempresa

**Documento para agente de desarrollo**  
**Versión:** 1.0  
**Fecha:** 18 de diciembre de 2026  
**Estado:** Borrador funcional para revisión y descomposición técnica  
**Jurisdicción inicial asumida:** Venezuela  
**Nombre de referencia del caso de uso:** ClimaSol Servicios, C.A.

---

## 0. Instrucciones para el agente de desarrollo

Este documento define el alcance funcional y las reglas de negocio iniciales. Debe utilizarse como fuente de requisitos para elaborar el plan técnico, el modelo de datos definitivo, los contratos de API y las pruebas.

### Instrucciones obligatorias

1. **No elegir ni introducir un stack tecnológico por inferencia.** La especificación es deliberadamente agnóstica de tecnología. Las decisiones de lenguaje, framework, base de datos, despliegue y arquitectura deben documentarse en una propuesta técnica separada.
2. No comenzar implementando todos los módulos a la vez. Primero producir un plan por fases, un modelo de dominio revisado y una matriz de dependencias.
3. No inventar reglas tributarias, laborales o contables. Cuando una fórmula dependa de la ley, una providencia, un boletín VEN-NIF o una política de la empresa, debe existir una especificación aprobada, versionada y con vigencia.
4. No codificar porcentajes, tasas de cambio, índices de inflación, días de prestaciones, fórmulas de vacaciones, reglas de retención ni formatos fiscales como constantes permanentes del programa.
5. Todo importe contable debe utilizar representación decimal exacta; no utilizar tipos binarios de punto flotante para importes monetarios.
6. Toda operación que genere documentos, movimientos auxiliares y asientos contables debe ser atómica: no dejar registros parcialmente aplicados.
7. Los asientos contabilizados y los períodos cerrados deben protegerse contra modificaciones ordinarias. Las correcciones deben realizarse mediante reversos o asientos de ajuste auditables.
8. Cada registro empresarial debe estar aislado por empresa. Nunca confiar únicamente en el identificador de empresa enviado por la interfaz; validar la pertenencia y los permisos en el servidor.
9. Implementar primero el libro mayor y el motor de partida doble. Los módulos operativos deben integrarse con ese núcleo en lugar de crear contabilidades paralelas.
10. Antes de implementar una regla legal, registrar su fuente, versión, fecha de publicación, fecha de vigencia, fecha de revisión y responsable de aprobación.

### Entregables que el agente debe producir antes de programar

- Lista de preguntas y decisiones de negocio pendientes, priorizadas por impacto.
- Diagrama de contexto y arquitectura propuesta.
- Modelo entidad-relación lógico y diccionario de datos.
- Matriz de permisos por rol, empresa, módulo y acción.
- Diseño del motor contable y de las reglas de contabilización.
- Especificación de estados y transiciones para documentos, asientos y períodos.
- Estrategia de migración de saldos iniciales.
- Matriz de pruebas funcionales, contables, fiscales, de seguridad y de aislamiento multiempresa.
- Plan de implementación por fases con criterios de aceptación.

---

# 1. Resumen ejecutivo

Se requiere construir una plataforma para administrar la información contable, tributaria, financiera, laboral y de costos de varias empresas desde una misma aplicación.

Una organización o despacho podrá gestionar varias entidades legales. Cada empresa tendrá su propia contabilidad, plan de cuentas, ejercicios, períodos, documentos, terceros, impuestos, empleados, bancos, costos y reportes. Los usuarios podrán tener acceso a una o varias empresas mediante permisos específicos.

La aplicación deberá centralizar los registros operativos y convertirlos en información contable trazable. Por ejemplo, una factura de compra se registra una sola vez; el sistema calcula los impuestos configurados, actualiza el auxiliar correspondiente y, cuando se contabiliza, genera el asiento que alimenta el Libro Diario, el Libro Mayor y los estados financieros.

El producto se plantea inicialmente para el contexto venezolano por los conceptos de IVA, ISLR, retenciones, VEN-NIF, ajustes por inflación y prestaciones sociales mencionados en el alcance. El diseño deberá permitir parametrizar otras jurisdicciones en el futuro, pero no se considera que la primera versión deba implementar automáticamente la legislación de otros países.

## 1.1. Objetivo general

Desarrollar un sistema multiempresa que permita registrar, procesar, controlar, consultar y reportar las operaciones económicas de cada compañía, manteniendo integridad contable, trazabilidad documental, seguridad y capacidad de actualización normativa.

## 1.2. Objetivos específicos

- Administrar organizaciones, empresas, usuarios, roles y permisos.
- Gestionar compras, ventas, clientes, proveedores, impuestos y retenciones.
- Mantener un plan de cuentas independiente por empresa.
- Registrar asientos manuales y generar asientos automáticos.
- Producir Libro Diario, Libro Mayor, balance de comprobación y estados financieros.
- Manejar monedas funcionales, de transacción y de presentación.
- Gestionar ejercicios, períodos, cierres y reaperturas autorizadas.
- Realizar ajustes fiscales y reexpresiones financieras como procesos separados.
- Gestionar empleados, historial salarial, prestaciones sociales y vacaciones.
- Calcular costos de servicios y de producción.
- Controlar bancos, cobros, pagos, cuentas por cobrar y cuentas por pagar.
- Mantener auditoría y trazabilidad desde un reporte hasta el documento original.

---

# 2. Alcance del producto

## 2.1. Módulos incluidos en el alcance objetivo

1. Administración multiempresa.
2. Usuarios, autenticación, roles y permisos.
3. Configuración de empresa y perfil normativo.
4. Gestión tributaria.
5. Contabilidad general.
6. Tesorería y auxiliares de cuentas por cobrar/pagar.
7. Activos fijos y depreciación.
8. Ajuste fiscal.
9. Ajuste financiero y reexpresión por inflación.
10. Gestión laboral: empleados, prestaciones sociales y vacaciones.
11. Estructura de costos de servicios y producción.
12. Reportes, auditoría y exportaciones.

## 2.2. Exclusiones iniciales o funcionalidades futuras

Salvo que se aprueben expresamente, no forman parte del primer MVP:

- Nómina integral con cálculo de todos los conceptos salariales y pagos recurrentes.
- Facturación electrónica integrada directamente con organismos fiscales o proveedores autorizados.
- Presentación automática de declaraciones ante el SENIAT.
- Integración bancaria automática mediante APIs de bancos.
- Consolidación financiera avanzada con eliminaciones intercompañía.
- Inventario avanzado con múltiples almacenes, lotes, series, producción MRP o planificación de demanda.
- Comercio electrónico, CRM y punto de venta.
- Gestión de auditorías externas como flujo completo.
- Aplicación móvil nativa, salvo que se apruebe en arquitectura.

La arquitectura no debe impedir estas extensiones.

## 2.3. Principios del producto

- **Multiempresa real:** cada entidad legal mantiene registros y configuración propios.
- **Fuente única de datos:** el documento de origen alimenta auxiliares, contabilidad e informes; no se duplican registros manualmente.
- **Partida doble:** todo asiento contabilizado debe cuadrar.
- **Trazabilidad:** cada importe debe poder rastrearse hasta su origen.
- **Configurabilidad:** reglas contables, fiscales y laborales deben ser parametrizables y versionadas.
- **Inmutabilidad contable:** no borrar ni alterar silenciosamente registros contabilizados.
- **Separación de bases:** contabilidad histórica, base fiscal ajustada y cifras financieras reexpresadas se conservan por separado.
- **Auditoría por diseño:** las acciones críticas registran quién, cuándo, qué cambió y por qué.

---

# 3. Supuestos y decisiones de dominio

## 3.1. Supuestos iniciales

| Tema | Supuesto inicial |
|---|---|
| Jurisdicción | Venezuela como primera jurisdicción objetivo. |
| Tipo de cliente | Despachos contables, departamentos administrativos y empresas que gestionan varias entidades. |
| Organización | Una organización puede administrar varias empresas. |
| Empresa | Cada empresa representa una entidad legal con contabilidad independiente. |
| Reconocimiento contable | Base de acumulación o devengo, según el marco aplicable. |
| Moneda | Cada empresa tiene una moneda funcional y puede operar en otras monedas. |
| Ejercicios | Configurables; no asumir que todas las empresas utilizan año calendario. |
| Períodos | Mensuales como configuración inicial, con posibilidad de períodos distintos si se aprueba. |
| Normativa | VEN-NIF y normativa tributaria/laboral venezolana, según corresponda a cada entidad. |
| Tecnología | No definida en este documento. |

## 3.2. Decisiones que requieren confirmación del propietario del producto

- ¿La aplicación será web, escritorio, cliente-servidor o una combinación?
- ¿Las empresas tendrán acceso directo o serán administradas únicamente por un despacho?
- ¿Habrá más de una organización independiente en una misma instalación?
- ¿Se requiere consolidación financiera desde la primera versión?
- ¿Qué tipos de usuario pueden aprobar, contabilizar, anular y cerrar períodos?
- ¿Se necesita importar históricos desde Excel, CSV u otro software contable?
- ¿Qué formatos TXT específicos deben generarse y para qué obligaciones?
- ¿Se manejarán sucursales, establecimientos, almacenes y centros de costos desde el MVP?
- ¿Qué marco contable se aplicará a cada empresa y quién validará la clasificación GE/PYME?
- ¿Qué alcance tendrá la nómina futura: cálculo, pagos, recibos, seguridad social y contabilización?
- ¿Qué políticas de retención documental y respaldo se requieren?

El agente no debe resolver estas decisiones mediante suposiciones silenciosas. Debe proponer opciones y registrar la decisión aprobada.

---

# 4. Actores y permisos

## 4.1. Actores principales

| Actor | Responsabilidades |
|---|---|
| Propietario de organización | Crea y administra la organización y sus empresas. |
| Administrador de empresa | Configura la empresa, usuarios, períodos y parámetros. |
| Contador | Administra plan de cuentas, asientos, cierres e informes. |
| Asistente contable | Registra documentos y operaciones según permisos. |
| Responsable tributario | Gestiona impuestos, retenciones, libros y exportaciones. |
| Responsable de RR. HH. | Gestiona empleados, salarios históricos, vacaciones y cálculos laborales. |
| Responsable de costos | Configura productos, servicios, componentes y cálculos de costos. |
| Auditor/Consultor | Consulta información autorizada y registros de auditoría. |
| Usuario de solo lectura | Consulta reportes y documentos permitidos. |

Una persona puede tener diferentes roles en diferentes empresas.

## 4.2. Matriz de permisos

Los permisos deben definirse por empresa, módulo y acción. Acciones mínimas:

- `view`: consultar.
- `create`: crear borradores.
- `edit`: editar registros no contabilizados.
- `submit`: enviar a aprobación.
- `approve`: aprobar.
- `post`: contabilizar.
- `reverse`: revertir/anular mediante procedimiento autorizado.
- `close`: cerrar período.
- `reopen`: reabrir período.
- `export`: exportar.
- `manage`: administrar configuración.

La autorización debe validarse en el backend para cada solicitud y cada recurso. Ocultar un botón en la interfaz no constituye control de acceso suficiente.

## 4.3. Segregación de funciones

El sistema debe permitir separar, cuando la empresa lo requiera, al usuario que registra una operación del usuario que la aprueba o contabiliza. Las excepciones deben ser configurables y quedar auditadas.

---

# 5. Requisitos funcionales

Prioridades:

- **P0:** indispensable para operar el núcleo del sistema.
- **P1:** importante para el primer producto funcional.
- **P2:** funcionalidad avanzada o fase posterior.

## 5.1. Administración multiempresa

| ID | Requisito | Prioridad |
|---|---|---|
| RF-001 | Crear, editar, suspender y consultar organizaciones. | P0 |
| RF-002 | Crear múltiples empresas asociadas a una organización. | P0 |
| RF-003 | Almacenar razón social, nombre comercial, identificación fiscal, dirección, actividad y estado. | P0 |
| RF-004 | Permitir que un usuario tenga acceso a varias empresas. | P0 |
| RF-005 | Asignar roles y permisos por empresa. | P0 |
| RF-006 | Cambiar de empresa sin mezclar el contexto de datos. | P0 |
| RF-007 | Mantener configuración contable y fiscal independiente por empresa. | P0 |
| RF-008 | Permitir sucursales o establecimientos asociados a una empresa. | P2 |
| RF-009 | Crear plantillas de configuración sin sobrescribir empresas existentes automáticamente. | P1 |
| RF-010 | Permitir consolidación financiera de varias empresas relacionadas. | P2 |

## 5.2. Configuración empresarial

| ID | Requisito | Prioridad |
|---|---|---|
| RF-011 | Configurar país y jurisdicción fiscal. | P0 |
| RF-012 | Configurar moneda funcional y monedas permitidas. | P0 |
| RF-013 | Seleccionar marco contable y clasificación de entidad, sujetos a validación profesional. | P0 |
| RF-014 | Configurar ejercicio económico y fechas de inicio/fin. | P0 |
| RF-015 | Generar períodos contables a partir del ejercicio. | P0 |
| RF-016 | Configurar períodos fiscales independientemente de los contables. | P1 |
| RF-017 | Configurar políticas contables con vigencia y versiones. | P1 |
| RF-018 | Configurar condiciones tributarias de la empresa con fechas de vigencia y evidencia. | P0 |
| RF-019 | Configurar numeraciones internas de documentos por empresa y tipo. | P1 |
| RF-020 | Mantener historial de modificaciones de configuración. | P0 |

## 5.3. Usuarios, roles y auditoría

| ID | Requisito | Prioridad |
|---|---|---|
| RF-021 | Crear, invitar, activar, suspender y desactivar usuarios. | P0 |
| RF-022 | Asignar roles por empresa. | P0 |
| RF-023 | Definir permisos por módulo y acción. | P0 |
| RF-024 | Registrar eventos de inicio de sesión y acciones críticas. | P0 |
| RF-025 | Registrar cambios antes/después en datos sensibles y configuraciones. | P0 |
| RF-026 | Consultar auditoría con filtros por usuario, empresa, fecha, módulo y entidad. | P1 |

## 5.4. Plan de cuentas y contabilidad general

| ID | Requisito | Prioridad |
|---|---|---|
| RF-027 | Crear un plan de cuentas independiente por empresa. | P0 |
| RF-028 | Crear cuentas jerárquicas con código, nombre, tipo, naturaleza y cuenta padre. | P0 |
| RF-029 | Identificar cuentas agrupadoras y cuentas que permiten movimientos. | P0 |
| RF-030 | Configurar atributos de cuenta: requiere tercero, centro de costos, moneda u otros auxiliares. | P1 |
| RF-031 | Crear asientos manuales en estado borrador. | P0 |
| RF-032 | Validar que un asiento contabilizable tenga al menos dos líneas y Debe = Haber. | P0 |
| RF-033 | Impedir contabilizar líneas sin cuenta activa o en empresa distinta. | P0 |
| RF-034 | Generar asientos automáticos desde documentos y procesos autorizados. | P0 |
| RF-035 | Identificar origen del asiento y evitar contabilización duplicada. | P0 |
| RF-036 | Asignar número de asiento de forma única por empresa y secuencia configurada. | P0 |
| RF-037 | Generar Libro Diario por empresa y rango de fechas. | P0 |
| RF-038 | Generar Libro Mayor por cuenta y período. | P0 |
| RF-039 | Generar balance de comprobación. | P0 |
| RF-040 | Consultar movimientos y saldo inicial, débitos, créditos y saldo final por cuenta. | P0 |
| RF-041 | Revertir asientos contabilizados mediante asientos de reversión. | P0 |
| RF-042 | Permitir asientos de ajuste y cierre con permisos especiales. | P1 |
| RF-043 | Exportar libros a PDF, XLSX/CSV u otros formatos aprobados. | P1 |
| RF-044 | Conservar el vínculo entre asiento, documento de origen, usuario y fecha. | P0 |

## 5.5. Ejercicios, períodos y cierres

| ID | Requisito | Prioridad |
|---|---|---|
| RF-045 | Crear ejercicios contables con fechas configurables. | P0 |
| RF-046 | Crear períodos contables y estados de período. | P0 |
| RF-047 | Impedir contabilizaciones ordinarias en períodos cerrados. | P0 |
| RF-048 | Ejecutar lista de verificación de cierre. | P1 |
| RF-049 | Cerrar período con autorización y registrar usuario/fecha. | P0 |
| RF-050 | Reabrir período únicamente con permiso específico y justificación. | P1 |
| RF-051 | Ejecutar cierre anual y apertura del siguiente ejercicio según reglas aprobadas. | P1 |
| RF-052 | Conservar saldos de apertura y su vínculo con el cierre anterior. | P1 |

## 5.6. Terceros, compras y ventas

| ID | Requisito | Prioridad |
|---|---|---|
| RF-053 | Registrar clientes y proveedores como terceros, permitiendo varios roles. | P0 |
| RF-054 | Registrar identificación fiscal, contactos, dirección y condiciones comerciales. | P0 |
| RF-055 | Registrar facturas de compra y venta. | P0 |
| RF-056 | Registrar notas de crédito y débito relacionadas con documentos originales. | P1 |
| RF-057 | Registrar fecha de emisión, recepción, vencimiento y fecha contable por separado. | P0 |
| RF-058 | Registrar conceptos, cantidades, precios, descuentos, bases imponibles e impuestos por línea. | P0 |
| RF-059 | Permitir documentos en distintas monedas y conservar tasa aplicada. | P1 |
| RF-060 | Controlar estados del documento: borrador, pendiente de aprobación, aprobado, contabilizado, anulado/revertido. | P0 |
| RF-061 | Generar cuentas por cobrar y cuentas por pagar. | P0 |
| RF-062 | Consultar antigüedad de saldos y vencimientos. | P1 |
| RF-063 | Permitir pagos parciales y múltiples aplicaciones de pagos. | P1 |
| RF-064 | Adjuntar factura, comprobante, contrato u otro soporte. | P1 |

## 5.7. Gestión tributaria

| ID | Requisito | Prioridad |
|---|---|---|
| RF-065 | Mantener catálogo de impuestos y tipos de retención. | P0 |
| RF-066 | Configurar reglas tributarias por empresa, tipo de operación, tercero y condición fiscal. | P0 |
| RF-067 | Asignar vigencia desde/hasta a cada regla. | P0 |
| RF-068 | Calcular bases, alícuotas, importes, exenciones y retenciones conforme a reglas aprobadas. | P0 |
| RF-069 | Conservar detalle del cálculo aplicado a cada documento. | P0 |
| RF-070 | Diferenciar retenciones efectuadas por la empresa y retenciones sufridas por la empresa. | P0 |
| RF-071 | Generar comprobantes de retención. | P1 |
| RF-072 | Generar libros de compras y ventas a partir de documentos contabilizados o según estado fiscal aprobado. | P0 |
| RF-073 | Generar reportes de retenciones de IVA e ISLR. | P1 |
| RF-074 | Generar archivos TXT mediante formatos versionados y configurables. | P1 |
| RF-075 | Validar estructura, campos y totales antes de exportar. | P1 |
| RF-076 | Mantener períodos fiscales y estados de declaración. | P1 |
| RF-077 | Permitir conciliación entre registros tributarios y contabilidad. | P1 |

## 5.8. Tesorería y conciliación

| ID | Requisito | Prioridad |
|---|---|---|
| RF-078 | Registrar cuentas bancarias y cajas por empresa y moneda. | P0 |
| RF-079 | Registrar cobros, pagos y transferencias. | P0 |
| RF-080 | Relacionar cobros y pagos con facturas o cuentas pendientes. | P1 |
| RF-081 | Generar asientos contables de cobros y pagos. | P0 |
| RF-082 | Consultar movimientos y saldo de caja/banco. | P1 |
| RF-083 | Importar extractos y realizar conciliación bancaria. | P2 |
| RF-084 | Registrar diferencias y ajustes de conciliación auditables. | P2 |

## 5.9. Monedas extranjeras

| ID | Requisito | Prioridad |
|---|---|---|
| RF-085 | Mantener catálogo de monedas. | P0 |
| RF-086 | Mantener tasas de cambio por fecha, moneda, fuente y tipo de tasa. | P1 |
| RF-087 | Guardar moneda e importe original además del equivalente funcional. | P1 |
| RF-088 | Conservar la tasa aplicada al documento/asiento. | P1 |
| RF-089 | Calcular diferencias de cambio según política y marco aplicables. | P2 |
| RF-090 | Generar estados financieros en moneda de presentación conforme al método aplicable. | P2 |

## 5.10. Activos fijos

| ID | Requisito | Prioridad |
|---|---|---|
| RF-091 | Registrar activos fijos y sus documentos de adquisición. | P1 |
| RF-092 | Registrar fecha de adquisición y fecha disponible para uso. | P1 |
| RF-093 | Configurar costo, valor residual, vida útil, método y frecuencia de depreciación. | P1 |
| RF-094 | Generar calendario de depreciación. | P1 |
| RF-095 | Generar asientos de depreciación y bajas con reglas aprobadas. | P1 |
| RF-096 | Mantener historial de mejoras, bajas, deterioro y revaluaciones si aplican. | P2 |

## 5.11. Ajuste fiscal

| ID | Requisito | Prioridad |
|---|---|---|
| RF-097 | Configurar la aplicabilidad del régimen fiscal por empresa y ejercicio. | P1 |
| RF-098 | Registrar documentación y fundamento de elegibilidad/no elegibilidad. | P1 |
| RF-099 | Clasificar partidas y activos según metodología fiscal vigente. | P1 |
| RF-100 | Registrar índices, factores, bases y cálculos utilizados. | P1 |
| RF-101 | Generar ajuste inicial y regular cuando proceda. | P1 |
| RF-102 | Generar libro fiscal y balance fiscal ajustado cuando corresponda. | P1 |
| RF-103 | Generar conciliación entre resultado contable y fiscal. | P1 |
| RF-104 | Mantener papeles de trabajo, versiones y trazabilidad de cálculos. | P1 |

## 5.12. Ajuste financiero y reexpresión

| ID | Requisito | Prioridad |
|---|---|---|
| RF-105 | Configurar el marco contable aplicable a la empresa. | P1 |
| RF-106 | Registrar índices de inflación con fuente, fecha y estado de validación. | P1 |
| RF-107 | Ejecutar reexpresión desde un ejercicio inicial configurable. | P1 |
| RF-108 | Clasificar partidas monetarias y no monetarias según política aprobada. | P1 |
| RF-109 | Calcular reexpresión y resultado monetario conforme a metodología vigente. | P1 |
| RF-110 | Generar estados financieros históricos y reexpresados por separado. | P1 |
| RF-111 | No sobrescribir los importes contables históricos. | P0 |
| RF-112 | Conservar índices, factores, cálculos, excepciones y versión metodológica. | P1 |

## 5.13. Gestión laboral

| ID | Requisito | Prioridad |
|---|---|---|
| RF-113 | Registrar empleados por empresa. | P1 |
| RF-114 | Registrar contratos, cargo, fecha de ingreso y estado laboral. | P1 |
| RF-115 | Conservar historial salarial con fechas de vigencia. | P1 |
| RF-116 | Registrar incidencias y conceptos salariales relevantes. | P2 |
| RF-117 | Calcular prestaciones sociales mediante reglas normativas versionadas. | P1 |
| RF-118 | Calcular vacaciones y bono vacacional mediante reglas versionadas. | P1 |
| RF-119 | Calcular liquidación de conceptos laborales al terminar relación laboral. | P2 |
| RF-120 | Guardar detalle, base, período, fórmula, parámetros y resultado de cada cálculo. | P1 |
| RF-121 | Generar el efecto contable cuando corresponda y esté aprobado. | P1 |
| RF-122 | Restringir información laboral por permisos específicos. | P0 |

## 5.14. Estructura de costos

| ID | Requisito | Prioridad |
|---|---|---|
| RF-123 | Crear catálogo de productos y servicios. | P1 |
| RF-124 | Definir estructuras de costos por producto, servicio, orden o lote. | P1 |
| RF-125 | Registrar materia prima, mano de obra directa y costos indirectos. | P1 |
| RF-126 | Configurar bases de distribución de costos indirectos. | P2 |
| RF-127 | Calcular costos totales y unitarios. | P1 |
| RF-128 | Comparar costos estimados y reales. | P2 |
| RF-129 | Mantener versiones de estructuras y tarifas. | P1 |
| RF-130 | Relacionar costos con centros de costos y movimientos contables. | P1 |

## 5.15. Reportes y consultas

| ID | Requisito | Prioridad |
|---|---|---|
| RF-131 | Generar balance de comprobación. | P0 |
| RF-132 | Generar estado de situación financiera. | P0 |
| RF-133 | Generar estado de resultados/resultado integral conforme al marco aplicable. | P0 |
| RF-134 | Generar estado de flujo de efectivo. | P1 |
| RF-135 | Generar estado de cambios en el patrimonio. | P1 |
| RF-136 | Generar reportes de cuentas por cobrar y por pagar. | P1 |
| RF-137 | Generar reportes tributarios y de retenciones. | P1 |
| RF-138 | Generar reportes de costos y rentabilidad por centro de costos. | P1 |
| RF-139 | Comparar períodos y ejercicios. | P1 |
| RF-140 | Navegar desde un total del reporte a la cuenta, asiento y documento fuente. | P0 |
| RF-141 | Filtrar por empresa, período, cuenta, tercero, moneda y centro de costos. | P1 |
| RF-142 | Exportar reportes en formatos aprobados. | P1 |

---

# 6. Requisitos no funcionales

| ID | Categoría | Requisito |
|---|---|---|
| RNF-001 | Seguridad | Autenticación segura y gestión de sesiones. |
| RNF-002 | Autorización | Validar en servidor los permisos por empresa, módulo y acción. |
| RNF-003 | Aislamiento | Impedir acceso entre empresas sin autorización explícita. |
| RNF-004 | Integridad | Aplicar restricciones de claves, validaciones y transacciones atómicas. |
| RNF-005 | Exactitud | Utilizar tipos decimales para importes y definir reglas de precisión/redondeo. |
| RNF-006 | Auditoría | Mantener trazabilidad de creación, edición, aprobación, contabilización, reversión y cierre. |
| RNF-007 | Inmutabilidad | Proteger asientos contabilizados y documentos fiscales emitidos. |
| RNF-008 | Disponibilidad | Definir objetivos de disponibilidad y mantenimiento antes de producción. |
| RNF-009 | Recuperación | Realizar copias de seguridad y probar restauraciones periódicamente. |
| RNF-010 | Rendimiento | Definir objetivos medibles para consultas, listados y reportes. |
| RNF-011 | Escalabilidad | Soportar crecimiento en empresas, usuarios, documentos y períodos. |
| RNF-012 | Mantenibilidad | Separar dominio, reglas normativas, persistencia e interfaz. |
| RNF-013 | Versionado | Versionar reglas fiscales, laborales, contables y formatos de exportación. |
| RNF-014 | Observabilidad | Registrar errores, operaciones críticas, métricas y eventos técnicos sin filtrar datos sensibles. |
| RNF-015 | Accesibilidad/usabilidad | Proporcionar formularios claros, validaciones y mensajes accionables. |
| RNF-016 | Exportabilidad | Permitir exportar y recuperar datos del cliente en formatos documentados. |
| RNF-017 | Privacidad | Minimizar datos personales y limitar el acceso a información laboral/financiera. |
| RNF-018 | Interoperabilidad | Definir interfaces para importación/exportación e integraciones futuras. |
| RNF-019 | Consistencia histórica | Los informes cerrados deben poder reproducirse con las reglas y datos de su período. |
| RNF-020 | Localización | Soportar formato de fecha, idioma, moneda y separadores configurables. |

Los valores numéricos de rendimiento, disponibilidad, RPO y RTO quedan pendientes de aprobación. No deben inventarse sin conocer volumen esperado, modalidad de despliegue y presupuesto.

---

# 7. Reglas de negocio críticas

| ID | Regla |
|---|---|
| RN-001 | Toda entidad operativa pertenece a una empresa, salvo catálogos globales expresamente definidos. |
| RN-002 | Toda consulta o modificación debe validar que el usuario tenga acceso a la empresa propietaria del registro. |
| RN-003 | Cada empresa tiene un plan de cuentas independiente, aunque pueda partir de una plantilla común. |
| RN-004 | Un asiento contabilizado debe cumplir `SUM(debe) = SUM(haber)` en la moneda funcional. |
| RN-005 | En cada línea debe existir importe positivo en Debe o Haber, no ambos simultáneamente, salvo que una política técnica justificada defina otra representación. Preferir importes positivos con lado explícito. |
| RN-006 | Un asiento contabilizado no puede editarse ni borrarse directamente. Se corrige mediante reversión y nuevo asiento. |
| RN-007 | Un asiento debe pertenecer a un período abierto, salvo procedimiento autorizado de ajuste/reapertura. |
| RN-008 | Cada asiento automático debe guardar el documento y evento de origen. |
| RN-009 | Un mismo evento de origen no puede generar dos veces el mismo asiento contable. |
| RN-010 | Guardar un documento no implica necesariamente contabilizarlo. Los estados de borrador, aprobación y contabilización deben estar diferenciados. |
| RN-011 | La fecha de emisión, fecha de recepción, fecha contable, fecha de vencimiento y fecha de pago son campos distintos. |
| RN-012 | Los impuestos se calculan con la regla cuya vigencia y condiciones correspondan a la operación. |
| RN-013 | Toda regla normativa debe tener fuente, versión, vigencia, estado de aprobación y responsable. |
| RN-014 | Una modificación de tasa/regla no recalcula silenciosamente documentos históricos. |
| RN-015 | Los importes en moneda extranjera conservan monto original, moneda, tasa, fuente/fecha de tasa y equivalente funcional. |
| RN-016 | Los saldos de terceros deben conciliar con las cuentas de control correspondientes. |
| RN-017 | Los saldos de inventario deben poder conciliar con la cuenta contable de inventario cuando el control esté integrado. |
| RN-018 | Los ajustes fiscales y financieros son procesos y resultados distintos; nunca sobrescriben la contabilidad histórica. |
| RN-019 | Las fórmulas laborales se ejecutan según normativa versionada, datos del empleado y período aplicable. |
| RN-020 | Los cálculos de costos deben conservar componentes, cantidades, tarifas, bases de distribución y versión. |
| RN-021 | Todo cierre debe conservar usuario, fecha, período, reportes de control y excepciones aprobadas. |
| RN-022 | Una reversión debe referenciar el registro que revierte y conservar su motivo. |
| RN-023 | Los números internos deben ser únicos dentro de su ámbito y asignarse de forma segura ante operaciones concurrentes. |
| RN-024 | Una declaración, archivo TXT o comprobante tributario debe conservar la versión del formato/regla con la que se generó. |
| RN-025 | La moneda funcional y el marco contable no deben cambiarse retroactivamente sin proceso de conversión aprobado. |

---

# 8. Flujos operativos principales

## 8.1. Alta y configuración de empresa

```mermaid
flowchart TD
  A([Crear organización]) --> B[Crear empresa]
  B --> C[Completar datos legales]
  C --> D[Configurar jurisdicción y perfil fiscal]
  D --> E[Configurar moneda funcional y marco contable]
  E --> F[Crear ejercicio y períodos]
  F --> G[Crear/importar plan de cuentas]
  G --> H[Configurar terceros, bancos y centros de costos]
  H --> I[Configurar reglas contables y tributarias]
  I --> J[Importar saldos iniciales si aplica]
  J --> K[Asignar usuarios y permisos]
  K --> L{Validaciones aprobadas?}
  L -- No --> M[Corregir pendientes]
  M --> L
  L -- Sí --> N[Activar empresa]
  N --> O([Operación habilitada])
```

## 8.2. Compra a crédito

```mermaid
flowchart TD
  A([Inicio]) --> B[Seleccionar empresa y proveedor]
  B --> C[Registrar factura de compra]
  C --> D[Validar documento y duplicados]
  D --> E[Registrar líneas y clasificaciones]
  E --> F[Aplicar reglas tributarias vigentes]
  F --> G[Calcular bases, impuestos y retenciones]
  G --> H[Guardar documento en borrador]
  H --> I{Aprobación requerida?}
  I -- Sí --> J[Enviar a aprobación]
  J --> K{Aprobado?}
  K -- No --> L[Devolver para corrección]
  L --> C
  K -- Sí --> M[Preparar contabilización]
  I -- No --> M
  M --> N[Generar asiento]
  N --> O{Asiento balanceado y período abierto?}
  O -- No --> P[Mostrar errores y bloquear contabilización]
  P --> M
  O -- Sí --> Q[Contabilizar en transacción atómica]
  Q --> R[Actualizar auxiliar de proveedor/impuestos]
  R --> S[Reflejar en Diario, Mayor y reportes]
  S --> T([Fin])
```

## 8.3. Venta y cobro parcial

```mermaid
flowchart TD
  A([Inicio]) --> B[Crear factura de venta]
  B --> C[Validar cliente, líneas e impuestos]
  C --> D[Guardar y aprobar documento]
  D --> E[Generar asiento de venta]
  E --> F[Crear saldo de cuenta por cobrar]
  F --> G[Registrar cobro parcial]
  G --> H[Aplicar cobro a factura]
  H --> I[Generar asiento de cobro]
  I --> J[Actualizar saldo pendiente]
  J --> K{Saldo pendiente = 0?}
  K -- Sí --> L[Marcar factura pagada]
  K -- No --> M[Marcar factura parcialmente pagada]
  L --> N([Fin])
  M --> N
```

## 8.4. Contabilización automática

```mermaid
flowchart TD
  A([Evento de negocio aprobado]) --> B[Identificar empresa y tipo de operación]
  B --> C[Consultar regla contable vigente]
  C --> D[Resolver cuentas y dimensiones]
  D --> E[Construir líneas contables]
  E --> F[Validar cuentas, período y moneda]
  F --> G{Debe = Haber?}
  G -- No --> H[Detener y registrar error]
  G -- Sí --> I[Comprobar idempotencia/origen]
  I --> J{Ya contabilizado?}
  J -- Sí --> K[Devolver asiento existente]
  J -- No --> L[Guardar asiento y actualizar auxiliares en una transacción]
  L --> M[Auditar evento]
  K --> N([Fin])
  M --> N
```

## 8.5. Cierre mensual

```mermaid
flowchart TD
  A([Iniciar cierre]) --> B[Seleccionar empresa y período]
  B --> C[Verificar documentos pendientes]
  C --> D[Conciliar terceros y bancos]
  D --> E[Revisar impuestos y retenciones]
  E --> F[Revisar inventario y activos]
  F --> G[Registrar ajustes y depreciaciones]
  G --> H[Generar balance de comprobación]
  H --> I{Existen diferencias o excepciones?}
  I -- Sí --> J[Corregir o documentar excepción aprobada]
  J --> H
  I -- No --> K[Generar estados financieros]
  K --> L[Revisión y aprobación]
  L --> M[Cerrar período]
  M --> N[Registrar auditoría y bloquear contabilización ordinaria]
  N --> O([Fin])
```

## 8.6. Ajuste fiscal y reexpresión financiera

Deben existir procesos separados que puedan leer la información contable histórica pero generen resultados diferentes.

```mermaid
flowchart TD
  A([Seleccionar empresa y ejercicio]) --> B[Obtener balance y auxiliares históricos]
  B --> C{Proceso solicitado}
  C -- Fiscal --> D[Validar elegibilidad y régimen fiscal]
  D --> E[Aplicar reglas fiscales versionadas]
  E --> F[Generar papeles de trabajo y base fiscal ajustada]
  C -- Financiero --> G[Validar marco contable aplicable]
  G --> H[Aplicar índice y metodología aprobados]
  H --> I[Generar cifras reexpresadas]
  F --> J[Guardar resultado separado]
  I --> J
  J --> K[Revisión profesional y aprobación]
  K --> L([Fin])
```

---

# 9. Modelo de datos conceptual

Este modelo es inicial. El agente debe convertirlo en un modelo lógico normalizado, diccionario de datos, restricciones e índices antes de generar migraciones definitivas.

## 9.1. Núcleo de organización y contabilidad

```mermaid
erDiagram
  ORGANIZATION ||--o{ COMPANY : owns
  ORGANIZATION ||--o{ USER_MEMBERSHIP : has
  USER ||--o{ USER_MEMBERSHIP : joins
  COMPANY ||--o{ COMPANY_USER_ACCESS : grants
  USER ||--o{ COMPANY_USER_ACCESS : receives
  ROLE ||--o{ COMPANY_USER_ACCESS : assigned
  ROLE ||--o{ ROLE_PERMISSION : contains
  PERMISSION ||--o{ ROLE_PERMISSION : granted

  COMPANY ||--o{ CHART_ACCOUNT : defines
  CHART_ACCOUNT ||--o{ CHART_ACCOUNT : parent_of
  COMPANY ||--o{ FISCAL_YEAR : defines
  FISCAL_YEAR ||--o{ ACCOUNTING_PERIOD : contains
  COMPANY ||--o{ THIRD_PARTY : registers
  COMPANY ||--o{ COST_CENTER : defines
  COMPANY ||--o{ JOURNAL_ENTRY : owns
  ACCOUNTING_PERIOD ||--o{ JOURNAL_ENTRY : contains
  JOURNAL_ENTRY ||--|{ JOURNAL_LINE : has
  CHART_ACCOUNT ||--o{ JOURNAL_LINE : posts_to
  THIRD_PARTY ||--o{ JOURNAL_LINE : dimensions
  COST_CENTER ||--o{ JOURNAL_LINE : dimensions
  CURRENCY ||--o{ EXCHANGE_RATE : rate_for
  COMPANY ||--o{ EXCHANGE_RATE : records

  ORGANIZATION {
    uuid id PK
    string name
    string status
  }
  COMPANY {
    uuid id PK
    uuid organization_id FK
    string legal_name
    string tax_identifier
    string country_code
    string functional_currency
    string status
  }
  USER {
    uuid id PK
    string email
    string password_hash
    string status
  }
  COMPANY_USER_ACCESS {
    uuid id PK
    uuid company_id FK
    uuid user_id FK
    uuid role_id FK
    datetime valid_from
    datetime valid_until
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
  FISCAL_YEAR {
    uuid id PK
    uuid company_id FK
    date start_date
    date end_date
    string status
  }
  ACCOUNTING_PERIOD {
    uuid id PK
    uuid fiscal_year_id FK
    date start_date
    date end_date
    string status
  }
  THIRD_PARTY {
    uuid id PK
    uuid company_id FK
    string identification
    string legal_name
    string status
  }
  COST_CENTER {
    uuid id PK
    uuid company_id FK
    string code
    string name
  }
  JOURNAL_ENTRY {
    uuid id PK
    uuid company_id FK
    uuid accounting_period_id FK
    string entry_number
    date accounting_date
    string description
    string status
    string origin_type
    uuid source_document_id FK
    uuid reversal_of_id FK
  }
  JOURNAL_LINE {
    uuid id PK
    uuid journal_entry_id FK
    uuid account_id FK
    uuid third_party_id FK
    uuid cost_center_id FK
    decimal debit_functional
    decimal credit_functional
    string transaction_currency
    decimal transaction_amount
    decimal exchange_rate
  }
```

## 9.2. Documentos y tributación

```mermaid
erDiagram
  COMPANY ||--o{ BUSINESS_DOCUMENT : owns
  THIRD_PARTY ||--o{ BUSINESS_DOCUMENT : counterparty
  BUSINESS_DOCUMENT ||--|{ DOCUMENT_LINE : contains
  BUSINESS_DOCUMENT ||--o{ DOCUMENT_TAX : calculates
  TAX_RULE ||--o{ DOCUMENT_TAX : applies
  BUSINESS_DOCUMENT ||--o{ WITHHOLDING : may_generate
  BUSINESS_DOCUMENT ||--o{ JOURNAL_ENTRY : posts_as
  COMPANY ||--o{ TAX_RULE : configures
  COMPANY ||--o{ TAX_PERIOD : defines
  TAX_PERIOD ||--o{ TAX_RETURN : contains
  TAX_RETURN ||--o{ TAX_EXPORT : generates

  BUSINESS_DOCUMENT {
    uuid id PK
    uuid company_id FK
    uuid counterparty_id FK
    string document_type
    string internal_number
    string external_number
    date issue_date
    date received_date
    date accounting_date
    date due_date
    string currency_code
    decimal exchange_rate
    decimal subtotal
    decimal tax_total
    decimal total
    string status
  }
  DOCUMENT_LINE {
    uuid id PK
    uuid document_id FK
    uuid product_service_id FK
    string description
    decimal quantity
    decimal unit_price
    decimal discount
    decimal taxable_base
    uuid account_id FK
  }
  TAX_RULE {
    uuid id PK
    uuid company_id FK
    string tax_type
    string operation_type
    decimal rate
    date valid_from
    date valid_until
    string version
    string source_reference
    string approval_status
  }
  DOCUMENT_TAX {
    uuid id PK
    uuid document_id FK
    uuid tax_rule_id FK
    decimal calculation_base
    decimal rate_applied
    decimal tax_amount
    string treatment
  }
  WITHHOLDING {
    uuid id PK
    uuid company_id FK
    uuid source_document_id FK
    string withholding_type
    string certificate_number
    decimal calculation_base
    decimal rate_applied
    decimal amount
    date withholding_date
    string status
  }
  TAX_PERIOD {
    uuid id PK
    uuid company_id FK
    string tax_type
    date start_date
    date end_date
    string status
  }
  TAX_RETURN {
    uuid id PK
    uuid tax_period_id FK
    string return_type
    string status
    decimal declared_amount
  }
  TAX_EXPORT {
    uuid id PK
    uuid tax_return_id FK
    string format_version
    string file_reference
    datetime generated_at
  }
```

## 9.3. Tesorería, activos, laboral, costos y ajustes

```mermaid
erDiagram
  COMPANY ||--o{ BANK_ACCOUNT : owns
  BANK_ACCOUNT ||--o{ CASH_TRANSACTION : records
  COMPANY ||--o{ EMPLOYEE : employs
  EMPLOYEE ||--o{ SALARY_HISTORY : has
  EMPLOYEE ||--o{ LABOR_CALCULATION : receives
  LABOR_CALCULATION ||--|{ LABOR_CALCULATION_LINE : contains
  COMPANY ||--o{ FIXED_ASSET : owns
  FIXED_ASSET ||--o{ ASSET_MOVEMENT : has
  COMPANY ||--o{ COST_STRUCTURE : defines
  COST_STRUCTURE ||--|{ COST_COMPONENT : contains
  COST_STRUCTURE ||--o{ COST_RESULT : calculates
  COMPANY ||--o{ ADJUSTMENT_RUN : executes
  ADJUSTMENT_RUN ||--|{ ADJUSTMENT_LINE : contains
  INFLATION_INDEX ||--o{ ADJUSTMENT_LINE : used_by

  BANK_ACCOUNT {
    uuid id PK
    uuid company_id FK
    string bank_name
    string account_reference_masked
    string currency_code
    uuid chart_account_id FK
  }
  CASH_TRANSACTION {
    uuid id PK
    uuid company_id FK
    uuid bank_account_id FK
    string transaction_type
    date transaction_date
    decimal amount
    string currency_code
    string status
  }
  EMPLOYEE {
    uuid id PK
    uuid company_id FK
    string employee_code
    string identification
    string full_name
    date hire_date
    string employment_status
  }
  SALARY_HISTORY {
    uuid id PK
    uuid employee_id FK
    date valid_from
    date valid_until
    decimal salary_amount
    string salary_type
  }
  LABOR_CALCULATION {
    uuid id PK
    uuid employee_id FK
    string calculation_type
    date calculation_date
    string rule_version
    decimal total_amount
    string status
  }
  LABOR_CALCULATION_LINE {
    uuid id PK
    uuid calculation_id FK
    string concept
    decimal base_amount
    decimal quantity
    decimal result_amount
  }
  FIXED_ASSET {
    uuid id PK
    uuid company_id FK
    string asset_code
    string description
    date acquisition_date
    date available_for_use_date
    decimal historical_cost
    decimal residual_value
    decimal useful_life
  }
  ASSET_MOVEMENT {
    uuid id PK
    uuid fixed_asset_id FK
    string movement_type
    date movement_date
    decimal amount
  }
  COST_STRUCTURE {
    uuid id PK
    uuid company_id FK
    string name
    string structure_type
    integer version
    string status
  }
  COST_COMPONENT {
    uuid id PK
    uuid cost_structure_id FK
    string component_type
    string description
    decimal amount_or_rate
    string allocation_basis
  }
  COST_RESULT {
    uuid id PK
    uuid cost_structure_id FK
    date calculation_date
    decimal total_cost
    decimal quantity
    decimal unit_cost
  }
  ADJUSTMENT_RUN {
    uuid id PK
    uuid company_id FK
    string adjustment_type
    string framework_or_regime
    string methodology_version
    date period_start
    date period_end
    string status
  }
  ADJUSTMENT_LINE {
    uuid id PK
    uuid adjustment_run_id FK
    uuid account_id FK
    uuid index_id FK
    decimal historical_amount
    decimal factor
    decimal adjusted_amount
    decimal difference
  }
  INFLATION_INDEX {
    uuid id PK
    date index_period
    decimal index_value
    string source
    string validation_status
  }
```

## 9.4. Entidades transversales recomendadas

El agente deberá evaluar también:

- `attachments`: metadatos de archivos y vínculo con el registro dueño.
- `audit_events`: bitácora append-only de acciones críticas.
- `accounting_policies`: política, versión, vigencia, fuente y aprobación.
- `accounting_rules` y `accounting_rule_lines`: plantillas de contabilización con múltiples líneas.
- `document_number_sequences`: secuencias por empresa, tipo y período.
- `payment_allocations`: aplicación de cobros/pagos a una o varias facturas.
- `inventory_items`, `warehouses`, `inventory_movements`: si se implementa inventario integrado.
- `cost_allocations`: distribución de costos indirectos.
- `opening_balance_batches` y `opening_balance_lines`: importación conciliada de saldos iniciales.
- `report_runs`: parámetros, usuario, fecha y versión del reporte generado.
- `regulatory_sources`: referencia de la norma usada por las reglas parametrizadas.

### Reglas del modelo de datos

1. Usar identificadores internos estables; no usar RIF, número de factura ni código contable como clave primaria.
2. Los registros de negocio deben incluir `company_id` o tener una relación inequívoca con una entidad que lo incluya.
3. Las relaciones entre entidades de una empresa deben impedir referencias cruzadas a otra empresa. Evaluar claves únicas compuestas e integridad referencial que incluya `company_id`.
4. Los registros contabilizados deben conservar una instantánea suficiente de las condiciones utilizadas (cuentas, tasa, regla, moneda, versión).
5. Evitar almacenar en una sola columna JSON datos que deban consultarse, validarse o relacionarse frecuentemente. JSON puede reservarse para metadatos variables y no críticos.
6. El vínculo polimórfico `origin_type/origin_id` debe tener una estrategia explícita de integridad. Preferir una entidad común de documentos origen con FK real cuando sea viable.
7. Definir políticas de borrado: usar restricciones y baja lógica donde corresponda; nunca cascada destructiva sobre asientos contabilizados o documentos fiscales.

---

# 10. Diseño conceptual del motor contable

El motor contable debe ser un componente central y reutilizable.

## 10.1. Entrada

El motor recibe un evento aprobado: factura de compra, factura de venta, cobro, pago, consumo de inventario, depreciación, cálculo laboral u otro evento contable.

## 10.2. Proceso

1. Identificar empresa y período.
2. Validar permisos, estado y fecha contable.
3. Resolver la regla contable vigente.
4. Resolver cuentas, terceros, centros de costos y moneda.
5. Construir líneas de Debe/Haber.
6. Calcular importes con precisión y redondeo definidos.
7. Validar que todas las cuentas permitan movimiento.
8. Validar `SUM(debe) = SUM(haber)`.
9. Verificar que el evento no se haya contabilizado previamente.
10. Guardar asiento y actualizar auxiliares dentro de una transacción atómica.
11. Registrar auditoría.
12. Devolver identificador del asiento y resultado.

## 10.3. Estructura mínima del asiento

Cabecera:

- empresa
- número de asiento
- fecha contable
- período
- descripción
- tipo/origen
- documento origen
- estado
- creado por
- aprobado por
- contabilizado por
- fechas de creación, aprobación y contabilización
- referencia de reversión, si corresponde

Líneas:

- cuenta contable
- tercero opcional
- centro de costos opcional
- descripción
- importe Debe funcional
- importe Haber funcional
- moneda de transacción
- importe original
- tasa aplicada
- dimensiones adicionales configuradas

## 10.4. Estados del asiento

- `draft`: borrador editable.
- `pending_approval`: pendiente de aprobación.
- `approved`: aprobado, aún no contabilizado.
- `posted`: contabilizado e inmutable.
- `reversed`: revertido mediante asiento relacionado.

No se debe marcar un asiento como contabilizado hasta que la persistencia del asiento y las actualizaciones requeridas finalicen correctamente.

## 10.5. Idempotencia

Cada operación automática debe contar con una clave de idempotencia o una restricción de unicidad basada en empresa, evento y tipo de contabilización. Reintentar una operación no debe duplicar el asiento.

---

# 11. Datos y reglas de ejemplo: ClimaSol Servicios, C.A.

Este caso sirve para pruebas de integración. Todos los datos son ficticios. Las tasas de impuesto usadas en este ejemplo no son parámetros fiscales oficiales.

## 11.1. Perfil de empresa

| Parámetro | Valor de prueba |
|---|---|
| Nombre | ClimaSol Servicios, C.A. |
| Organización | Grupo Administrativo Central |
| Actividad | Mantenimiento de refrigeración y venta de repuestos |
| País | Venezuela |
| Moneda funcional | VES |
| Ejercicio de prueba | 2026 |
| Personal | 3 empleados ficticios |
| Centros de costos | Mantenimiento, Instalaciones, Comercialización, Administración |

## 11.2. Catálogo contable de prueba

| Código | Cuenta | Clase |
|---|---|---|
| 1.1.01 | Banco | Activo |
| 1.1.02 | Clientes | Activo |
| 1.1.03 | Inventario | Activo |
| 1.1.05 | IVA soportado/crédito fiscal sujeto a elegibilidad | Activo o cuenta tributaria según política |
| 1.2.01 | Equipos | Activo no corriente |
| 1.2.02 | Depreciación acumulada | Cuenta correctora de activo |
| 2.1.01 | Proveedores | Pasivo |
| 2.1.02 | IVA por pagar | Pasivo tributario |
| 2.1.04 | Nómina por pagar | Pasivo |
| 3.1.01 | Capital social | Patrimonio |
| 4.1.01 | Ingresos por servicios | Ingreso |
| 5.1.01 | Costos de servicios | Costo |
| 6.1.01 | Gastos de personal | Gasto |
| 6.1.04 | Gastos de depreciación | Gasto |

La clasificación final de impuestos y cuentas deberá ser revisada por el profesional contable de la empresa.

## 11.3. Operaciones de prueba

| N.º | Operación | Importe |
|---|---|---:|
| 1 | Aporte inicial de capital depositado en banco | 500.000 |
| 2 | Compra de repuestos: base 50.000 e impuesto hipotético 8.000, a crédito | 58.000 |
| 3 | Compra de equipo: base 100.000 e impuesto hipotético 16.000, a crédito | 116.000 |
| 4 | Venta de servicio: base 80.000 e impuesto hipotético 12.800, a crédito | 92.800 |
| 5 | Consumo de materiales para servicios | 15.000 |
| 6 | Reconocimiento de gasto de personal pendiente de pago | 20.000 |
| 7 | Depreciación ilustrativa del período | 1.000 |
| 8 | Cobro parcial de cliente | 50.000 |
| 9 | Pago a proveedor por compra de repuestos | 58.000 |

## 11.4. Resultado contable simplificado esperado

Estado de resultados de prueba:

| Concepto | Importe |
|---|---:|
| Ingresos por servicios | 80.000 |
| Costos de servicios | (15.000) |
| Gastos de personal | (20.000) |
| Depreciación | (1.000) |
| Resultado antes de otros conceptos e impuestos | 44.000 |

Balance de prueba simplificado:

| Concepto | Importe |
|---|---:|
| Banco | 492.000 |
| Clientes | 42.800 |
| Inventario | 35.000 |
| Equipos netos | 99.000 |
| IVA soportado de ejemplo | 24.000 |
| **Total activos** | **692.800** |
| Proveedores | 116.000 |
| Nómina por pagar | 20.000 |
| IVA por pagar | 12.800 |
| **Total pasivos** | **148.800** |
| Capital social | 500.000 |
| Resultado del período | 44.000 |
| **Total patrimonio** | **544.000** |
| **Pasivo + patrimonio** | **692.800** |

Comprobación: `Activo = Pasivo + Patrimonio`.

Nota: este caso es una fixture simplificada para comprobar el motor de partida doble. No es una declaración fiscal, un estado financiero conforme a VEN-NIF ni una recomendación sobre el tratamiento tributario de IVA. Los criterios de recuperabilidad, compensación y reconocimiento deben implementarse según reglas validadas.

---

# 12. Criterios de aceptación globales

El producto no debe considerarse funcional solamente porque permita guardar formularios. Debe cumplir, al menos, los siguientes criterios:

## 12.1. Aislamiento multiempresa

- Un usuario con acceso solo a ClimaSol no puede consultar registros de otra empresa cambiando IDs en solicitudes.
- Un usuario con acceso a dos empresas puede cambiar de contexto y consultar datos separados.
- No se puede asociar un asiento de ClimaSol a una cuenta perteneciente a otra empresa.
- Los reportes siempre requieren un contexto empresarial autorizado, salvo reportes consolidados expresamente habilitados.

## 12.2. Contabilidad

- Un asiento con Debe distinto de Haber no puede contabilizarse.
- Un asiento contabilizado aparece en Diario y Mayor.
- El saldo de una cuenta coincide con el saldo calculado a partir de sus líneas contabilizadas.
- Una reversión genera un asiento vinculado y mantiene el asiento original.
- Los borradores no afectan los saldos oficiales, salvo que un informe los incluya expresamente como proyección.

## 12.3. Documentos y automatización

- Una factura contabilizada genera el asiento configurado y los auxiliares correspondientes.
- Reintentar la contabilización no duplica el asiento.
- Editar una regla tributaria no altera documentos ya contabilizados.
- Una factura parcialmente cobrada mantiene el saldo pendiente correcto.
- Una nota de crédito afecta el documento original y los auxiliares según el tratamiento aprobado.

## 12.4. Períodos

- No se contabiliza en un período cerrado sin permiso y procedimiento especial.
- El cierre registra usuario, fecha y resultado de controles.
- Reabrir un período genera evento de auditoría y exige justificación.

## 12.5. Multimoneda

- Se conserva el importe original y su tasa aplicada.
- Una actualización posterior de tasas no altera la tasa histórica de la transacción.
- El cálculo de diferencia de cambio utiliza reglas y fecha aplicables, dejando un asiento trazable.

## 12.6. Normativa

- Cada cálculo fiscal/laboral identifica la regla y versión utilizada.
- No se ejecuta una regla vencida para una fecha posterior si no existe una nueva regla aplicable.
- Una regla pendiente de aprobación no puede utilizarse para contabilización o declaración oficial.

---

# 13. Plan de implementación recomendado

## Fase 0 — Descubrimiento y validación

- Confirmar actores y modelo de organización/empresa.
- Confirmar jurisdicción y marco normativo de primera versión.
- Obtener ejemplos reales anonimizados de facturas, libros, formatos TXT y reportes requeridos.
- Validar plan de cuentas y políticas con profesional contable.
- Definir permisos, segregación y cierres.
- Producir modelo lógico y plan técnico.

**Salida:** especificación aprobada y backlog priorizado.

## Fase 1 — Plataforma y núcleo multiempresa

- Organizaciones y empresas.
- Usuarios, roles y permisos.
- Aislamiento por empresa.
- Configuración general.
- Monedas y ejercicios/períodos.
- Plan de cuentas.
- Auditoría básica.

**Criterio de salida:** una organización puede crear varias empresas y mantener sus planes de cuentas y accesos separados.

## Fase 2 — Motor contable

- Asientos manuales.
- Líneas de asiento.
- Validación Debe/Haber.
- Estados y contabilización.
- Reversos.
- Libro Diario.
- Libro Mayor.
- Balance de comprobación.

**Criterio de salida:** se puede completar el caso de prueba ClimaSol y los informes coinciden con los resultados esperados.

## Fase 3 — Compras, ventas y tributación básica

- Terceros.
- Documentos de compra y venta.
- Líneas e impuestos.
- Reglas versionadas.
- Retenciones.
- Asientos automáticos.
- Libros de compras y ventas.

**Criterio de salida:** cada documento aprobado/contabilizado produce sus auxiliares y asientos correctos, sin duplicados.

## Fase 4 — Tesorería y auxiliares

- Cuentas por cobrar y pagar.
- Cobros/pagos parciales.
- Aplicaciones de pago.
- Bancos y caja.
- Conciliación básica o importación de extractos según alcance.

**Criterio de salida:** facturas, aplicaciones y saldos auxiliares se concilian con las cuentas de control.

## Fase 5 — Reportes y cierres

- Estados financieros.
- Períodos y cierre.
- Exportación.
- Trazabilidad de reportes.
- Auditoría avanzada.

**Criterio de salida:** período mensual completo, revisado y cerrado de forma controlada.

## Fase 6 — Activos, laboral y costos

- Activos fijos y depreciación.
- Empleados e historial salarial.
- Prestaciones y vacaciones.
- Estructuras de costos de servicios y producción.

**Criterio de salida:** cálculos reproducibles, trazables y validados por especialistas.

## Fase 7 — Ajustes y consolidación

- Ajuste fiscal.
- Reexpresión financiera.
- Índices y papeles de trabajo.
- Conciliaciones fiscal-contables.
- Consolidación multiempresa si se aprueba.

**Criterio de salida:** resultados separados de la contabilidad histórica, metodologías versionadas y revisión profesional documentada.

---

# 14. Estrategia de pruebas

El agente deberá proponer pruebas unitarias, de integración, de autorización, de concurrencia y de regresión.

Casos mínimos:

1. Crear organización y dos empresas con planes de cuentas distintos.
2. Bloquear consulta cruzada entre empresas.
3. Crear un asiento balanceado y contabilizarlo.
4. Rechazar un asiento descuadrado.
5. Rechazar asiento con cuenta de otra empresa.
6. Reintentar una contabilización y comprobar idempotencia.
7. Revertir asiento y comprobar que el original permanece.
8. Registrar factura de compra con varias líneas e impuestos.
9. Registrar factura de venta a crédito.
10. Registrar cobro parcial y total.
11. Registrar una nota de crédito vinculada.
12. Cambiar una regla tributaria y comprobar que documentos históricos no cambian.
13. Intentar contabilizar en período cerrado.
14. Cerrar y reabrir un período con auditoría.
15. Registrar operación en moneda extranjera y preservar tasa histórica.
16. Importar saldos iniciales y validar que Debe = Haber.
17. Verificar conciliación de saldos auxiliares con cuentas de control.
18. Ejecutar el caso ClimaSol y comparar saldos/resultados.
19. Verificar permisos de acceso a registros laborales.
20. Restaurar un respaldo en un entorno de prueba.

---

# 15. Seguridad, privacidad y continuidad

- Cifrar comunicaciones en tránsito y proteger secretos/credenciales.
- Almacenar contraseñas usando un algoritmo moderno de hash para contraseñas; nunca texto plano.
- Utilizar autenticación robusta y valorar MFA.
- Aplicar mínimo privilegio.
- Aislar archivos adjuntos por empresa y comprobar permisos al descargarlos.
- Evitar incluir datos fiscales, laborales o personales completos en logs técnicos.
- Registrar cambios críticos en una bitácora resistente a alteraciones ordinarias.
- Aplicar límites de intentos y protección frente a enumeración de recursos.
- Realizar backups automáticos, cifrados y fuera del entorno principal cuando corresponda.
- Documentar pruebas de restauración y objetivos RPO/RTO.
- Definir políticas de retención, exportación y eliminación de datos personales conforme al marco legal aplicable.

---

# 16. Requisitos de interfaz y experiencia de usuario

## 16.1. Navegación principal propuesta

- Panel general de organización.
- Selector de empresa.
- Inicio/dashboard de empresa.
- Tributario.
- Contabilidad.
- Tesorería.
- Activos.
- Ajustes.
- Laboral.
- Costos.
- Reportes.
- Configuración.
- Auditoría.

## 16.2. Dashboard de empresa

Debe mostrar, según permisos:

- período contable activo;
- estado de cierre;
- ingresos y gastos del período;
- saldo de bancos;
- cuentas por cobrar y por pagar;
- facturas pendientes;
- obligaciones fiscales próximas;
- alertas de inconsistencias;
- tareas de cierre.

Los importes del dashboard deben derivarse de los datos contables/auxiliares oficiales y permitir navegar al detalle.

## 16.3. Formularios

- Mostrar claramente empresa y período seleccionados.
- Diferenciar guardar borrador, enviar, aprobar y contabilizar.
- Mostrar cálculos tributarios desglosados.
- Identificar errores junto al campo correspondiente.
- Confirmar las operaciones irreversibles o de impacto contable.
- No presentar una operación como contabilizada si el backend no la confirmó.

---

# 17. Diccionario breve de conceptos del dominio

| Concepto | Definición orientada al sistema |
|---|---|
| Organización | Contenedor administrativo que puede gestionar varias empresas. |
| Empresa | Entidad legal con contabilidad y configuración propias. |
| Tercero | Persona o entidad que participa en una operación como cliente, proveedor u otro rol. |
| Plan de cuentas | Catálogo jerárquico de cuentas contables de una empresa. |
| Cuenta | Clasificación donde se acumulan movimientos contables. |
| Asiento | Registro contable completo de una operación. |
| Línea de asiento | Movimiento Debe/Haber de una cuenta dentro de un asiento. |
| Libro Diario | Presentación cronológica de asientos contabilizados. |
| Libro Mayor | Presentación de movimientos agrupados por cuenta. |
| Balance de comprobación | Resumen de movimientos y saldos de las cuentas. |
| Documento fuente | Factura, recibo, comprobante u otro soporte de una operación. |
| Devengo | Reconocimiento cuando se genera el derecho/obligación o hecho económico según el marco, no solo al cobrar/pagar. |
| Período contable | Intervalo temporal en el que se registran operaciones. |
| Centro de costos | Dimensión para acumular y analizar costos por área/actividad. |
| Cuenta por cobrar | Derecho de cobro a un tercero. |
| Cuenta por pagar | Obligación pendiente con un tercero. |
| Moneda funcional | Moneda del entorno económico principal de la entidad. |
| Ajuste fiscal | Proceso de determinación de valores/resultados fiscales conforme a la normativa. |
| Reexpresión financiera | Proceso contable para reflejar cambios en el poder adquisitivo bajo el marco aplicable. |
| Trazabilidad | Capacidad de navegar desde un informe hasta el asiento y documento origen. |

---

# 18. Riesgos y mitigaciones

| Riesgo | Consecuencia | Mitigación |
|---|---|---|
| Reglas legales desactualizadas | Cálculos incorrectos o incumplimiento. | Versionado, fuente normativa, revisión profesional y vigencias. |
| Mezcla de datos entre empresas | Exposición de información y errores graves. | Aislamiento por empresa en todas las capas y pruebas de seguridad. |
| Asientos duplicados | Saldos incorrectos. | Idempotencia y restricción de origen. |
| Edición de períodos cerrados | Pérdida de integridad histórica. | Bloqueos, permisos especiales y auditoría. |
| Duplicación de datos entre módulos | Diferencias entre contabilidad y auxiliares. | Documento fuente único y motor central de contabilización. |
| Cálculos monetarios imprecisos | Diferencias acumuladas. | Decimales exactos y política de redondeo. |
| Modelo contable insuficiente | Refactorización costosa. | Validación del dominio y pruebas antes de ampliar módulos. |
| Saldos iniciales incompletos | Reportes y auxiliares incorrectos. | Importación controlada y conciliación de auxiliares. |
| Acceso excesivo a datos laborales | Exposición de datos personales. | Permisos granulares y auditoría. |
| Ajuste fiscal confundido con reexpresión | Estados financieros incorrectos. | Procesos, modelos y reportes separados. |

---

# 19. Fuentes normativas y validación profesional

La primera jurisdicción prevista es Venezuela. Las reglas de producción deben validarse con un contador público y/o especialista tributario/laboral antes de activarse.

Fuentes iniciales para consulta y verificación:

- **FCCPV – Biblioteca Virtual:** https://www.biblioteca.fccpv.org/  
  Consultar BA VEN-NIF vigentes, versiones, derogatorias y material técnico. Verificar como mínimo el marco de adopción VEN-NIF, clasificación de entidades, inflación, prestaciones sociales y otros boletines aplicables.
- **SENIAT:** http://www.seniat.gob.ve/  
  Consultar providencias, instructivos, formatos y obligaciones tributarias vigentes.
- **INCRET – LOTTT (documento de referencia):** https://www.incret.gob.ve/public/documentos/LEY_ORGANICA_DEL_TRABAJO_LOS_TRABAJADORES_Y_LAS_TRABAJADORAS.pdf  
  Utilizar como referencia documental inicial; comprobar reformas, gacetas posteriores y criterios vigentes antes de programar fórmulas laborales.
- **Gaceta Oficial de Venezuela:** verificar la publicación original y cualquier modificación normativa aplicable.
- **Banco Central de Venezuela:** verificar fuentes e índices oficiales aplicables cuando corresponda.

### Política normativa del producto

El software debe almacenar, por cada regla normativa:

- jurisdicción;
- autoridad emisora;
- tipo y número de instrumento;
- título;
- publicación;
- fecha de entrada en vigor;
- fecha de fin de vigencia, si existe;
- artículo, sección o boletín;
- versión;
- documento de soporte;
- resumen de la regla;
- casos de prueba aprobados;
- responsable que validó;
- fecha de aprobación.

Las reglas con estado `draft` o `under_review` no deben utilizarse para procesos oficiales. El estado `approved` debe requerir una aprobación humana identificable.

Este documento no constituye asesoría legal, tributaria ni contable y no sustituye la revisión profesional de las reglas de cálculo.

---

# 20. Definición de terminado (Definition of Done)

Una funcionalidad se considera terminada únicamente cuando:

1. Cumple los requisitos funcionales asociados.
2. Tiene validaciones de dominio y mensajes de error comprensibles.
3. Respeta permisos y aislamiento multiempresa.
4. Usa transacciones e integridad referencial donde corresponde.
5. Tiene auditoría para acciones críticas.
6. Incluye pruebas unitarias y de integración.
7. Tiene documentación de uso y técnica actualizada.
8. Sus reportes se pueden reconciliar con los registros de origen.
9. No contiene tasas, fórmulas o reglas legales no aprobadas incrustadas en código.
10. Se ha revisado el impacto en períodos cerrados y datos históricos.

---

# 21. Primera tarea sugerida para el agente

No implementar aún la aplicación completa.

Primero, generar una propuesta técnica y un backlog que cubran exclusivamente la **Fase 0 y Fase 1**:

1. Revisar esta especificación e identificar contradicciones, campos faltantes y decisiones pendientes.
2. Proponer un modelo de dominio y ER refinado para organizaciones, empresas, usuarios, accesos, monedas, ejercicios, períodos y plan de cuentas.
3. Proponer estrategia concreta de aislamiento multiempresa.
4. Definir el modelo de roles y permisos.
5. Definir estados y auditoría para configuración.
6. Diseñar pruebas que demuestren que una empresa no puede consultar ni modificar datos de otra.
7. Presentar arquitectura y decisiones tecnológicas justificadas, sin implementarlas hasta que sean aprobadas.

**Criterio para autorizar el inicio de implementación:** el propietario del producto debe poder revisar y aprobar la arquitectura, el modelo de datos, el aislamiento multiempresa y el plan de pruebas antes de crear el núcleo funcional.

---

**Fin de la especificación.**
