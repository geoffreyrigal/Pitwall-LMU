//! Messages de la console : `WARN - texte` (rouge), `INFO - texte` (jaune),
//! ` OK  - texte` (vert), et le lien / mot de passe à partager.
//!
//! Les couleurs passent par les séquences ANSI, activées au démarrage sur la
//! console Windows (`activer`). Sans console (sortie redirigée, `NO_COLOR`),
//! le texte reste lisible, sans couleur.

use std::{
    fmt::Display,
    io::{IsTerminal, Write},
    sync::atomic::{AtomicBool, Ordering},
};

static COULEURS: AtomicBool = AtomicBool::new(false);

const RAZ: &str = "\x1b[0m";
const GRAS: &str = "\x1b[1m";
const ROUGE: &str = "\x1b[91m";
const JAUNE: &str = "\x1b[93m";
const VERT: &str = "\x1b[92m";
const CYAN: &str = "\x1b[96m";

/// Active les couleurs si la sortie est une console qui les accepte, et donne
/// un titre à la fenêtre.
pub fn activer() {
    if std::env::var_os("NO_COLOR").is_some() || !std::io::stdout().is_terminal() {
        return;
    }
    COULEURS.store(systeme::activer_ansi(), Ordering::Relaxed);
    systeme::titre_fenetre("Pitwall LMU");
}

/// Code de couleur, ou rien si les couleurs sont coupées.
fn c(code: &'static str) -> &'static str {
    if COULEURS.load(Ordering::Relaxed) { code } else { "" }
}

/// Étiquette colorée sur 4 caractères, puis « - » : `WARN - texte`.
fn ligne(couleur: &'static str, etiquette: &str, message: impl Display) -> String {
    format!("{}{etiquette}{} - {message}", c(couleur), c(RAZ))
}

pub fn ok(message: impl Display) {
    println!("{}", ligne(VERT, " OK ", message));
}

pub fn info(message: impl Display) {
    println!("{}", ligne(JAUNE, "INFO", message));
}

pub fn attention(message: impl Display) {
    eprintln!("{}", ligne(ROUGE, "WARN", message));
}

pub fn erreur(message: impl Display) {
    eprintln!("{}", ligne(ROUGE, "ERR ", message));
}

/// Ce qu'il faut faire, après un WARN ou une ERR : `HELP - texte` (cyan).
pub fn aide(message: impl Display) {
    println!("{}", ligne(CYAN, "HELP", message));
}

/// Question, la réponse se tape sur la même ligne.
pub fn question(message: impl Display) {
    print!("{message}");
    let _ = std::io::stdout().flush();
}

/// `Libellé : valeur`, libellés alignés (lien et mot de passe à partager).
pub fn valeurs(lignes: &[(&str, &str)]) {
    let largeur = lignes.iter().map(|(l, _)| l.chars().count()).max().unwrap_or(0);
    println!();
    for (libelle, valeur) in lignes {
        println!("{libelle:<largeur$} : {}{valeur}{}", c(GRAS), c(RAZ));
    }
    println!();
}

#[cfg(windows)]
mod systeme {
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE, SetConsoleMode, SetConsoleTitleW,
    };

    /// Active les séquences ANSI sur stdout et stderr (Windows 10 et plus).
    pub fn activer_ansi() -> bool {
        [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].into_iter().all(|flux| {
            // SAFETY: appels Win32 sur les poignées standard du processus.
            unsafe {
                let h = GetStdHandle(flux);
                let mut mode = 0;
                GetConsoleMode(h, &mut mode) != 0
                    && SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
            }
        })
    }

    pub fn titre_fenetre(titre: &str) {
        let large: Vec<u16> = titre.encode_utf16().chain([0]).collect();
        // SAFETY: chaîne UTF-16 terminée par 0, vivante pendant l'appel.
        unsafe {
            SetConsoleTitleW(large.as_ptr());
        }
    }
}

#[cfg(not(windows))]
mod systeme {
    /// Les terminaux Linux/macOS comprennent déjà les séquences ANSI.
    pub fn activer_ansi() -> bool {
        true
    }

    pub fn titre_fenetre(_titre: &str) {}
}
