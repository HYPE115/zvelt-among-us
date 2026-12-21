//! Petit wrapper pour garder un `GenericDetour` de retour dans un `static`.

use retour::{Function, GenericDetour};
use std::sync::OnceLock;

pub struct Detour<T: Function>(GenericDetour<T>);

// Le detour n'est utilisé que depuis le thread de la fonction hookée et son
// trampoline est immuable après installation.
unsafe impl<T: Function> Send for Detour<T> {}
unsafe impl<T: Function> Sync for Detour<T> {}

impl<T: Function> Detour<T> {
    /// Crée le hook, le stocke dans `slot` (visible du detour) puis l'active.
    ///
    /// # Safety
    /// `target` et `detour` doivent avoir la même signature que la fonction
    /// réelle, et le code hooké doit rester vivant.
    pub unsafe fn install(
        slot: &'static OnceLock<Self>,
        target: T,
        detour: T,
    ) -> Result<(), String> {
        // Déjà installé (ou en cours de retry après un échec d'allocation).
        if slot.get().is_some() {
            return Ok(());
        }
        let generic = GenericDetour::new(target, detour)
            .map_err(|e| format!("retour create: {e}"))?;
        let _ = slot.set(Self(generic));
        slot.get()
            .unwrap()
            .0
            .enable()
            .map_err(|e| format!("retour enable: {e}"))
    }
}

impl<T: Function> std::ops::Deref for Detour<T> {
    type Target = GenericDetour<T>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
