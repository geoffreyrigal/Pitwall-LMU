//! Mémoire partagée propre à LMU (`LMU_Data`), décrite dans
//! `Le Mans Ultimate\Support\SharedMemoryInterface\SharedMemoryInterface.hpp`.
//!
//! On n'en lit que ce que la mémoire rF2 du plugin n'a pas : les réglages
//! électroniques de la voiture du joueur (TC, ABS, cartographie moteur,
//! migration de freinage, barres antiroulis), réglés au volant, et des infos
//! de course (delta au meilleur tour, tour invalidé, écarts en secondes,
//! limites de piste, temps restant).
//!
//! Plutôt que de recopier toutes les structures C++, on lit les octets aux
//! positions calculées depuis les fichiers d'en-tête (Windows x64, `long` =
//! 4 octets). Attention : les structures d'`InternalsPlugin.hpp` sont alignées
//! sur 4 octets (`#pragma pack(4)`), mais celles de `SharedMemoryInterface.hpp`
//! sont après le `#pragma pack(pop)`, donc alignées par défaut (8 octets) : il
//! y a 4 octets de bourrage avant `scoringStreamSize`. Vérifié en jeu : le nom
//! de la voiture n° 53 est bien en 228564. Contrôle : la taille d'une télémétrie
//! (1888 octets) est la même que celle vérifiée par les tests de `rf2.rs`.
//! Et avant d'utiliser une voiture, on vérifie que son `mID` et son nom sont
//! ceux du joueur dans la mémoire rF2 : si les positions étaient fausses, on
//! n'afficherait rien plutôt que des valeurs fausses. (Le `mID` seul ne suffit
//! pas : le joueur a souvent l'ID 0, comme un emplacement vide.)

use serde_json::{Value, json};

/// Nom de la mémoire créée par le jeu.
const NOM: &str = "LMU_Data";

/// Position de `SharedMemoryObjectOut::telemetry` (après generic, paths, scoring).
const TELEMETRIE: usize = 128_464;
/// Dans `SharedMemoryTelemetryData` : `activeVehicles`, `playerVehicleIdx`,
/// `playerHasVehicle`, puis `telemInfo[104]`.
// Non utilisés pour trouver le joueur (voir `voiture_joueur`) : seulement
// affichés par le diagnostic.
const NB_ACTIFS: usize = 0;
const INDEX_JOUEUR: usize = 1;
const JOUEUR_A_VOITURE: usize = 2;
const TELEM_INFO: usize = 4;
const NB_VOITURES_MAX: usize = 104;
/// `sizeof(TelemInfoV01)`
const TAILLE_TELEM: usize = 1888;
/// Taille de la partie télémétrie, et de toute la mémoire à ouvrir.
const TAILLE_PARTIE: usize = TELEM_INFO + NB_VOITURES_MAX * TAILLE_TELEM;
const TAILLE_TOTALE: usize = TELEMETRIE + TAILLE_PARTIE;

/// Positions dans `SharedMemoryObjectOut` du début de `scoring.scoringInfo`
/// (`ScoringInfoV01`) et des champs qu'on y lit.
mod seance {
    pub const SCORING_INFO: usize = 1632;
    pub const TEMPS_RESTANT: usize = SCORING_INFO + 340; // float mSessionTimeRemaining
    pub const LIMITES_PAR_PENALITE: usize = SCORING_INFO + 351; // uint8 mTrackLimitsStepsPerPenalty
    pub const LIMITES_PAR_POINT: usize = SCORING_INFO + 352; // uint8 mTrackLimitsStepsPerPoint
}

/// Positions dans `TelemInfoV01`.
mod champ {
    pub const ID: usize = 0; // long mID
    pub const NOM: usize = 32; // char mVehicleName[64]
    pub const TAILLE_NOM: usize = 64;
    pub const REGIME: usize = 356; // double mEngineRPM
    pub const CARBURANT: usize = 524; // double mFuel
    pub const DELTA_MEILLEUR: usize = 696; // double mDeltaBest
    pub const TOUR_INVALIDE: usize = 745; // bool mLapInvalidated
    pub const ABS_ACTIF: usize = 746; // bool mABSActive
    pub const TC_ACTIF: usize = 747; // bool mTCActive
    // Puis, un octet chacun, chaque réglage suivi de son maximum :
    // mTC, mTCMax, mTCSlip, mTCSlipMax, mTCCut, mTCCutMax, mABS, mABSMax,
    // mMotorMap, mMotorMapMax, mMigration, mMigrationMax,
    // mFrontAntiSway, mFrontAntiSwayMax, mRearAntiSway, mRearAntiSwayMax
    pub const TC: usize = 750;
    pub const TC_SLIP: usize = 752;
    pub const TC_CUT: usize = 754;
    pub const ABS: usize = 756;
    pub const MOTOR_MAP: usize = 758;
    pub const MIGRATION: usize = 760;
    pub const ANTIROULIS_AVANT: usize = 762;
    pub const ANTIROULIS_ARRIERE: usize = 764;
    pub const LIMITES_PISTE: usize = 767; // uint8 mTrackLimitsSteps
    // float mTimeGapCarAhead, mTimeGapCarBehind, mTimeGapPlaceAhead, mTimeGapPlaceBehind
    pub const ECART_VOITURE_DEVANT: usize = 780;
    pub const ECART_VOITURE_DERRIERE: usize = 784;
    pub const ECART_PLACE_DEVANT: usize = 788;
    pub const ECART_PLACE_DERRIERE: usize = 792;
    pub const MODELE: usize = 796; // char mVehicleModel[30]
    pub const TAILLE_MODELE: usize = 30;
    // Après mVehicleClass, mVehicleChampionship et mExpansion[20] :
    // TelemWheelV01 mWheel[4] (avant gauche, avant droit, arrière gauche, arrière droit)
    pub const ROUES: usize = 848;
    pub const TAILLE_ROUE: usize = 260; // sizeof(TelemWheelV01) : 4 × 260 = 1888 - 848
    pub const GOMME_ROUE: usize = 240; // unsigned char mCompoundIndex, dans TelemWheelV01
}

/// Un réglage et son maximum (max = 0 : la voiture n'a pas ce réglage).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reglage {
    pub valeur: u8,
    pub max: u8,
}

impl Reglage {
    fn json(self) -> Value {
        if self.max == 0 { Value::Null } else { json!([self.valeur, self.max]) }
    }
}

/// Réglages électroniques de la voiture du joueur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Electronique {
    pub tc: Reglage,
    pub tc_slip: Reglage,
    pub tc_cut: Reglage,
    pub abs: Reglage,
    pub motor_map: Reglage,
    pub migration: Reglage,
    pub antiroulis_avant: Reglage,
    pub antiroulis_arriere: Reglage,
    /// Le TC / l'ABS agit en ce moment
    pub tc_actif: bool,
    pub abs_actif: bool,
}

impl Electronique {
    /// Forme envoyée au site : chaque réglage vaut `[valeur, max]`, ou null
    /// si la voiture ne l'a pas.
    pub fn json(&self) -> Value {
        json!({
            "tc": self.tc.json(),
            "tcSlip": self.tc_slip.json(),
            "tcCut": self.tc_cut.json(),
            "abs": self.abs.json(),
            "motorMap": self.motor_map.json(),
            "brakeMigration": self.migration.json(),
            "frontAntiRoll": self.antiroulis_avant.json(),
            "rearAntiRoll": self.antiroulis_arriere.json(),
            "tcActive": self.tc_actif,
            "absActive": self.abs_actif,
        })
    }
}

/// Infos de course du joueur (mémoire LMU).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Course {
    /// Écart en direct avec le meilleur tour (s, négatif = plus rapide)
    pub delta_meilleur: f64,
    pub tour_invalide: bool,
    /// Écarts en secondes : voiture devant / derrière sur la piste, et
    /// place devant / derrière au classement
    pub ecart_voiture_devant: f32,
    pub ecart_voiture_derriere: f32,
    pub ecart_place_devant: f32,
    pub ecart_place_derriere: f32,
    /// Limites de piste : en « pas » (points × pas par point)
    pub limites_pas: u8,
    pub limites_pas_par_point: u8,
    pub limites_pas_par_penalite: u8,
    /// Temps restant de la séance (s)
    pub temps_restant: f32,
}

impl Course {
    pub fn json(&self) -> Value {
        // Arrondi ; null si la valeur n'a pas de sens (NaN, infini)
        let nombre = |x: f64, n: i32| {
            let p = 10f64.powi(n);
            if x.is_finite() { json!((x * p).round() / p) } else { Value::Null }
        };
        // Écart en secondes, toujours positif : le jeu donne ceux de devant en
        // négatif. 0 = pas de voiture.
        let ecart = |x: f32| if x != 0.0 { nombre(f64::from(x.abs()), 2) } else { Value::Null };
        let par_point = self.limites_pas_par_point;
        let points = |pas: u8| {
            if par_point > 0 { nombre(f64::from(pas) / f64::from(par_point), 1) } else { json!(pas) }
        };
        json!({
            "deltaBest": nombre(self.delta_meilleur, 3),
            "lapInvalidated": self.tour_invalide,
            "gapCarAhead": ecart(self.ecart_voiture_devant),
            "gapCarBehind": ecart(self.ecart_voiture_derriere),
            "gapPlaceAhead": ecart(self.ecart_place_devant),
            "gapPlaceBehind": ecart(self.ecart_place_derriere),
            // Points de limites de piste, et nombre de points qui vaut une pénalité
            "trackLimitPoints": points(self.limites_pas),
            "trackLimitPointsPerPenalty": if self.limites_pas_par_penalite > 0 {
                points(self.limites_pas_par_penalite)
            } else {
                Value::Null
            },
            "sessionTimeRemaining": if self.temps_restant >= 0.0 {
                nombre(f64::from(self.temps_restant), 0)
            } else {
                Value::Null
            },
        })
    }
}

/// Lecture d'un nombre à `pos` (petit-boutiste).
fn f32_a(octets: &[u8], pos: usize) -> f32 {
    f32::from_le_bytes(octets[pos..pos + 4].try_into().unwrap())
}

fn f64_a(octets: &[u8], pos: usize) -> f64 {
    f64::from_le_bytes(octets[pos..pos + 8].try_into().unwrap())
}

/// Infos de course : `t` = télémétrie du joueur, `scoring` = octets de la
/// mémoire de `seance::TEMPS_RESTANT` à `seance::LIMITES_PAR_POINT` compris.
fn course(t: &[u8], scoring: &[u8; TAILLE_SCORING]) -> Course {
    let s = |pos: usize| pos - seance::TEMPS_RESTANT;
    Course {
        delta_meilleur: f64_a(t, champ::DELTA_MEILLEUR),
        tour_invalide: t[champ::TOUR_INVALIDE] != 0,
        ecart_voiture_devant: f32_a(t, champ::ECART_VOITURE_DEVANT),
        ecart_voiture_derriere: f32_a(t, champ::ECART_VOITURE_DERRIERE),
        ecart_place_devant: f32_a(t, champ::ECART_PLACE_DEVANT),
        ecart_place_derriere: f32_a(t, champ::ECART_PLACE_DERRIERE),
        limites_pas: t[champ::LIMITES_PISTE],
        limites_pas_par_point: scoring[s(seance::LIMITES_PAR_POINT)],
        limites_pas_par_penalite: scoring[s(seance::LIMITES_PAR_PENALITE)],
        temps_restant: f32_a(scoring, s(seance::TEMPS_RESTANT)),
    }
}

/// Octets de `ScoringInfoV01` copiés : du temps restant aux limites de piste.
const TAILLE_SCORING: usize = seance::LIMITES_PAR_POINT + 1 - seance::TEMPS_RESTANT;

/// Tout ce qu'on lit pour le joueur dans la mémoire LMU.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LectureLmu {
    pub electronique: Electronique,
    pub course: Course,
}

/// Texte C : jusqu'au premier octet nul.
fn texte_c(octets: &[u8]) -> &[u8] {
    octets.split(|&o| o == 0).next().unwrap_or(&[])
}

/// Identité du joueur, lue dans la mémoire rF2 : `mID` et `mVehicleName`.
#[derive(Debug, Clone, Copy)]
pub struct Joueur<'a> {
    pub id: i32,
    pub nom_vehicule: &'a [u8],
}

/// Télémétrie (`TAILLE_TELEM` octets) de la voiture du joueur, dans une copie
/// de la partie télémétrie de `LMU_Data` (`TAILLE_PARTIE` octets).
///
/// On ne se fie ni à l'en-tête (`activeVehicles`, `playerVehicleIdx`,
/// `playerHasVehicle`) ni au `mID`, qui peut différer de celui de la mémoire
/// rF2. On cherche donc dans les 104 emplacements
/// la voiture qui porte le nom du véhicule du joueur (ex. "Oreca 07 Custom
/// Team 2024 #397", numéro compris) ; le `mID` ne sert qu'à départager deux
/// voitures du même nom.
fn voiture_joueur<'p>(partie: &'p [u8], joueur: Joueur) -> Option<&'p [u8]> {
    let nom = texte_c(joueur.nom_vehicule);
    if nom.is_empty() || partie.len() < TAILLE_PARTIE {
        return None;
    }
    let voiture = move |i: usize| {
        let debut = TELEM_INFO + i * TAILLE_TELEM;
        &partie[debut..debut + TAILLE_TELEM]
    };
    let id = |t: &[u8]| i32::from_le_bytes(t[champ::ID..champ::ID + 4].try_into().unwrap());

    let mut memes_noms = (0..NB_VOITURES_MAX)
        .map(voiture)
        .filter(|t| texte_c(&t[champ::NOM..champ::NOM + champ::TAILLE_NOM]) == nom);
    let premiere = memes_noms.next()?;
    let avec_bon_id = std::iter::once(premiere).chain(memes_noms).find(|t| id(*t) == joueur.id);
    Some(avec_bon_id.unwrap_or(premiere))
}

/// Lit les réglages de la voiture du joueur (utilisé par les tests ;
/// `MemoireLmu::lire` passe par `voiture_joueur` puis `reglages`).
#[cfg(test)]
fn extraire(partie: &[u8], joueur: Joueur) -> Option<Electronique> {
    Some(reglages(voiture_joueur(partie, joueur)?))
}

/// Réglages électroniques, dans la télémétrie `t` du joueur.
fn reglages(t: &[u8]) -> Electronique {
    let reglage = |pos: usize| Reglage { valeur: t[pos], max: t[pos + 1] };
    Electronique {
        tc: reglage(champ::TC),
        tc_slip: reglage(champ::TC_SLIP),
        tc_cut: reglage(champ::TC_CUT),
        abs: reglage(champ::ABS),
        motor_map: reglage(champ::MOTOR_MAP),
        migration: reglage(champ::MIGRATION),
        antiroulis_avant: reglage(champ::ANTIROULIS_AVANT),
        antiroulis_arriere: reglage(champ::ANTIROULIS_ARRIERE),
        tc_actif: t[champ::TC_ACTIF] != 0,
        abs_actif: t[champ::ABS_ACTIF] != 0,
    }
}

/// Ce que la mémoire de LMU dit de chaque voiture, en plus de la mémoire rF2.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoitureLmu {
    /// Modèle (`mVehicleModel`, ex. « Ferrari 296 GT3 »), vide si inconnu
    pub modele: String,
    /// Gomme de chaque roue (`mCompoundIndex` : index dans les gommes de la
    /// voiture), avant gauche, avant droit, arrière gauche, arrière droit
    pub gommes: [u8; 4],
}

/// Modèle et gommes de chaque voiture, par nom de voiture (`mVehicleName`,
/// le même que dans la mémoire rF2).
fn voitures(partie: &[u8]) -> std::collections::HashMap<String, VoitureLmu> {
    let mut voitures = std::collections::HashMap::new();
    if partie.len() < TAILLE_PARTIE {
        return voitures;
    }
    for i in 0..NB_VOITURES_MAX {
        let debut = TELEM_INFO + i * TAILLE_TELEM;
        let t = &partie[debut..debut + TAILLE_TELEM];
        let nom = texte_c(&t[champ::NOM..champ::NOM + champ::TAILLE_NOM]);
        if nom.is_empty() {
            continue;
        }
        let modele = texte_c(&t[champ::MODELE..champ::MODELE + champ::TAILLE_MODELE]);
        let gommes = std::array::from_fn(|r| t[champ::ROUES + r * champ::TAILLE_ROUE + champ::GOMME_ROUE]);
        voitures.insert(
            String::from_utf8_lossy(nom).into_owned(),
            VoitureLmu { modele: String::from_utf8_lossy(modele).trim().to_owned(), gommes },
        );
    }
    voitures
}

/// Vue en lecture seule sur `LMU_Data`.
pub struct MemoireLmu {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(windows)]
    view: *const u8,
    copie: Vec<u8>,
    scoring: [u8; TAILLE_SCORING],
}

// La vue est en lecture seule et n'est lue que par copie.
unsafe impl Send for MemoireLmu {}

impl MemoireLmu {
    /// Ouvre la mémoire créée par le jeu. Contrairement à la mémoire rF2, on ne
    /// la crée jamais : erreur si LMU ne tourne pas (ou est trop ancien).
    ///
    /// Le verrou de LMU (`LMU_SharedMemoryLockData`) n'est pas pris : il
    /// demande l'accès en écriture et bloquerait le jeu si on plantait en le
    /// tenant. On ne lit que des octets isolés, qui ne peuvent pas être lus à
    /// moitié écrits ; au pire on lit un réglage avec une image de retard.
    #[cfg(windows)]
    pub fn ouvrir() -> std::io::Result<Self> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{FILE_MAP_READ, MapViewOfFile, OpenFileMappingW};

        let nom: Vec<u16> = NOM.encode_utf16().chain(Some(0)).collect();
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ, 0, nom.as_ptr());
            if handle.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            // Échoue si la mémoire du jeu est plus petite que prévu (autre version).
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, TAILLE_TOTALE);
            if view.Value.is_null() {
                let err = std::io::Error::last_os_error();
                CloseHandle(handle);
                return Err(err);
            }
            Ok(Self {
                handle,
                view: view.Value as *const u8,
                copie: vec![0; TAILLE_PARTIE],
                scoring: [0; TAILLE_SCORING],
            })
        }
    }

    #[cfg(not(windows))]
    pub fn ouvrir() -> std::io::Result<Self> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            format!("{NOM}: LMU shared memory only exists on Windows"),
        ))
    }

    /// Réglages électroniques de la voiture du joueur.
    pub fn electronique(&mut self, joueur: Joueur) -> Option<Electronique> {
        self.lire(joueur).map(|l| l.electronique)
    }

    /// Réglages électroniques et infos de course du joueur, en une copie.
    pub fn lire(&mut self, joueur: Joueur) -> Option<LectureLmu> {
        self.copier();
        let t = voiture_joueur(&self.copie, joueur)?;
        Some(LectureLmu { electronique: reglages(t), course: course(t, &self.scoring) })
    }

    /// Modèle et gommes de chaque voiture, par nom de voiture (voir [`voitures`]).
    pub fn voitures(&mut self) -> std::collections::HashMap<String, VoitureLmu> {
        self.copier();
        voitures(&self.copie)
    }

    /// Diagnostic : où se trouve vraiment la voiture du joueur dans `LMU_Data`.
    /// Cherche son nom dans toute la mémoire et, pour chaque endroit trouvé,
    /// affiche ce qu'on lirait en le prenant pour le début d'une télémétrie
    /// (nom en +32) : régime, carburant, et les octets des réglages.
    pub fn diagnostic(&self, joueur: Joueur) -> String {
        use std::fmt::Write;
        let tout = self.copier_tout();
        let mut sortie = String::new();
        let partie = &tout[TELEMETRIE..];
        let _ = writeln!(
            sortie,
            "Telemetry header (expected at {TELEMETRIE}): active {} | player index {} | player has vehicle {}",
            partie[NB_ACTIFS], partie[INDEX_JOUEUR], partie[JOUEUR_A_VOITURE]
        );
        let nom = texte_c(joueur.nom_vehicule);
        if nom.is_empty() {
            return sortie + "Vehicle name empty in rF2 shared memory\n";
        }
        let f64_a = |pos: usize| {
            tout.get(pos..pos + 8).map(|o| f64::from_le_bytes(o.try_into().unwrap()))
        };
        let trouves: Vec<usize> = tout.windows(nom.len()).enumerate()
            .filter(|(_, w)| *w == nom).map(|(i, _)| i).collect();
        let _ = writeln!(sortie, "Name \"{}\" found {} times:", String::from_utf8_lossy(nom), trouves.len());
        for pos in trouves.iter().take(12) {
            let debut = pos.wrapping_sub(champ::NOM);
            let mut ligne = format!("  at {pos}");
            if debut >= TELEMETRIE + TELEM_INFO {
                let rel = debut - TELEMETRIE - TELEM_INFO;
                let _ = write!(ligne, " (telemetry #{:.2})", rel as f64 / TAILLE_TELEM as f64);
            }
            let _ = write!(
                ligne,
                " | rpm {:?} | fuel {:?}",
                f64_a(debut.wrapping_add(champ::REGIME)),
                f64_a(debut.wrapping_add(champ::CARBURANT)),
            );
            if let Some(reglages) = tout.get(debut.wrapping_add(744)..debut.wrapping_add(800)) {
                let _ = write!(ligne, "\n      bytes 744..800: {reglages:?}");
            }
            sortie.push_str(&ligne);
            sortie.push('\n');
        }
        sortie
    }

    /// Copie la partie télémétrie de la mémoire du jeu dans `copie`, et les
    /// quelques octets de la séance dans `scoring`.
    #[cfg(windows)]
    fn copier(&mut self) {
        // SAFETY : la vue fait `TAILLE_TOTALE` octets ; les deux zones copiées
        // sont dedans et font la taille de leur destination.
        unsafe {
            std::ptr::copy_nonoverlapping(
                self.view.add(TELEMETRIE),
                self.copie.as_mut_ptr(),
                TAILLE_PARTIE,
            );
            std::ptr::copy_nonoverlapping(
                self.view.add(seance::TEMPS_RESTANT),
                self.scoring.as_mut_ptr(),
                TAILLE_SCORING,
            );
        }
    }

    #[cfg(not(windows))]
    fn copier(&mut self) {}

    /// Copie de toute la mémoire (`TAILLE_TOTALE` octets), pour le diagnostic.
    #[cfg(windows)]
    fn copier_tout(&self) -> Vec<u8> {
        let mut tout = vec![0u8; TAILLE_TOTALE];
        // SAFETY : la vue fait `TAILLE_TOTALE` octets.
        unsafe { std::ptr::copy_nonoverlapping(self.view, tout.as_mut_ptr(), TAILLE_TOTALE) };
        tout
    }

    #[cfg(not(windows))]
    fn copier_tout(&self) -> Vec<u8> {
        vec![0u8; TAILLE_TOTALE]
    }
}

#[cfg(windows)]
impl Drop for MemoireLmu {
    fn drop(&mut self) {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
        unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.view as *mut _ });
            CloseHandle(self.handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles() {
        // Offsets calculés depuis SharedMemoryInterface.hpp
        assert_eq!(TAILLE_TOTALE, 324_820);
        // Constaté en jeu : nom de la voiture n° 53 (nom en +32 de sa télémétrie)
        assert_eq!(TELEMETRIE + TELEM_INFO + 53 * TAILLE_TELEM + champ::NOM, 228_564);
        assert_eq!(champ::ANTIROULIS_ARRIERE + 1, 765);
        // Juste avant mVehicleModel, vérifié en jeu en 796
        assert_eq!(champ::ECART_PLACE_DERRIERE + 4, 796);
        assert_eq!(TAILLE_SCORING, 13);
    }

    #[test]
    fn modele_et_gommes_par_voiture() {
        // Les roues finissent pile à la fin de la télémétrie
        assert_eq!(champ::ROUES + 4 * champ::TAILLE_ROUE, TAILLE_TELEM);
        let mut partie = vec![0u8; TAILLE_PARTIE];
        let t = TELEM_INFO + 3 * TAILLE_TELEM;
        partie[t + champ::NOM..t + champ::NOM + 9].copy_from_slice(b"Perso #12");
        partie[t + champ::MODELE..t + champ::MODELE + 11].copy_from_slice(b"Ferrari 296");
        for (r, g) in [0u8, 0, 1, 1].into_iter().enumerate() {
            partie[t + champ::ROUES + r * champ::TAILLE_ROUE + champ::GOMME_ROUE] = g;
        }
        let v = voitures(&partie);
        assert_eq!(v.len(), 1);
        assert_eq!(v["Perso #12"].modele, "Ferrari 296");
        assert_eq!(v["Perso #12"].gommes, [0, 0, 1, 1]);
    }

    #[test]
    fn infos_de_course() {
        let mut t = vec![0u8; TAILLE_TELEM];
        t[champ::DELTA_MEILLEUR..champ::DELTA_MEILLEUR + 8].copy_from_slice(&(-0.3456f64).to_le_bytes());
        t[champ::TOUR_INVALIDE] = 1;
        t[champ::ECART_VOITURE_DEVANT..champ::ECART_VOITURE_DEVANT + 4]
            .copy_from_slice(&1.234f32.to_le_bytes());
        // Devant : le jeu donne l'écart en négatif
        t[champ::ECART_PLACE_DEVANT..champ::ECART_PLACE_DEVANT + 4]
            .copy_from_slice(&(-0.876f32).to_le_bytes());
        t[champ::LIMITES_PISTE] = 6;
        let mut scoring = [0u8; TAILLE_SCORING];
        scoring[..4].copy_from_slice(&754.6f32.to_le_bytes());
        scoring[seance::LIMITES_PAR_PENALITE - seance::TEMPS_RESTANT] = 12;
        scoring[seance::LIMITES_PAR_POINT - seance::TEMPS_RESTANT] = 2;

        let j = course(&t, &scoring).json();
        assert_eq!(j["deltaBest"], json!(-0.346));
        assert_eq!(j["lapInvalidated"], json!(true));
        assert_eq!(j["gapCarAhead"], json!(1.23));
        assert_eq!(j["gapPlaceAhead"], json!(0.88));
        assert_eq!(j["gapCarBehind"], Value::Null); // 0 : pas de voiture
        assert_eq!(j["trackLimitPoints"], json!(3.0));
        assert_eq!(j["trackLimitPointsPerPenalty"], json!(6.0));
        assert_eq!(j["sessionTimeRemaining"], json!(755.0));
    }

    #[test]
    fn lecture_des_reglages() {
        let mut partie = vec![0u8; TAILLE_PARTIE];
        // En-tête faux, comme constaté en jeu : il doit être ignoré.
        partie[NB_ACTIFS] = 105;
        partie[INDEX_JOUEUR] = 109;
        partie[JOUEUR_A_VOITURE] = 0;
        // Le joueur est en 2.
        let debut = TELEM_INFO + 2 * TAILLE_TELEM;
        let t = &mut partie[debut..debut + TAILLE_TELEM];
        t[..4].copy_from_slice(&42i32.to_le_bytes());
        t[champ::NOM..champ::NOM + 5].copy_from_slice(b"Oreca");
        t[champ::TC] = 3;
        t[champ::TC + 1] = 11;
        t[champ::ABS] = 4;
        t[champ::ABS + 1] = 9;
        t[champ::TC_ACTIF] = 1;

        let mut nom = [0u8; 64];
        nom[..5].copy_from_slice(b"Oreca");
        let joueur = Joueur { id: 42, nom_vehicule: &nom };
        let e = extraire(&partie, joueur).unwrap();
        assert_eq!(e.tc, Reglage { valeur: 3, max: 11 });
        assert!(e.tc_actif && !e.abs_actif);
        let j = e.json();
        assert_eq!(j["abs"], json!([4, 9]));
        assert_eq!(j["motorMap"], Value::Null); // max = 0 : pas de réglage

        // L'ID de la mémoire rF2 peut différer : le nom suffit
        assert_eq!(extraire(&partie, Joueur { id: 0, ..joueur }), Some(e));
        // Autre nom, ou nom vide : rien (les emplacements vides ont un nom vide)
        assert!(extraire(&partie, Joueur { nom_vehicule: b"Porsche", ..joueur }).is_none());
        assert!(extraire(&partie, Joueur { nom_vehicule: &[0; 64], ..joueur }).is_none());

        // Deux voitures du même nom : celle qui a le bon ID
        let autre = TELEM_INFO + 5 * TAILLE_TELEM;
        partie[autre + champ::NOM..autre + champ::NOM + 5].copy_from_slice(b"Oreca");
        partie[autre..autre + 4].copy_from_slice(&7i32.to_le_bytes());
        partie[autre + champ::TC] = 9;
        partie[autre + champ::TC + 1] = 11;
        assert_eq!(extraire(&partie, Joueur { id: 7, ..joueur }).unwrap().tc.valeur, 9);
        assert_eq!(extraire(&partie, joueur).unwrap().tc.valeur, 3);
    }
}
