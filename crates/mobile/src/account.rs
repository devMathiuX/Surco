//! Cuenta y sincronización con la PC: el mismo proyecto de Supabase y el
//! mismo motor (`surco-sync`) que la versión de escritorio
//! (crates/app/src/account.rs). En el teléfono se entra con el código de 6
//! dígitos del mail: el link del mail apunta a 127.0.0.1, que acá no sirve.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use surco_storage::{Store, SYNC_TABLES};
use surco_sync::{Client, Config, Error, Session};

use crate::{Core, Result, SurcoError};

/// El proyecto de Supabase de Surco (la clave es la pública, como en la PC).
const URL: &str = "https://toctkkrstlzzncgyvctl.supabase.co";
const KEY: &str = "sb_publishable_HZpsXBr5Mxyv1ZFnecG1QA_Q20Mlasp";

/// Archivo con la sesión, dentro de la carpeta privada de la app.
const SESSION_FILE: &str = "cuenta.json";

/// Resultado de una vuelta de sincronización.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SyncSummary {
    pub pushed: u32,
    pub pulled: u32,
    /// Tablas que cambiaron en el teléfono (la app recarga lo que muestra).
    pub changed: Vec<String>,
}

pub(crate) fn client() -> Client {
    Client::new(Config {
        url: URL.into(),
        key: KEY.into(),
    })
}

impl From<Error> for SurcoError {
    fn from(e: Error) -> Self {
        match e {
            Error::SignedOut => Self::SignedOut(e.to_string()),
            Error::Paused => Self::Paused(e.to_string()),
            Error::Network(_) => Self::Network(crate::chain(&e)),
            Error::Api {
                status: 400..=499, ..
            } => Self::Invalid(e.to_string()),
            e => Self::Network(crate::chain(&e)),
        }
    }
}

impl Core {
    fn session_path(&self) -> PathBuf {
        self.dir.join(SESSION_FILE)
    }

    pub(crate) fn session(&self) -> Option<Session> {
        let text = std::fs::read_to_string(self.session_path()).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub(crate) fn save_session(&self, s: &Session) -> Result<()> {
        let json = serde_json::to_string(s).map_err(|e| SurcoError::Storage(e.to_string()))?;
        std::fs::write(self.session_path(), json).map_err(|e| SurcoError::Storage(e.to_string()))
    }

    fn forget_session(&self) {
        let _ = std::fs::remove_file(self.session_path());
        if let Ok(mut store) = self.store() {
            if let Err(e) = store.sync_end() {
                tracing::warn!(error = %e, "olvidar el estado de sincronización");
            }
        }
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Core {
    /// El mail de la cuenta abierta, si hay.
    pub fn account_email(&self) -> Option<String> {
        self.session().map(|s| s.email)
    }

    /// Manda el mail con el código (crea la cuenta si no existe).
    pub async fn send_code(&self, email: String) -> Result<()> {
        let email = email.trim();
        if !email.contains('@') {
            return Err(SurcoError::Invalid("ese mail no parece válido".into()));
        }
        Ok(client().send_code(email, None).await?)
    }

    /// Entra con el código del mail. Devuelve el mail de la cuenta.
    pub async fn verify_code(&self, email: String, code: String) -> Result<String> {
        let code: String = code.chars().filter(char::is_ascii_digit).collect();
        let session = client().verify_code(email.trim(), &code).await?;
        self.save_session(&session)?;
        Ok(session.email)
    }

    /// Cierra la sesión en este teléfono (los datos locales quedan).
    pub async fn sign_out(&self) -> Result<()> {
        let session = self.session();
        self.forget_session();
        if let Some(s) = session {
            let _ = client().sign_out(&s).await;
        }
        Ok(())
    }

    /// Borra la cuenta y todo lo que hay en la nube (lo local queda).
    pub async fn delete_account(&self) -> Result<()> {
        let mut s = self
            .session()
            .ok_or_else(|| SurcoError::SignedOut("no hay sesión".into()))?;
        let c = client();
        if s.expiring() {
            s = c.refresh(&s).await?;
        }
        c.rpc(&s, "delete_my_account").await?;
        self.forget_session();
        Ok(())
    }

    /// Hay cambios en el teléfono que todavía no subieron.
    pub fn has_pending_changes(&self) -> bool {
        self.store()
            .ok()
            .and_then(|s| s.has_dirty().ok())
            .unwrap_or(false)
    }

    /// Una vuelta: sube lo que cambió acá y trae lo que cambió en la nube.
    /// Sin sesión no hace nada. Si ya hay una vuelta en curso, no arranca
    /// otra.
    pub async fn sync_now(&self) -> Result<SyncSummary> {
        let Some(mut session) = self.session() else {
            return Ok(SyncSummary {
                pushed: 0,
                pulled: 0,
                changed: Vec::new(),
            });
        };
        if self.syncing.swap(true, Ordering::AcqRel) {
            return Ok(SyncSummary {
                pushed: 0,
                pulled: 0,
                changed: Vec::new(),
            });
        }
        let before = session.clone();
        // Una conexión propia a la base: la vuelta tiene esperas de red y
        // la de `Core` no se puede tener tomada mientras tanto.
        let outcome = async {
            let mut store =
                Store::open(&self.db_path()).map_err(|e| Error::Local(e.to_string()))?;
            store
                .sync_begin(&session.user_id)
                .map_err(|e| Error::Local(e.to_string()))?;
            surco_sync::sync(&client(), &mut session, &mut store, SYNC_TABLES).await
        }
        .await;
        if outcome.is_ok() {
            self.reshare_changed(&mut session).await;
        }
        self.syncing.store(false, Ordering::Release);
        if session != before {
            self.save_session(&session)?;
        }
        match outcome {
            Ok(report) => {
                if report.changed.contains(&"matches") {
                    if let Ok(store) = self.store() {
                        if let Ok(m) = store.matches() {
                            self.resolver.seed(m);
                        }
                    }
                }
                Ok(SyncSummary {
                    pushed: u32::try_from(report.pushed).unwrap_or(u32::MAX),
                    pulled: u32::try_from(report.pulled).unwrap_or(u32::MAX),
                    changed: report.changed.iter().map(|s| (*s).to_owned()).collect(),
                })
            }
            Err(Error::SignedOut) => {
                self.forget_session();
                Err(SurcoError::from(Error::SignedOut))
            }
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn without_account_nothing_syncs() {
        let dir = std::env::temp_dir().join(format!("surco-mobile-acc-{}", std::process::id()));
        let core = Core::new(dir.to_string_lossy().into_owned()).unwrap();
        assert_eq!(core.account_email(), None);
        let r = core.sync_now().await.unwrap();
        assert_eq!((r.pushed, r.pulled), (0, 0));
        assert!(matches!(
            core.send_code("no-es-un-mail".into()).await,
            Err(SurcoError::Invalid(_))
        ));
        core.sign_out().await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
