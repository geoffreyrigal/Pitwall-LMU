//! Plugin de mémoire partagée rF2 dans Le Mans Ultimate.
//!
//! La télémétrie (`$rFactor2SMMP_…$`) n'existe que si le jeu charge
//! `rFactor2SharedMemoryMapPlugin64.dll`. Au démarrage, Pitwall :
//! 1. trouve le dossier de LMU (bibliothèques Steam) ;
//! 2. y copie le plugin s'il manque (`Plugins/`), depuis les fichiers livrés
//!    avec Pitwall ;
//! 3. l'active dans `UserData/player/CustomPluginVariables.JSON`
//!    (`" Enabled": 1`, avec l'espace : c'est le nom attendu par le jeu).
//!
//! Rien n'est modifié pendant que le jeu tourne : il réécrit ce fichier en
//! quittant, notre modification serait perdue.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::lanceur;

pub const NOM_PLUGIN: &str = "rFactor2SharedMemoryMapPlugin64.dll";
const DOSSIER_JEU: &str = "Le Mans Ultimate";
const EXE_JEU: &str = "Le Mans Ultimate.exe";

/// Résultat de la vérification.
#[derive(Debug, PartialEq, Eq)]
pub enum Etat {
    /// Plugin présent et activé : rien à faire.
    Pret,
    /// Plugin copié et/ou activé à l'instant (pris en compte au prochain lancement du jeu).
    Installe { copie: bool, active: bool },
    /// Il manque quelque chose mais le jeu tourne : à refaire jeu fermé.
    JeuLance,
    /// Impossible (jeu introuvable, plugin non fourni, fichier illisible…).
    Impossible(String),
}

/// Dossier de Steam, d'après le registre (`HKCU\Software\Valve\Steam`).
fn dossier_steam() -> Option<PathBuf> {
    let sortie = std::process::Command::new("reg")
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .output()
        .ok()?;
    let texte = String::from_utf8_lossy(&sortie.stdout);
    texte.lines().find_map(|ligne| {
        let (_, valeur) = ligne.split_once("REG_SZ")?;
        let valeur = valeur.trim();
        (!valeur.is_empty()).then(|| PathBuf::from(valeur.replace('/', "\\")))
    })
}

/// Bibliothèques Steam listées dans `libraryfolders.vdf`
/// (lignes `"path"		"D:\\SteamLibrary"`).
fn bibliotheques(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|ligne| {
            let ligne = ligne.trim();
            let reste = ligne.strip_prefix("\"path\"")?.trim();
            let chemin = reste.strip_prefix('"')?.strip_suffix('"')?;
            Some(PathBuf::from(chemin.replace("\\\\", "\\")))
        })
        .collect()
}

/// Dossier d'installation de LMU, cherché dans toutes les bibliothèques Steam.
pub fn dossier_lmu() -> Option<PathBuf> {
    let mut steam: Vec<PathBuf> = dossier_steam().into_iter().collect();
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = std::env::var_os(variable) {
            steam.push(PathBuf::from(base).join("Steam"));
        }
    }
    let mut biblios = Vec::new();
    for s in &steam {
        biblios.push(s.clone());
        if let Ok(vdf) = std::fs::read_to_string(s.join("steamapps").join("libraryfolders.vdf")) {
            biblios.extend(bibliotheques(&vdf));
        }
    }
    biblios
        .into_iter()
        .map(|b| b.join("steamapps").join("common").join(DOSSIER_JEU))
        .find(|d| d.join(EXE_JEU).is_file())
}

/// Le plugin est-il activé dans la configuration (texte du fichier) ?
fn est_active(config: &Value) -> bool {
    config
        .get(NOM_PLUGIN)
        .and_then(|p| p.get(" Enabled"))
        .and_then(Value::as_i64)
        == Some(1)
}

/// Configuration avec le plugin activé (les autres réglages sont gardés).
fn activer(mut config: Value) -> Value {
    if !config.is_object() {
        config = Value::Object(Map::new());
    }
    let plugins = config.as_object_mut().expect("objet");
    let entree = plugins
        .entry(NOM_PLUGIN)
        .or_insert_with(|| Value::Object(Map::new()));
    if !entree.is_object() {
        *entree = Value::Object(Map::new());
    }
    entree
        .as_object_mut()
        .expect("objet")
        .insert(" Enabled".to_owned(), Value::from(1));
    config
}

/// Lit `CustomPluginVariables.JSON` (absent : configuration vide).
fn lire_config(chemin: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(chemin) {
        Ok(texte) => serde_json::from_str(texte.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{} is not valid JSON: {e}", chemin.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Object(Map::new())),
        Err(e) => Err(format!("cannot read {}: {e}", chemin.display())),
    }
}

/// Vérifie le plugin et l'installe / l'active si besoin (voir le module).
pub fn verifier(jeu_lance: bool) -> Etat {
    let Some(jeu) = dossier_lmu() else {
        return Etat::Impossible("Le Mans Ultimate not found in Steam libraries".into());
    };
    let dll = jeu.join("Plugins").join(NOM_PLUGIN);
    let chemin_config = jeu.join("UserData").join("player").join("CustomPluginVariables.JSON");
    let config = match lire_config(&chemin_config) {
        Ok(c) => c,
        Err(e) => return Etat::Impossible(e),
    };

    let copier = !dll.is_file();
    let activer_config = !est_active(&config);
    if !copier && !activer_config {
        return Etat::Pret;
    }
    if jeu_lance {
        return Etat::JeuLance;
    }

    if copier {
        let Some(source) = lanceur::fichiers_fournis(NOM_PLUGIN).into_iter().find(|p| p.is_file())
        else {
            return Etat::Impossible(format!("{NOM_PLUGIN} is not shipped with Pitwall"));
        };
        if let Err(e) = std::fs::create_dir_all(jeu.join("Plugins")).and_then(|()| std::fs::copy(&source, &dll))
        {
            return Etat::Impossible(format!("cannot copy the plugin to {}: {e}", dll.display()));
        }
    }

    if activer_config {
        // Copie de sauvegarde de la configuration d'origine (une seule fois)
        let sauvegarde = chemin_config.with_extension("JSON.pitwall-backup");
        if chemin_config.is_file() && !sauvegarde.exists() {
            let _ = std::fs::copy(&chemin_config, &sauvegarde);
        }
        let texte = match serde_json::to_string_pretty(&activer(config)) {
            Ok(t) => t,
            Err(e) => return Etat::Impossible(e.to_string()),
        };
        let ecrit = chemin_config
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&chemin_config, texte));
        if let Err(e) = ecrit {
            return Etat::Impossible(format!("cannot write {}: {e}", chemin_config.display()));
        }
    }
    Etat::Installe { copie: copier, active: activer_config }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bibliotheques_steam() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(
            bibliotheques(vdf),
            vec![PathBuf::from(r"C:\Program Files (x86)\Steam"), PathBuf::from(r"D:\SteamLibrary")]
        );
    }

    #[test]
    fn activation_du_plugin() {
        let config = json!({
            "TrackIR_LMU_Plugin.dll": { " Enabled": 1 },
            NOM_PLUGIN: { " Enabled": 0, "DebugOutputLevel": 0 }
        });
        assert!(!est_active(&config));
        let active = activer(config);
        assert!(est_active(&active));
        // Les autres réglages et plugins sont gardés
        assert_eq!(active[NOM_PLUGIN]["DebugOutputLevel"], 0);
        assert_eq!(active["TrackIR_LMU_Plugin.dll"][" Enabled"], 1);
        // Fichier absent ou vide : entrée créée
        assert!(est_active(&activer(json!({}))));
    }
}
