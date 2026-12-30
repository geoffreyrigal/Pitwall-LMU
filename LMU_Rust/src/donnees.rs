//! Une lecture complète de la mémoire partagée, à un instant donné.
#![allow(non_snake_case)]

use crate::rf2::{
    SimInfoAPI, players_driver_num, players_telemetry_num, rF2Extended, rF2Scoring,
    rF2ScoringInfo, rF2Telemetry, rF2VehicleScoring, rF2VehicleTelemetry,
};

pub const CLASSEMENTS: [&str; 4] = ["GT3", "LMP3", "LMP2", "Hyper"];
pub const GRAVITY: f64 = 9.81;

/// En Python, `cars`, `t`, `s`, `e` et `scoring_info` sont des vues directes
/// sur la mémoire du jeu. Ici, `Donnees::lire` copie les buffers d'un coup ;
/// il faut l'appeler à chaque fois qu'on veut des valeurs à jour.
pub struct Donnees {
    pub scor: Box<rF2Scoring>,
    pub tele: Box<rF2Telemetry>,
    pub ext: Box<rF2Extended>,
    joueur: Option<usize>,
    joueur_tele: Option<usize>,
}

impl Donnees {
    pub fn lire(info: &SimInfoAPI) -> Self {
        let scor = info.Rf2Scor();
        let tele = info.Rf2Tele();
        let ext = info.Rf2Ext();
        let joueur = players_driver_num(&scor);
        let joueur_tele = players_telemetry_num(&scor, &tele);
        Self { scor, tele, ext, joueur, joueur_tele }
    }

    /// `cars = info.Rf2Scor.mVehicles` (limité aux voitures présentes)
    pub fn cars(&self) -> &[rF2VehicleScoring] {
        let n = usize::try_from(self.scor.mScoringInfo.mNumVehicles).unwrap_or(0);
        &self.scor.mVehicles[..n.min(self.scor.mVehicles.len())]
    }

    /// `t = info.playersVehicleTelemetry()` (`None` si pas de joueur en piste)
    pub fn t(&self) -> Option<&rF2VehicleTelemetry> {
        self.joueur_tele.map(|i| &self.tele.mVehicles[i])
    }

    /// `s = info.playersVehicleScoring()` (`None` si pas de joueur en piste)
    pub fn s(&self) -> Option<&rF2VehicleScoring> {
        self.joueur.map(|i| &self.scor.mVehicles[i])
    }

    /// `e = info.Rf2Ext`
    pub fn e(&self) -> &rF2Extended {
        &self.ext
    }

    /// `scoring_info = info.Rf2Scor.mScoringInfo`
    pub fn scoring_info(&self) -> &rF2ScoringInfo {
        &self.scor.mScoringInfo
    }
}

/// `info.isRF2running()` : le jeu est-il lancé ? (vérifié par nom de processus,
/// comme `psutil` côté Python)
#[cfg(windows)]
pub fn jeu_lance() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    const NOMS: [&str; 2] = ["le mans ultimate.exe", "rfactor2.exe"];

    // SAFETY : appels Win32 standards, `entree` est initialisée avec sa taille.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut entree: PROCESSENTRY32W = std::mem::zeroed();
        entree.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        let mut trouve = false;
        let mut ok = Process32FirstW(snap, &mut entree);
        while ok != 0 {
            let nom = &entree.szExeFile;
            let len = nom.iter().position(|&c| c == 0).unwrap_or(nom.len());
            let nom = String::from_utf16_lossy(&nom[..len]).to_ascii_lowercase();
            if NOMS.contains(&nom.as_str()) {
                trouve = true;
                break;
            }
            ok = Process32NextW(snap, &mut entree);
        }
        CloseHandle(snap);
        trouve
    }
}

#[cfg(not(windows))]
pub fn jeu_lance() -> bool {
    false
}
