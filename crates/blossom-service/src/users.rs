use blossom_domain::{Id, now};

use crate::{Result, Service};

impl Service {
    /// Stellt sicher, dass der Besitzer existiert, und gibt seine ID zurück.
    /// Beim ersten Start legt das den Admin an; der Google-Login (M1) ordnet sich
    /// später über die E-Mail zu.
    pub fn ensure_owner(&self, email: &str) -> Result<Id> {
        let email = email.trim().to_lowercase();
        self.store.write(|repo| {
            if let Some(user) = repo.user_by_email(&email)? {
                return Ok(user.id);
            }
            let id = Id::new();
            repo.insert_user(id, &email, "admin", now())?;
            repo.insert_audit(id, None, "user.create", &format!("user:{id}"), now())?;
            tracing::info!(%email, "created owner account");
            Ok(id)
        })
    }
}
