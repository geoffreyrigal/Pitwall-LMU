//! Démarrage « double-clic » du serveur : code d'accès demandé au lancement
//! (et mémorisé), tunnel Cloudflare lancé tout seul, lien public affiché et
//! copié dans le presse-papiers.

use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hasher},
    io::{self, BufRead, BufReader, Write},
    net::SocketAddr,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use crate::console;

/// Dossier des réglages : `%APPDATA%\\Pitwall`.
fn dossier_reglages() -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
    base.join("Pitwall")
}

/// Fichier où est mémorisé le dernier code d'accès choisi.
fn fichier_code() -> PathBuf {
    dossier_reglages().join("code.txt")
}

/// Fichier du tunnel fixe (`{"url": …, "token": …}`).
fn fichier_tunnel() -> PathBuf {
    dossier_reglages().join("tunnel.json")
}

/// Tunnel Cloudflare nommé, créé dans le tableau de bord (Zero Trust →
/// Networks → Tunnels) : adresse fixe sur ton domaine.
pub struct TunnelFixe {
    /// Adresse publique, par exemple `https://pitwall.mondomaine.com`.
    pub url: String,
    /// Jeton du tunnel (secret : jamais affiché).
    jeton: String,
}

/// Jeton du tunnel dans ce qu'on a collé : le jeton seul, ou toute la
/// commande donnée par Cloudflare (`cloudflared service install eyJ…`).
fn extraire_jeton(saisie: &str) -> Option<String> {
    saisie
        .split_whitespace()
        .rev()
        .find(|mot| mot.starts_with("eyJ") && mot.len() > 50)
        .map(str::to_owned)
}

/// `pitwall.mondomaine.com/` → `https://pitwall.mondomaine.com`
fn normaliser_url(saisie: &str) -> Option<String> {
    let url = saisie.trim().trim_end_matches('/');
    if url.is_empty() || url.contains(char::is_whitespace) {
        return None;
    }
    Some(if url.starts_with("https://") || url.starts_with("http://") {
        url.to_owned()
    } else {
        format!("https://{url}")
    })
}

/// Tunnel fixe enregistré par `configurer_tunnel`, s'il y en a un.
pub fn tunnel_fixe() -> Option<TunnelFixe> {
    let texte = std::fs::read_to_string(fichier_tunnel()).ok()?;
    let json: serde_json::Value = serde_json::from_str(&texte).ok()?;
    Some(TunnelFixe {
        url: normaliser_url(json.get("url")?.as_str()?)?,
        jeton: extraire_jeton(json.get("token")?.as_str()?)?,
    })
}

fn lire_ligne() -> String {
    let mut saisie = String::new();
    let _ = io::stdin().lock().read_line(&mut saisie);
    saisie.trim().to_owned()
}

/// Demande l'adresse et le jeton du tunnel fixe, et les enregistre.
pub fn configurer_tunnel() -> anyhow::Result<TunnelFixe> {
    console::info("Fixed tunnel setup (Cloudflare dashboard > Zero Trust > Networks > Tunnels)");
    let url = loop {
        console::question("Public URL (e.g. pitwall.mydomain.com): ");
        match normaliser_url(&lire_ligne()) {
            Some(url) => break url,
            None => console::attention("Invalid URL"),
        }
    };
    let jeton = loop {
        console::question("Tunnel token (or the whole install command): ");
        match extraire_jeton(&lire_ligne()) {
            Some(jeton) => break jeton,
            None => console::attention("No tunnel token found (it starts with \"eyJ\")"),
        }
    };
    let chemin = fichier_tunnel();
    if let Some(dossier) = chemin.parent() {
        std::fs::create_dir_all(dossier)?;
    }
    let json = serde_json::json!({ "url": url, "token": jeton });
    std::fs::write(&chemin, serde_json::to_string_pretty(&json)?)?;
    console::ok(format!("Fixed tunnel saved ({})", chemin.display()));
    Ok(TunnelFixe { url, jeton })
}

/// Code au hasard, facile à dicter (sans 0/O ni 1/I/L).
pub fn code_aleatoire() -> String {
    const LETTRES: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64),
    );
    let mut x = hasher.finish();
    (0..8)
        .map(|_| {
            let c = LETTRES[(x % LETTRES.len() as u64) as usize] as char;
            x /= LETTRES.len() as u64;
            c
        })
        .collect()
}

/// Demande le code d'accès dans la console. Entrée vide : on garde le dernier
/// code (ou un code tiré au hasard la première fois). Le choix est mémorisé.
pub fn demander_code() -> String {
    let chemin = fichier_code();
    let precedent = std::fs::read_to_string(&chemin)
        .ok()
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    let propose = precedent.unwrap_or_else(code_aleatoire);

    console::question(format!("Password (Enter = {propose}): "));
    let mut saisie = String::new();
    let _ = io::stdin().lock().read_line(&mut saisie);
    let code = match saisie.trim() {
        "" => propose,
        c => c.to_owned(),
    };

    if let Some(dossier) = chemin.parent() {
        let _ = std::fs::create_dir_all(dossier);
    }
    if let Err(e) = std::fs::write(&chemin, &code) {
        console::attention(format!("Password not saved ({}): {e}", chemin.display()));
    }
    code
}

/// Fichier livré avec Pitwall : à côté de `pitwall.exe` (installateur), puis
/// dans `LMU_Rust/installer/` (lancé depuis les sources, après
/// `build-installer.ps1`). Chemins candidats, existants ou non.
pub fn fichiers_fournis(nom: &str) -> Vec<PathBuf> {
    let mut candidats = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dossier) = exe.parent()
    {
        candidats.push(dossier.join(nom));
        // target/release/pitwall.exe → LMU_Rust/installer/<nom>
        if let Some(projet) = dossier.parent().and_then(|d| d.parent()) {
            candidats.push(projet.join("installer").join(nom));
        }
    }
    candidats
}

/// Où chercher `cloudflared.exe`, dans l'ordre :
/// 1. à côté de `pitwall.exe` (installateur) ;
/// 2. `LMU_Rust/installer/` (lancé depuis les sources, après `build-installer.ps1`) ;
/// 3. les dossiers d'installation de winget et du MSI de Cloudflare ;
/// 4. sinon le PATH.
fn cloudflared() -> PathBuf {
    let mut candidats = fichiers_fournis("cloudflared.exe");
    for (variable, chemin) in [
        ("ProgramFiles(x86)", "cloudflared\\cloudflared.exe"),
        ("ProgramFiles", "cloudflared\\cloudflared.exe"),
        ("LOCALAPPDATA", "Microsoft\\WinGet\\Links\\cloudflared.exe"),
    ] {
        if let Some(base) = std::env::var_os(variable) {
            candidats.push(PathBuf::from(base).join(chemin));
        }
    }
    candidats
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("cloudflared"))
}

/// Adresse publique dans une ligne du journal de cloudflared
/// (`|  https://mots-au-hasard.trycloudflare.com  |`).
fn adresse_tunnel(ligne: &str) -> Option<&str> {
    let debut = ligne.find("https://")?;
    let url = ligne[debut..].split_whitespace().next()?;
    let url = url.trim_end_matches(['|', '"', ',']);
    (url.ends_with(".trycloudflare.com") && !url.contains("api.trycloudflare.com")).then_some(url)
}

/// Tunnel Cloudflare (« quick tunnel », sans compte) : arrêté avec la valeur.
pub struct Tunnel(Child);

impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Lance cloudflared et renvoie l'adresse publique dès que le tunnel marche
/// (au plus ~30 s ; `None` sinon, cloudflared continue d'essayer).
///
/// Avec `fixe` : tunnel nommé (adresse fixe, jeton passé par la variable
/// d'environnement `TUNNEL_TOKEN` pour ne pas apparaître dans la ligne de
/// commande). Sinon : « quick tunnel » `trycloudflare.com`, adresse au hasard.
pub fn lancer_tunnel(
    local: SocketAddr,
    fixe: Option<&TunnelFixe>,
) -> anyhow::Result<(Tunnel, Option<String>)> {
    let mut commande = Command::new(cloudflared());
    match fixe {
        Some(f) => {
            commande.args(["tunnel", "--no-autoupdate", "run"]).env("TUNNEL_TOKEN", &f.jeton);
        }
        None => {
            let cible = if local.ip().is_unspecified() {
                format!("http://127.0.0.1:{}", local.port())
            } else {
                format!("http://{local}")
            };
            commande.args(["tunnel", "--no-autoupdate", "--url", &cible]);
        }
    }
    let mut enfant = commande
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            anyhow::anyhow!(
                "cloudflared not found or cannot start ({e}). \
                 Install it with \"winget install --id Cloudflare.cloudflared\" \
                 or run build-installer.ps1"
            )
        })?;

    // cloudflared écrit son journal sur stderr : on le lit jusqu'au bout (sinon
    // il se bloquerait) et on signale le moment où le tunnel marche.
    let journal = enfant.stderr.take().expect("stderr is piped");
    let url_fixe = fixe.map(|f| f.url.clone());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut envoye = false;
        for ligne in BufReader::new(journal).lines().map_while(Result::ok) {
            if envoye {
                continue;
            }
            let url = match &url_fixe {
                // Tunnel nommé : prêt à la première connexion à Cloudflare
                Some(url) => ligne.contains("Registered tunnel connection").then(|| url.clone()),
                None => adresse_tunnel(&ligne).map(str::to_owned),
            };
            if let Some(url) = url {
                let _ = tx.send(url);
                envoye = true;
            }
        }
    });
    let url = rx.recv_timeout(Duration::from_secs(30)).ok();
    Ok((Tunnel(enfant), url))
}

/// Copie un texte dans le presse-papiers Windows (`clip.exe`).
pub fn copier(texte: &str) -> bool {
    let Ok(mut clip) = Command::new("clip").stdin(Stdio::piped()).spawn() else {
        return false;
    };
    let ecrit = clip.stdin.take().is_some_and(|mut e| e.write_all(texte.as_bytes()).is_ok());
    clip.wait().is_ok_and(|s| s.success()) && ecrit
}

/// Laisse la fenêtre ouverte (lancement par double-clic) jusqu'à Entrée.
pub fn attendre_entree() {
    console::question("Press Enter to close.");
    let _ = io::stdin().lock().read_line(&mut String::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresse_du_tunnel() {
        assert_eq!(
            adresse_tunnel("INF |  https://red-blue-cat.trycloudflare.com                    |"),
            Some("https://red-blue-cat.trycloudflare.com")
        );
        assert_eq!(adresse_tunnel("INF Requesting new quick Tunnel on trycloudflare.com..."), None);
        assert_eq!(adresse_tunnel("see https://www.cloudflare.com/website-terms/"), None);
        assert_eq!(
            adresse_tunnel("ERR failed: Post \"https://api.trycloudflare.com/tunnel\""),
            None
        );
    }

    #[test]
    fn saisie_du_tunnel_fixe() {
        let jeton = format!("eyJ{}", "a".repeat(60));
        assert_eq!(extraire_jeton(&jeton), Some(jeton.clone()));
        assert_eq!(
            extraire_jeton(&format!("cloudflared.exe service install {jeton}")),
            Some(jeton.clone())
        );
        assert_eq!(extraire_jeton("pas de jeton"), None);
        assert_eq!(
            normaliser_url("pitwall.exemple.fr/").as_deref(),
            Some("https://pitwall.exemple.fr")
        );
        assert_eq!(normaliser_url("  "), None);
    }

    #[test]
    fn code_au_hasard() {
        let c = code_aleatoire();
        assert_eq!(c.len(), 8);
        assert!(c.chars().all(|c| c.is_ascii_alphanumeric()));
    }
}
