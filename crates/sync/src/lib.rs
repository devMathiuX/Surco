//! Cuentas y sincronización local-first contra Supabase.
//!
//! No sabe nada de música: sirve para cualquier app que guarde sus datos en
//! local y quiera llevarlos a otros equipos.
//!
//! - [`Client`] habla con Supabase por REST: login con código por mail
//!   (Auth), y subir/traer filas (PostgREST).
//! - [`sync`] hace una vuelta: sube lo que cambió en el equipo (`dirty`) y
//!   trae lo que cambió en la nube desde el último cursor.
//! - La app implementa [`Local`] sobre su base.
//!
//! Reglas del servidor (ver `supabase/migrations/` del repo): cada tabla
//! tiene `user_id`, `updated_at` (ms del cliente; gana el más nuevo),
//! `deleted` (borrado con marca) y `server_at` (lo pone el servidor; es el
//! cursor para traer cambios). Un trigger no deja pisar una fila con una más
//! vieja y RLS no deja ver filas de otro usuario.

mod client;
mod engine;
pub mod link;

pub use client::{Client, Config, Session};
pub use engine::{sync, Local, Report, Table};

/// Errores de este crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("sin conexión con la nube: {0}")]
    Network(#[from] reqwest::Error),
    /// La sesión venció y no se pudo renovar: hay que volver a entrar.
    #[error("la sesión venció, volvé a entrar")]
    SignedOut,
    #[error("la nube respondió {status}: {message}")]
    Api { status: u16, message: String },
    /// El proyecto de Supabase está en pausa (plan gratis, una semana sin uso).
    #[error("la nube está en pausa")]
    Paused,
    #[error("respuesta ilegible de la nube: {0}")]
    Json(#[from] serde_json::Error),
    #[error("base local: {0}")]
    Local(String),
}

pub type Result<T> = std::result::Result<T, Error>;
