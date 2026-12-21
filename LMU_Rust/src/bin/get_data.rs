#![allow(non_snake_case)]

use std::{
    sync::{Mutex, atomic::AtomicBool},
    thread::JoinHandle,
};

use anyhow::Context;
// `sys.path.append(".../pyRfactor2SharedMemory")` + `from sharedMemoryAPI import SimInfoAPI`
use lmu_rust::rf2::{
    SimInfoAPI, cbytestring, players_driver_num, players_telemetry_num, rF2Extended, rF2Scoring,
    rF2ScoringInfo, rF2Telemetry, rF2VehicleScoring, rF2VehicleTelemetry,
};

// `os.chdir(project_path)` n'est pas repris : en Rust l'exécutable est dans
// `target/`, le chemin des fichiers statiques sera donné au serveur web.

// ───────────────────────────── Serveur web ─────────────────────────────

// `app = Flask(__name__, static_folder="static")` et `CORS(app)` : le serveur
// sera créé avec ses routes (lignes 611+ du Python).

/// `script_running`
pub static SCRIPT_RUNNING: AtomicBool = AtomicBool::new(false);
/// `script_thread`
pub static SCRIPT_THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

// ───────────────────────────── Variables globales ─────────────────────────────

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

pub const CLASSEMENTS: [&str; 4] = ["GT3", "LMP3", "LMP2", "Hyper"];
pub const ERROR_CODE: [&str; 4] = [
    "Plugins not connected",
    "Too many Govee requests",
    "Uknown flag",
    "Error during getting data",
];

/// `current_flag` / `previous_flag`
#[derive(Default)]
pub struct Drapeaux {
    pub current_flag: String,
    pub previous_flag: String,
}

pub const GRAVITY: f64 = 9.81;

// ───────────────────────────── Test ─────────────────────────────

/// Affiche ce qui a été lu, pour vérifier les valeurs face au script Python.
fn main() -> anyhow::Result<()> {
    let info = SimInfoAPI::new().context("ouverture de la mémoire partagée")?;
    let (msg, ok) = info.versionCheck();
    println!("{}", msg.trim());
    if !ok {
        anyhow::bail!("{}", ERROR_CODE[0]);
    }

    let d = Donnees::lire(&info);
    let si = d.scoring_info();
    let (session, phase) = (si.mSession, si.mGamePhase);
    println!(
        "Circuit : {} | session {session} | phase {phase} | {} voitures",
        cbytestring(&si.mTrackName),
        d.cars().len()
    );
    println!("Session démarrée : {}", d.e().mSessionStarted != 0);

    match (d.s(), d.t()) {
        (Some(s), Some(t)) => {
            let (place, flag) = (s.mPlace, s.mFlag);
            let (gear, rpm, fuel) = (t.mGear, t.mEngineRPM, t.mFuel);
            println!(
                "Joueur : {} ({}) | P{place} | drapeau {flag} | rapport {gear} | {rpm:.0} tr/min | {fuel:.1} L",
                cbytestring(&s.mDriverName),
                cbytestring(&s.mVehicleClass),
            );
        }
        _ => println!("Aucun joueur en piste"),
    }
    Ok(())
}
