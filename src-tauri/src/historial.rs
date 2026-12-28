//! Los mensajes recientes que WhatsApp Web pierde al vincular una cuenta.
//!
//! Al vincular, el móvil manda el historial en bloques de unos cuatro mil
//! mensajes, del más nuevo al más viejo, y WhatsApp guarda cada bloque en una
//! sola transacción. Si un mensaje lleva un `_` en su identificador, al releer
//! la clave (`mío_chat_id`) toma lo que sigue al guion bajo por el autor, no lo
//! reconoce como contacto (`InvalidWidError`) y **se cae el bloque entero**.
//! WhatsApp lo da por aplicado igualmente: no hay aviso ni reintento.
//!
//! El 28-12-2026 cuatro mensajes así dejaron fuera los 3.932 del primer bloque,
//! una semana de conversaciones, en cada vinculación. Aquí se cambia ese `_`
//! por un `-` antes de que WhatsApp guarde el bloque; el resto queda idéntico, y
//! si algo no cuadra el bloque pasa tal como llegó (ADR-074).
//!
//! Cada bloque revisado deja una línea en el registro, sin datos del chat. Lo
//! prueba `cargo run --example banco_historial`.

pub const SCRIPT: &str = include_str!("historial.js");
