// Le gros `json!` de `etat::rapide` dépasse la limite par défaut (128).
#![recursion_limit = "512"]

pub mod donnees;
pub mod etat;
pub mod chrono;
pub mod console;
pub mod lanceur;
pub mod lmu;
pub mod plugin;
pub mod tours;
pub mod rf2;
