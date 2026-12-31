//! Construit les messages JSON envoyés au navigateur.
//!
//! Traduction de `info_to_update()` dans `LMU_Python/remote_lmu.py` : les clés
//! sont gardées à l'identique pour que `script.js` n'ait pas à changer.
//! Les données sont coupées en deux messages :
//! - `rapide` : télémétrie, envoyée à chaque lecture (20 Hz par défaut) ;
//! - `lent`   : classement, météo, infos de session, envoyé ~2 fois par seconde.
//!
//! Le navigateur fusionne les deux dans un seul objet.
//!
//! Attention : les structures rF2 sont `packed`, on ne peut pas prendre de
//! référence vers leurs champs `f64`. On lit donc toujours les champs par
//! valeur (copie dans une variable ou passage à une fonction).

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::chrono::{Chrono, gommes_roues, vie_pneus};
use crate::donnees::{CLASSEMENTS, Donnees, GRAVITY};
use crate::lmu::{LectureLmu, VoitureLmu};
use crate::rf2::{
    MAX_MAPPED_IDS, cbytestring, rF2ScoringInfo, rF2VehicleScoring, rF2VehicleTelemetry,
};

const PSI_PAR_KPA: f64 = 0.145_037_737_7;
const DISTANCE_ALERTE: f64 = 300.0;
const PRESSION_ATMO_PA: f64 = 101_325.0;

// ───────────────────────────── Petites fonctions ─────────────────────────────

/// `round(x, n)` de Python.
fn r(x: f64, n: i32) -> f64 {
    let p = 10f64.powi(n);
    (x * p).round() / p
}

/// Convertit n'importe quelle valeur lue en JSON (et force la copie d'un
/// champ `packed`).
fn v<T: Into<Value>>(x: T) -> Value {
    x.into()
}

fn vrai_faux(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

fn kelvin_to_celsius(k: f64) -> f64 {
    r(k - 273.15, 2)
}

/// Températures d'un pneu en °C (le jeu les donne en Kelvin) :
/// `{"surface": [int, centre, ext], "inner": [int, centre, ext], "carcass": x}`.
///
/// - `surface` : la gomme au contact de la piste, réagit en quelques secondes ;
/// - `inner`   : la couche intérieure de la gomme, plus stable ;
/// - `carcass` : la structure du pneu, la plus lente.
///
/// rF2 range les 3 zones de gauche à droite *de la voiture*. On les remet dans
/// l'ordre intérieur → extérieur : à gauche, l'extérieur est la zone de gauche ;
/// à droite, c'est la zone de droite. Roues : 0 AVG, 1 AVD, 2 ARG, 3 ARD.
fn temps_pneu(t: &rF2VehicleTelemetry, roue: usize) -> Value {
    let w = t.mWheels[roue];
    let (surface, couche, carcasse) =
        (w.mTemperature, w.mTireInnerLayerTemperature, w.mTireCarcassTemperature);
    let roue_gauche = roue % 2 == 0;
    let int_centre_ext = |zones: [f64; 3]| {
        let [gauche, centre, droite] = zones.map(kelvin_to_celsius);
        if roue_gauche { [droite, centre, gauche] } else { [gauche, centre, droite] }
    };
    json!({
        "surface": int_centre_ext(surface),
        "inner": int_centre_ext(couche),
        "carcass": kelvin_to_celsius(carcasse),
    })
}

fn get_speed(t: &rF2VehicleTelemetry) -> f64 {
    let vel = t.mLocalVel;
    let (x, y, z) = (vel.x, vel.y, vel.z);
    r((x * x + y * y + z * z).sqrt() * 3.6, 1)
}

/// `get_session()`
fn session(si: &rF2ScoringInfo) -> &'static str {
    let n = si.mSession;
    match n {
        1..=4 => "Practice",
        5..=8 => "Qualification",
        9 => "Warmup",
        10..=13 => "Race",
        _ => "N/A",
    }
}

/// Drapeau / état de la séance pour le joueur (`get_flag()` en Python).
///
/// Phases rF2 (`mGamePhase`) : 0 avant la séance, 1 tours de reconnaissance,
/// 2 grille, 3 tour de formation, 4 décompte des feux, 5 drapeau vert,
/// 6 neutralisation (FCY / safety car), 7 séance arrêtée, 8 séance terminée,
/// 9 pause. `mFinishStatus` : 1 arrivée, 2 abandon, 3 disqualifié.
/// `mFlag` : 0 vert, 6 bleu.
///
/// Le Python testait le vert avant la neutralisation (et prenait la phase 7
/// pour la FCY) : une FCY s'affichait "GREEN".
fn drapeau(si: &rF2ScoringInfo, s: &rF2VehicleScoring) -> Value {
    let (phase, fin, flag) = (si.mGamePhase, s.mFinishStatus, s.mFlag);
    let nom = match (phase, fin) {
        (0, _) => "Waiting...",
        (_, 3) => "DSQ",
        (_, 2) => "DNF",
        (_, 1) => "CHEQUERED",
        (1, _) => "RECON LAP",
        (2, _) => "GRID",
        (3, _) => "FORMATION",
        (4, _) => "COUNTDOWN",
        (6, _) => "FCY",
        (7, _) => "STOPPED",
        (8, _) => "SESSION OVER",
        (9, _) => "PAUSED",
        // Phase 5 (vert) : drapeau du joueur
        _ if flag == 6 => "BLUE",
        _ if flag == 0 => "GREEN",
        _ => return v(flag),
    };
    v(nom)
}

/// `is_superior_class()`
fn is_superior_class(ma_classe: &str, autre: &str) -> bool {
    let rang = |c: &str| CLASSEMENTS.iter().position(|&x| x == c);
    match (rang(ma_classe), rang(autre)) {
        (Some(moi), Some(lui)) => lui >= moi,
        _ => false,
    }
}

/// Rythme d'une voiture (s par tour) : son dernier tour s'il est représentatif
/// (moins de 10 % au-dessus du meilleur : pas un tour au stand ou avec un
/// incident), sinon son meilleur tour.
fn rythme(c: &rF2VehicleScoring) -> Option<f64> {
    let (dernier, meilleur) = (c.mLastLapTime, c.mBestLapTime);
    match (dernier > 0.0, meilleur > 0.0) {
        (true, true) if dernier <= meilleur * 1.10 => Some(dernier),
        (_, true) => Some(meilleur),
        (true, false) => Some(dernier),
        (false, false) => None,
    }
}

/// Temps (s) pour combler `distance` (m) entre une voiture au rythme `rapide`
/// et une au rythme `lent` (s par tour), sur un tour de `longueur` m.
/// `None` si la plus rapide ne se rapproche pas vraiment, ou si ça prendrait
/// plus de 10 minutes (estimation sans intérêt).
fn temps_rattrapage(distance: f64, longueur: f64, rapide: f64, lent: f64) -> Option<f64> {
    let vitesse = longueur / rapide - longueur / lent; // m/s gagnés
    let temps = distance / vitesse;
    (vitesse > 0.05 && temps.is_finite() && temps <= 600.0).then_some(temps)
}

/// `isCarBehind()` (`devant = false`) et `isCarInFront()` (`devant = true`).
/// Derrière : voitures d'une catégorie plus rapide. Devant : voitures d'une
/// catégorie plus lente. Renvoie
/// `[warn, nom, distance, catégorie, nombre, position dans sa catégorie,
/// temps estimé avant qu'elle nous rattrape (derrière) ou qu'on la rattrape (devant)]`.
fn voiture_proche(
    d: &Donnees,
    s: &rF2VehicleScoring,
    devant: bool,
    suivi: &mut Suivi,
) -> [Value; 7] {
    let rien = || {
        [
            "False".into(),
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
        ]
    };
    let longueur = d.scoring_info().mLapDist;
    if longueur <= 0.0 {
        return rien();
    }
    let ma_dist = s.mLapDist;
    let ma_classe = cbytestring(&s.mVehicleClass);

    let mut plus_proche: Option<(f64, &rF2VehicleScoring)> = None;
    let mut nombre = 0u32;
    for autre in d.cars() {
        if autre.mIsPlayer != 0 {
            continue;
        }
        let sa_classe = cbytestring(&autre.mVehicleClass);
        if sa_classe == ma_classe || is_superior_class(&ma_classe, &sa_classe) == devant {
            continue;
        }
        let sa_dist = autre.mLapDist;
        let ecart = if devant { sa_dist - ma_dist } else { ma_dist - sa_dist };
        let dist = ecart.rem_euclid(longueur);
        if dist > 0.0 && dist < DISTANCE_ALERTE {
            nombre += 1;
            if plus_proche.is_none_or(|(min, _)| dist < min) {
                plus_proche = Some((dist, autre));
            }
        }
    }

    let rapprochement = if devant { &mut suivi.rapprochement_devant } else { &mut suivi.rapprochement_derriere };
    let Some((dist, autre)) = plus_proche else {
        *rapprochement = None;
        return rien();
    };
    // Vitesse de rapprochement mesurée (m/s, lissée sur quelques secondes)
    let mesure = Rapprochement::mesurer(rapprochement, autre.mID, d.scoring_info().mCurrentET, dist);
    let classe = cbytestring(&autre.mVehicleClass);
    let place = autre.mPlace;
    // Position dans sa catégorie : 1 + voitures de sa classe classées devant
    let devant_elle = d
        .cars()
        .iter()
        .filter(|c| {
            let p = c.mPlace;
            p > 0 && p < place && cbytestring(&c.mVehicleClass) == classe
        })
        .count();
    let position = if place > 0 { v(devant_elle + 1) } else { Value::Null };
    // Estimation : d'après le rapprochement mesuré, sinon d'après les
    // rythmes au tour. Celle qui rattrape : nous si elle est devant,
    // elle si elle est derrière.
    let par_rythme = || match (rythme(s), rythme(autre)) {
        (Some(moi), Some(elle)) => {
            let (rapide, lent) = if devant { (moi, elle) } else { (elle, moi) };
            temps_rattrapage(dist, longueur, rapide, lent)
        }
        _ => None,
    };
    let rattrapage = match mesure {
        Some(vitesse) => (vitesse > 0.3 && dist / vitesse <= 600.0).then(|| dist / vitesse),
        None => par_rythme(),
    };
    [
        "True".into(),
        v(cbytestring(&autre.mVehicleName)),
        v(dist),
        v(classe),
        v(nombre),
        position,
        rattrapage.map_or(Value::Null, |t| v(r(t, 0))),
    ]
}

/// Temps de chaque secteur : `[s1, s2, s3, meilleur s1, meilleur s2, meilleur s3]`
/// (`sector_times()` en Python).
///
/// rF2 donne des temps *cumulés* : `mCurSector2` = S1 + S2, et le S3 n'existe
/// qu'une fois le tour bouclé (`mLastLapTime - mLastSector2`). Pour chaque
/// secteur on affiche le dernier temps connu : celui du tour en cours s'il est
/// passé, sinon celui du tour précédent. "-" si inconnu.
fn secteurs(s: &rF2VehicleScoring) -> [Value; 6] {
    let (cur1, cur2) = (s.mCurSector1, s.mCurSector2);
    let (last1, last2, last_lap) = (s.mLastSector1, s.mLastSector2, s.mLastLapTime);
    let (best1, best2, best_lap) = (s.mBestSector1, s.mBestSector2, s.mBestLapTime);

    // a - b si les deux temps cumulés sont connus
    let ecart = |a: f64, b: f64| if a > 0.0 && b > 0.0 { a - b } else { -1.0 };
    let ou_tiret = |x: f64| if x > 0.0 { v(r(x, 3)) } else { v("-") };

    let s1 = if cur1 > 0.0 { cur1 } else { last1 };
    let s2 = if cur2 > 0.0 { ecart(cur2, cur1) } else { ecart(last2, last1) };
    let s3 = ecart(last_lap, last2);
    [
        ou_tiret(s1),
        ou_tiret(s2),
        ou_tiret(s3),
        ou_tiret(best1),
        ou_tiret(ecart(best2, best1)),
        ou_tiret(ecart(best_lap, best2)),
    ]
}

/// `leaderboard()`
/// Clé de comparaison d'un nom de pilote : lettres et chiffres ASCII en
/// minuscules. "José María López" et sa version mal encodée par l'API
/// ("JosÃ© MarÃ\u{ad}a LÃ³pez") donnent toutes deux "josmaralpez".
pub fn cle_nom(nom: &str) -> String {
    nom.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Énergie virtuelle restante (0 à 1) de chaque pilote, par [`cle_nom`], d'après
/// `/rest/strategy/usage` : `{"Pilote": [{"lap", "ve", …}, …]}`, dernière entrée.
pub fn energies_virtuelles(usage: &Value) -> HashMap<String, f64> {
    usage
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(nom, tours)| {
            let ve = tours.as_array()?.last()?.get("ve")?.as_f64()?;
            Some((cle_nom(nom), ve))
        })
        .collect()
}

/// Classes sans énergie virtuelle (l'API renvoie alors 0 pour elles)
fn sans_energie_virtuelle(classe: &str) -> bool {
    let classe = classe.to_ascii_uppercase();
    classe.contains("LMP2") || classe.contains("LMP3")
}

/// `energies` : énergie virtuelle par pilote (voir [`energies_virtuelles`]).
/// `voitures_lmu` : modèle et gommes par nom de voiture (mémoire de LMU).
fn classement(
    d: &Donnees,
    energies: &HashMap<String, f64>,
    voitures_lmu: &HashMap<String, VoitureLmu>,
    chrono: &Chrono,
) -> Value {
    // Télémétrie rF2 de chaque voiture (gommes avant/arrière), par mID
    let nb = usize::try_from(d.tele.mNumVehicles).unwrap_or(0).min(d.tele.mVehicles.len());
    let telemetries: HashMap<i32, &rF2VehicleTelemetry> =
        d.tele.mVehicles[..nb].iter().map(|t| (t.mID, t)).collect();
    struct Ligne {
        id: i32,
        name: String,
        place: u8,
        category: String,
        vehicle: String,
        laps: i16,
        behind: f64,
        laps_behind: i32,
        last_lap: f64,
        best_lap: f64,
    }
    // Temps au tour : -1 (ou 0) tant qu'il n'y en a pas
    let temps = |t: f64| if t > 0.0 { v(r(t, 3)) } else { Value::Null };
    // Écarts au joueur : seulement en course (en essais et en qualif, les tours
    // de chacun ne se correspondent pas)
    let course = session(d.scoring_info()) == "Race";
    let joueur = d.cars().iter().find(|c| c.mIsPlayer != 0).filter(|_| course);
    // Écart provisoire tant qu'aucun tour n'est bouclé : différence des écarts
    // au leader donnés par le jeu, si on est dans le même tour que la voiture
    let provisoire = |c_tours: i32, c_ecart: f64| {
        let j = joueur?;
        let (j_tours, j_ecart) = (j.mLapsBehindLeader, j.mTimeBehindLeader);
        (c_tours == j_tours).then(|| c_ecart - j_ecart)
    };
    let joueur_id = joueur.map(|c| c.mID);

    let mut lignes: Vec<Ligne> = d
        .cars()
        .iter()
        .map(|c| Ligne {
            id: c.mID,
            name: cbytestring(&c.mDriverName),
            place: c.mPlace,
            category: cbytestring(&c.mVehicleClass),
            vehicle: cbytestring(&c.mVehicleName),
            laps: c.mTotalLaps,
            behind: c.mTimeBehindLeader,
            laps_behind: c.mLapsBehindLeader,
            last_lap: c.mLastLapTime,
            best_lap: c.mBestLapTime,
        })
        .filter(|l| !l.name.is_empty() && l.place > 0)
        .collect();
    lignes.sort_by_key(|l| l.place);

    let mut precedent: Option<f64> = None;
    let tableau = lignes
        .into_iter()
        .map(|l| {
            let interval = match precedent {
                Some(p) if l.behind - p >= 0.0 => format!("{:.1}s", l.behind - p),
                _ => "-".to_owned(),
            };
            precedent = Some(l.behind);
            let energie = if sans_energie_virtuelle(&l.category) {
                None
            } else {
                energies.get(&cle_nom(&l.name)).map(|&x| r(x * 100.0, 0))
            };
            // Écart au joueur au passage sur la ligne, et son évolution
            let ecart = joueur_id.and_then(|j| chrono.ecart(l.id, j));
            let ecart_actuel = match &ecart {
                Some(e) => Some(e.actuel),
                None if Some(l.id) != joueur_id => provisoire(l.laps_behind, l.behind),
                None => None,
            };
            json!({
                "name": l.name,
                "place": l.place,
                "category": l.category,
                // Modèle (ex. « Ferrari 296 GT3 »), le même quelle que soit la
                // livrée ; null si la mémoire de LMU n'est pas lue
                "model": voitures_lmu.get(&l.vehicle).map(|v| v.modele.as_str()).filter(|m| !m.is_empty()),
                // Gomme de chaque roue : [AVG, AVD, ARG, ARD], null si inconnue
                "tyres": telemetries.get(&l.id).map(|t| {
                    gommes_roues(t, voitures_lmu.get(&l.vehicle).map(|v| v.gommes))
                }),
                // Vie restante en % de chaque pneu (100 = neuf), null si le jeu
                // ne la donne pas
                "tyreLife": telemetries.get(&l.id).and_then(|t| vie_pneus(t)),
                "vehicle": l.vehicle,
                "laps": l.laps,
                "behind": format!("{:.1}s", l.behind),
                "interval": interval,
                "virtualEnergy": energie, // % restant, null si inconnu
                "lastLap": temps(l.last_lap),
                "bestLap": temps(l.best_lap),
                // s : positif = derrière le joueur ; tendance : positif = le joueur gagne
                "gapToPlayer": ecart_actuel.map(|g| r(g, 3)),
                "gapTrend": ecart.as_ref().and_then(|e| e.tendance).map(|t| r(t, 3)),
                "gapHistory": ecart.map(|e| e.historique.into_iter().map(|g| r(g, 3)).collect::<Vec<_>>()),
            })
        })
        .collect();
    Value::Array(tableau)
}

/// `get_wind_data()` : `[vitesse km/h, angle °, direction]`
fn vent(si: &rF2ScoringInfo) -> (f64, f64, &'static str) {
    const ROSE: [&str; 16] = [
        "N", "NNE", "NE", "ENE", "E", "ESE", "SE", "SSE", "S", "SSW", "SW", "WSW", "W", "WNW",
        "NW", "NNW",
    ];
    let w = si.mWind;
    let (x, z) = (w.x, w.z);
    let vitesse = r((x * x + z * z).sqrt() * 3.6, 1);
    let degres = (x.atan2(z).to_degrees() + 360.0) % 360.0;
    let secteur = ((degres + 11.25) / 22.5) as usize % 16;
    (vitesse, degres, ROSE[secteur])
}

// ───────────────────────────── Suivi entre lectures ─────────────────────────────

/// Valeurs gardées d'une lecture à l'autre : consommation par tour.
/// (`fuel_info()` en Python repartait de zéro à chaque appel et renvoyait
/// toujours "Unknown".)
/// Rapprochement mesuré d'une voiture signalée (devant ou derrière) : écart
/// d'une lecture du classement à l'autre (le jeu le met à jour ~5 fois par s).
#[derive(Default)]
struct Rapprochement {
    /// Voiture suivie (`mID`), heure de séance et distance à la dernière mesure
    id: i32,
    instant: f64,
    distance: f64,
    /// Vitesse lissée (m/s, positive = l'écart diminue) et durée de mesure
    vitesse: f64,
    duree: f64,
}

impl Rapprochement {
    /// Ajoute une mesure ; renvoie la vitesse de rapprochement une fois mesurée
    /// pendant au moins 1,5 s sur la même voiture.
    fn mesurer(this: &mut Option<Self>, id: i32, instant: f64, distance: f64) -> Option<f64> {
        const LISSAGE: f64 = 3.0; // s
        match this {
            Some(r) if r.id == id && instant > r.instant && instant - r.instant < 2.0 => {
                let dt = instant - r.instant;
                let vitesse = (r.distance - distance) / dt;
                let a = 1.0 - (-dt / LISSAGE).exp();
                r.vitesse = if r.duree == 0.0 { vitesse } else { r.vitesse + a * (vitesse - r.vitesse) };
                r.duree += dt;
                r.instant = instant;
                r.distance = distance;
            }
            // Même instant (classement pas encore mis à jour) : rien de neuf
            Some(r) if r.id == id && instant == r.instant => {}
            // Autre voiture, ou trou dans les mesures : on recommence
            _ => {
                *this = Some(Self { id, instant, distance, ..Self::default() });
            }
        }
        this.as_ref().filter(|r| r.duree >= 1.5).map(|r| r.vitesse)
    }
}

#[derive(Default)]
pub struct Suivi {
    rapprochement_devant: Option<Rapprochement>,
    rapprochement_derriere: Option<Rapprochement>,
    tour: Option<i32>,
    fuel_debut_tour: f64,
    /// Le tour en cours a-t-il été pris depuis la ligne ? (le premier tour
    /// observé est partiel, on l'ignore)
    tour_complet: bool,
    conso: Vec<f64>,
}

impl Suivi {
    fn maj_carburant(&mut self, tour: i32, fuel: f64) {
        match self.tour {
            Some(prec) if tour == prec => return,
            Some(prec) if tour > prec => {
                let utilise = self.fuel_debut_tour - fuel;
                // `utilise <= 0` : ravitaillement pendant le tour, on ignore.
                if self.tour_complet && utilise > 0.0 {
                    self.conso.push(utilise);
                }
                self.tour_complet = true;
            }
            // Premier passage, ou compteur de tours revenu en arrière
            // (nouvelle session) : on repart de zéro.
            _ => {
                self.conso.clear();
                self.tour_complet = false;
            }
        }
        self.tour = Some(tour);
        self.fuel_debut_tour = fuel;
    }

    /// `[dernier tour, moyenne, tours restants estimés]`
    fn carburant(&self, fuel: f64) -> [Value; 3] {
        let Some(&dernier) = self.conso.last() else {
            return ["Unknown".into(), "Unknown".into(), "Unknown".into()];
        };
        let moyenne = self.conso.iter().sum::<f64>() / self.conso.len() as f64;
        [
            v(format!("{dernier:.2}L")),
            v(format!("{moyenne:.2}L")),
            v(format!("{:.2}", r(fuel, 1) / moyenne)),
        ]
    }
}

// ───────────────────────────── Prévisions météo ─────────────────────────────

/// Points de prévision de LMU, en fraction de la durée de la séance.
const NOEUDS_METEO: [(&str, f64); 5] = [
    ("START", 0.0),
    ("NODE_25", 0.25),
    ("NODE_50", 0.5),
    ("NODE_75", 0.75),
    ("FINISH", 1.0),
];

/// Séances présentes dans la réponse de l'API, dans l'ordre du week-end.
const SEANCES_METEO: [&str; 3] = ["PRACTICE", "QUALIFY", "RACE"];

/// Répare un texte UTF-8 qui a été lu comme du Latin-1 ("DÃ©gagÃ©" → "Dégagé").
/// Un texte correct est renvoyé tel quel.
fn reparer_texte(texte: &str) -> String {
    if texte.chars().all(|c| u32::from(c) < 256) {
        let octets: Vec<u8> = texte.chars().map(|c| c as u8).collect();
        if let Ok(repare) = String::from_utf8(octets) {
            return repare;
        }
    }
    texte.to_owned()
}

/// `noeud[cle].currentValue`
fn valeur_meteo(noeud: &Value, cle: &str) -> Option<f64> {
    noeud.get(cle)?.get("currentValue")?.as_f64()
}

/// `noeud[cle].stringValue`, texte traduit par le jeu (ex. "Nuageux")
fn texte_meteo(noeud: &Value, cle: &str) -> Value {
    noeud
        .get(cle)
        .and_then(|c| c.get("stringValue"))
        .and_then(Value::as_str)
        .map_or(Value::Null, |t| v(reparer_texte(t)))
}

/// Toutes les infos d'un point de prévision, sous la forme envoyée au site.
/// `valeur(cle)` donne la valeur numérique d'un champ (lue ou interpolée),
/// `noeud` le point d'où viennent les textes (ciel, direction du vent).
fn point_meteo(valeur: impl Fn(&str) -> Option<f64>, noeud: &Value) -> Value {
    json!({
        "sky": texte_meteo(noeud, "WNV_SKY"),
        "skyIndex": valeur_meteo(noeud, "WNV_SKY"),
        "temperature": valeur("WNV_TEMPERATURE").map(|x| r(x, 1)),
        "rainChance": valeur("WNV_RAIN_CHANCE").map(|x| r(x, 0)),
        "humidity": valeur("WNV_HUMIDITY").map(|x| r(x, 0)),
        // LMU donne la vitesse du vent en m/s
        "windSpeed": valeur("WNV_WINDSPEED").map(|x| r(x * 3.6, 1)),
        "windDirection": texte_meteo(noeud, "WNV_WINDDIRECTION"),
        // 0 = nord, puis 8 directions dans le sens des aiguilles d'une montre
        "windDirectionIndex": valeur_meteo(noeud, "WNV_WINDDIRECTION"),
    })
}

/// Les 5 points d'une séance, chacun avec sa position (`fraction` de la séance).
fn points_seance(seance: &Value) -> Vec<Value> {
    NOEUDS_METEO
        .iter()
        .map(|&(cle, fraction)| {
            let noeud = &seance[cle];
            let mut point = point_meteo(|c| valeur_meteo(noeud, c), noeud);
            point["fraction"] = v(fraction);
            point
        })
        .collect()
}

/// Prévisions de toutes les séances : `{"PRACTICE": [5 points], "QUALIFY": …, "RACE": …}`.
fn toutes_les_seances(meteo: &Value) -> Value {
    let seances = SEANCES_METEO
        .iter()
        .filter_map(|&cle| Some((cle.to_owned(), Value::Array(points_seance(meteo.get(cle)?)))))
        .collect();
    Value::Object(seances)
}

/// Prévisions de la séance en cours, à partir de la réponse de l'API de LMU
/// (`/rest/sessions/weather`) :
/// `{"session", "duration", "elapsed", "now": point interpolé, "points": [5 points]}`.
/// Chaque point porte son heure dans la séance (`at`, en s) et `past` s'il est passé.
///
/// LMU donne 5 points par séance (début, 25 %, 50 %, 75 %, fin). Pour "now", on
/// interpole entre les deux points voisins ; le ciel et la direction du vent
/// viennent du point le plus proche.
/// Erreur (avec la raison, affichée sur le site) si la séance n'a pas de
/// prévisions ou pas de durée connue (course aux tours, warmup…).
fn previsions(meteo: &Value, session: &str, ecoule: f64, duree: f64) -> Result<Value, String> {
    let cle = match session {
        "Practice" => "PRACTICE",
        "Qualification" => "QUALIFY",
        "Race" => "RACE",
        _ => return Err(format!("no forecast for session type \"{session}\"")),
    };
    let Some(seance) = meteo.get(cle) else {
        return Err(format!("no \"{cle}\" entry in the LMU weather API response"));
    };
    if !(duree > 0.0 && duree < 48.0 * 3600.0) {
        return Err(format!(
            "unknown session duration (elapsed {ecoule:.0} s, end {duree:.0} s)"
        ));
    }

    // Maintenant : interpolation entre les deux points voisins
    let fraction = (ecoule / duree).clamp(0.0, 1.0);
    let i = ((fraction / 0.25) as usize).min(3);
    let (avant, apres) = (&seance[NOEUDS_METEO[i].0], &seance[NOEUDS_METEO[i + 1].0]);
    let t = (fraction - NOEUDS_METEO[i].1) / 0.25;
    let interpoler = |c: &str| match (valeur_meteo(avant, c), valeur_meteo(apres, c)) {
        (Some(a), Some(b)) => Some(a + (b - a) * t),
        _ => None,
    };
    let maintenant = point_meteo(interpoler, if t < 0.5 { avant } else { apres });

    let points: Vec<Value> = points_seance(seance)
        .into_iter()
        .zip(NOEUDS_METEO)
        .map(|(mut point, (_, f))| {
            point["at"] = v(r(f * duree, 0));
            point["past"] = v(f * duree < ecoule);
            point
        })
        .collect();

    Ok(json!({
        "session": cle,
        "duration": duree,
        "elapsed": r(ecoule, 0),
        "now": maintenant,
        "points": points,
    }))
}

// ───────────────────────────── Messages ─────────────────────────────

/// Message envoyé quand le jeu ou le plugin ne répond pas.
pub fn hors_ligne(jeu_lance: bool, plugin: bool) -> Value {
    json!({
        "RF2_running": vrai_faux(jeu_lance),
        "pluginInjected": vrai_faux(plugin),
        // Une voiture du joueur est en piste (sinon pas de télémétrie)
        "inCar": false,
    })
}

/// Données qui bougent vite : envoyées à chaque lecture.
/// Dégâts autres que la carrosserie : roues arrachées ou crevées, pièces
/// détachées, surchauffe, dernier choc et cumul des chocs.
///
/// Les chocs sont en unités du jeu (non documentées) : utiles pour comparer
/// entre eux, pas en valeur absolue. Le cumul vient du suivi du plugin rF2
/// (`mTrackedDamages`, indexé par `mID`), remis à zéro avec la voiture.
fn degats_detail(d: &Donnees, t: &rF2VehicleTelemetry) -> Value {
    let w = t.mWheels;
    let roues: Vec<Value> = w
        .iter()
        .map(|roue| {
            let (arrachee, crevee) = (roue.mDetached, roue.mFlat);
            json!({"detached": arrachee != 0, "flat": crevee != 0})
        })
        .collect();

    let (instant, choc_et, choc) = (t.mElapsedTime, t.mLastImpactET, t.mLastImpactMagnitude);
    let dernier_choc = if choc_et > 0.0 && choc > 0.0 {
        json!({"magnitude": r(choc, 0), "ago": r((instant - choc_et).max(0.0), 0)})
    } else {
        Value::Null
    };

    let suivi = usize::try_from(t.mID)
        .ok()
        .and_then(|id| d.e().mTrackedDamages.get(id % MAX_MAPPED_IDS).copied());
    let (choc_max, cumul) = suivi.map_or((0.0, 0.0), |s| {
        (s.mMaxImpactMagnitude, s.mAccumulatedImpactMagnitude)
    });

    json!({
        "detachedParts": t.mDetached != 0,
        "overheating": t.mOverheating != 0,
        "wheels": roues, // FL, FR, RL, RR
        "lastImpact": dernier_choc,
        "maxImpact": r(choc_max, 0),
        "totalImpact": r(cumul, 0),
    })
}

/// État de la voiture d'après l'API locale de LMU :
/// `condition` = `/rest/garage/getVehicleCondition`,
/// `stand` = `/rest/garage/UIScreen/RepairAndRefuel`.
/// Tout est en % ; `null` pour ce que l'API ne donne pas. `None` si aucune
/// des deux réponses n'est disponible.
///
/// - `suspension`, `aero`, `vehicle` : dégâts (0 = intact)
/// - `brakes`, `tires` : état restant (100 = neuf), FL FR RL RR
/// - `virtualEnergy` : énergie virtuelle restante (null si la voiture n'en a pas)
/// - `pitStopTime` (s), `placeInClass`, `gapToClassLeader` (s), `lapsToClassLeader`
/// - `timeOfDay` : heure en piste, en secondes depuis minuit
pub fn garage(condition: Option<&Value>, stand: Option<&Value>) -> Option<Value> {
    if condition.is_none() && stand.is_none() {
        return None;
    }
    fn lire<'a>(source: Option<&'a Value>, chemin: &str) -> Option<&'a Value> {
        source.and_then(|x| x.pointer(chemin))
    }
    // Le premier chemin qui existe
    fn premier<'a>(chemins: &[(Option<&'a Value>, &str)]) -> Option<&'a Value> {
        chemins.iter().find_map(|&(source, chemin)| lire(source, chemin))
    }
    let nombre = |source: Option<&Value>, chemin: &str| lire(source, chemin).and_then(Value::as_f64);
    let pourcent = |x: Option<f64>| x.map_or(Value::Null, |x| v(r(x * 100.0, 1)));
    // Tableau de 4 valeurs (une par roue) en %
    let roues = |x: Option<&Value>| {
        x.and_then(Value::as_array)
            .filter(|a| a.len() == 4)
            .map_or(Value::Null, |a| Value::Array(a.iter().map(|x| pourcent(x.as_f64())).collect()))
    };

    let energie = match (
        nombre(stand, "/fuelInfo/currentVirtualEnergy"),
        nombre(stand, "/fuelInfo/maxVirtualEnergy"),
    ) {
        (Some(actuelle), Some(max)) if max > 0.0 => v(r(actuelle / max * 100.0, 1)),
        _ => Value::Null,
    };
    let entier = |chemin: &str| lire(stand, chemin).and_then(Value::as_i64).map_or(Value::Null, v);
    let arrondi = |chemin: &str, n: i32| nombre(stand, chemin).map_or(Value::Null, |x| v(r(x, n)));

    Some(json!({
        "suspension": roues(premier(&[
            (condition, "/suspensionDamage"),
            (stand, "/wearables/suspension"),
        ])),
        "brakes": roues(lire(condition, "/brakeCondition")),
        "tires": roues(premier(&[(condition, "/tireCondition"), (stand, "/wearables/tires")])),
        "vehicle": pourcent(nombre(condition, "/vehicleDamage")),
        "aero": pourcent(nombre(stand, "/wearables/body/aero")),
        "virtualEnergy": energie,
        "pitStopTime": arrondi("/pitStopLength/timeInSeconds", 1),
        "placeInClass": entier("/racePosition/placeInClass"),
        "gapToClassLeader": arrondi("/racePosition/gapToFirstInClassTime", 1),
        "lapsToClassLeader": entier("/racePosition/gapToFirstInClassLaps"),
        "timeOfDay": arrondi("/sessionTime/timeOfDay", 0),
    }))
}

/// Position de toutes les voitures, pour la carte du circuit :
/// `[[x, z, place, classe, joueur (0/1), au stand (0/1)], …]` (mètres, vue de
/// dessus : x et z du monde, y étant la hauteur).
///
/// La position vient de la télémétrie (mise à jour en continu) quand on y
/// trouve la voiture par son `mID`, sinon du classement (5 fois par seconde).
fn carte(d: &Donnees) -> Value {
    let nb_tele = usize::try_from(d.tele.mNumVehicles).unwrap_or(0).min(d.tele.mVehicles.len());
    let positions: HashMap<i32, (f64, f64)> = d.tele.mVehicles[..nb_tele]
        .iter()
        .map(|t| {
            let (id, pos) = (t.mID, t.mPos);
            (id, (pos.x, pos.z))
        })
        .collect();
    let voitures = d
        .cars()
        .iter()
        .filter(|c| c.mPlace > 0)
        .map(|c| {
            let (id, pos) = (c.mID, c.mPos);
            let (x, z) = positions.get(&id).copied().unwrap_or((pos.x, pos.z));
            json!([
                r(x, 1),
                r(z, 1),
                c.mPlace,
                cbytestring(&c.mVehicleClass),
                u8::from(c.mIsPlayer != 0),
                u8::from(c.mInPits != 0),
            ])
        })
        .collect();
    Value::Array(voitures)
}

/// Écart (m) au-delà duquel deux points successifs de la voie des stands
/// appartiennent à deux morceaux différents (entrée, sortie…).
const SAUT_TRACE: f64 = 20.0;

/// Réponse de `/rest/watch/trackmap` (`[{type, x, y, z}, …]`) réduite à ce que
/// dessine la carte : `{"track": [[x, z], …], "pit": [[[x, z], …], …]}`.
///
/// `type` 0 : la piste (boucle fermée) ; 1 : la voie des stands, en plusieurs
/// morceaux ; les autres (places sur la grille, stands) sont ignorés.
/// `None` si la réponse ne contient pas la piste.
pub fn trace_circuit(reponse: &Value) -> Option<Value> {
    let points = reponse.as_array()?;
    let mut piste = Vec::new();
    let mut stands: Vec<Vec<Value>> = Vec::new();
    let mut dernier_stand: Option<(f64, f64)> = None;
    for p in points {
        let (Some(genre), Some(x), Some(z)) = (
            p.get("type").and_then(Value::as_i64),
            p.get("x").and_then(Value::as_f64),
            p.get("z").and_then(Value::as_f64),
        ) else {
            continue;
        };
        let point = json!([r(x, 1), r(z, 1)]);
        match genre {
            0 => piste.push(point),
            1 => {
                let saut = dernier_stand.is_none_or(|(px, pz)| (x - px).hypot(z - pz) > SAUT_TRACE);
                if saut {
                    stands.push(Vec::new());
                }
                if let Some(morceau) = stands.last_mut() {
                    morceau.push(point);
                }
                dernier_stand = Some((x, z));
            }
            _ => {}
        }
    }
    (piste.len() >= 3).then(|| json!({ "track": piste, "pit": stands }))
}

/// Nombre maximal d'incidents envoyés au site (les plus récents).
const MAX_INCIDENTS: usize = 200;

/// Réponse de `/rest/watch/getIncidentsList/`, réduite aux `MAX_INCIDENTS`
/// derniers éléments si c'est une liste (format pas encore connu : le reste
/// est transmis tel quel).
pub fn derniers_incidents(reponse: Value) -> Value {
    match reponse {
        Value::Array(mut liste) if liste.len() > MAX_INCIDENTS => {
            liste.drain(..liste.len() - MAX_INCIDENTS);
            Value::Array(liste)
        }
        autre => autre,
    }
}

/// `lmu` : réglages TC/ABS… et infos de course du joueur, lus dans la mémoire
/// LMU (`None` si elle n'est pas disponible).
pub fn rapide(
    d: &Donnees,
    jeu_lance: bool,
    plugin: bool,
    suivi: &mut Suivi,
    lmu: Option<&LectureLmu>,
) -> Value {
    let si = d.scoring_info();
    let (Some(s), Some(t), true) = (d.s(), d.t(), jeu_lance && plugin) else {
        let mut msg = hors_ligne(jeu_lance, plugin);
        if jeu_lance && plugin {
            // Jeu lancé mais pas de voiture en piste (menus, garage…)
            msg["currentFlag"] = v("NOTHING");
        }
        return msg;
    };

    let tour = t.mLapNumber;
    let fuel = t.mFuel;
    suivi.maj_carburant(tour, fuel);
    let carburant = suivi.carburant(fuel);

    let sect = secteurs(s);
    let devant = voiture_proche(d, s, true, suivi);
    let derriere = voiture_proche(d, s, false, suivi);
    let degats = t.mDentSeverity;
    let w = t.mWheels;
    let degats_mecaniques = degats_detail(d, t);
    let penalites = s.mNumPenalties;
    let accel = t.mLocalAccel;
    let physique = d.e().mPhysics;

    let (best, last) = (s.mBestLapTime, s.mLastLapTime);
    let chrono = |x: f64| if tour > 1 { v(r(x, 3)) } else { v("-") };

    let on_off = |x: u8| if x == 1 { "On" } else { "Off" };
    let crevaison = |x: u8| if x == 0 { "Ok" } else { "Puncture !" };
    let allumage = match t.mIgnitionStarter {
        0 => "Off",
        1 => "Ign Only",
        _ => "Ign + Str",
    };
    // Python renvoie bien "false" en minuscules ici.
    let limiteur_dispo = if t.mSpeedLimiterAvailable == 1 { "True" } else { "false" };

    json!({
        // Session
        "RF2_running": "True",
        "pluginInjected": "True",
        "inCar": true,
        "lap": tour,
        "position": v(s.mPlace),
        "currentFlag": drapeau(si, s),
        // Chronos
        "best_lap": chrono(best),
        "last_lap": chrono(last),
        "delta_last_lap": chrono(last - best),
        "sector1": sect[0],
        "sector2": sect[1],
        "sector3": sect[2],
        "best_sector1": sect[3],
        "best_sector2": sect[4],
        "best_sector3": sect[5],
        // Voiture devant
        "warn_infront": devant[0],
        "veih_clother_infront": devant[1],
        "max_dist_infront": devant[2],
        "cat_clother_infront": devant[3],
        "nbr_veih_infront": devant[4],
        "class_pos_infront": devant[5],
        "catch_infront": devant[6], // s avant de la rattraper, null si inconnu
        // Voiture derrière
        "warn_behind": derriere[0],
        "veih_clother_behind": derriere[1],
        "max_dist_behind": derriere[2],
        "cat_clother_behind": derriere[3],
        "nbr_veih_behind": derriere[4],
        "class_pos_behind": derriere[5],
        "catch_behind": derriere[6], // s avant qu'elle nous rattrape, null si inconnu
        // Dégâts
        "F": degats[0],
        "FL": degats[1],
        "CL": degats[2],
        "BL": degats[3],
        "R": degats[4],
        "BR": degats[5],
        "CR": degats[6],
        "FR": degats[7],
        "damage": degats_mecaniques,
        // Voiture
        "speed": get_speed(t),
        "rpm": r(t.mEngineRPM, 0),
        "gear": v(t.mGear),
        "fuel": r(fuel, 1),
        "headlights": on_off(t.mHeadlights),
        "isOverheating": vrai_faux(t.mOverheating != 0),
        "speedLimiterAvailable": limiteur_dispo,
        "speedLimiter": on_off(t.mSpeedLimiter),
        "rearBreakBias": r(t.mRearBrakeBias * 100.0, 2),
        "fuelUsedLastLap": carburant[0],
        "fuelUsedAverage": carburant[1],
        "fuelEstimation": carburant[2],
        "oilTemp": r(t.mEngineOilTemp, 1),
        "waterTemp": r(t.mEngineWaterTemp, 1),
        // Le jeu donne la pression absolue en Pa (101325 = pression atmosphérique) :
        // on envoie la suralimentation en bar, 0 quand le turbo ne souffle pas.
        "turboPressure": r((t.mTurboBoostPressure - PRESSION_ATMO_PA) / 100_000.0, 2),
        "ignitionStatus": allumage,
        // Aides du jeu (options), à ne pas confondre avec les réglages du volant
        "tc": physique.mTractionControl,
        "abs": physique.mAntiLockBrakes,
        "stabilityCtrl": physique.mStabilityControl,
        // Réglages du volant (TC, ABS, cartographie…), mémoire LMU
        "electronics": lmu.map_or(Value::Null, |l| l.electronique.json()),
        // Delta en direct, tour invalidé, écarts, limites de piste, temps restant
        "lmu": lmu.map_or(Value::Null, |l| l.course.json()),
        "carMap": carte(d),
        "penalties": penalites,
        // Commandes du pilote
        "live_throttle": v(t.mUnfilteredThrottle),
        "live_brake": v(t.mUnfilteredBrake),
        "live_direc": v(t.mUnfilteredSteering),
        "live_throttle_smooth": v(t.mFilteredThrottle),
        "live_brake_smooth": v(t.mFilteredBrake),
        "live_direc_smooth": v(t.mFilteredSteering),
        // Température des pneus
        // [AVG, AVD, ARG, ARD], voir `temps_pneu`
        "tireTemps": [temps_pneu(t, 0), temps_pneu(t, 1), temps_pneu(t, 2), temps_pneu(t, 3)],
        // Température des freins
        "front_Left_Break_Temp": kelvin_to_celsius(w[0].mBrakeTemp),
        "front_Right_Break_Temp": kelvin_to_celsius(w[1].mBrakeTemp),
        "rear_Left_Break_Temp": kelvin_to_celsius(w[2].mBrakeTemp),
        "rear_Right_Break_Temp": kelvin_to_celsius(w[3].mBrakeTemp),
        // Pression de freinage
        "front_Left_Break_Press": v(w[0].mBrakePressure * 100.0),
        "front_Right_Break_Press": v(w[1].mBrakePressure * 100.0),
        "rear_Left_Break_Press": v(w[2].mBrakePressure * 100.0),
        "rear_Right_Break_Press": v(w[3].mBrakePressure * 100.0),
        // Forces G
        "lateral_G_force": v(accel.x / GRAVITY),
        "longitudinal_G_force": v(accel.z / GRAVITY),
        // Usure des pneus
        "front_Left_Wear": v(w[0].mWear),
        "front_Right_Wear": v(w[1].mWear),
        "rear_Left_Wear": v(w[2].mWear),
        "rear_Right_Wear": v(w[3].mWear),
        // Pression des pneus
        "front_Left_Pressure": v(w[0].mPressure * PSI_PAR_KPA),
        "front_Right_Pressure": v(w[1].mPressure * PSI_PAR_KPA),
        "rear_Left_Pressure": v(w[2].mPressure * PSI_PAR_KPA),
        "rear_Right_Pressure": v(w[3].mPressure * PSI_PAR_KPA),
        // Crevaisons
        "front_Left_Flat": crevaison(w[0].mFlat),
        "front_Right_Flat": crevaison(w[1].mFlat),
        "rear_Left_Flat": crevaison(w[2].mFlat),
        "rear_Right_Flat": crevaison(w[3].mFlat),
    })
}

/// Données qui bougent lentement : envoyées ~2 fois par seconde.
/// `meteo` : dernière réponse de l'API météo de LMU, ou la raison de l'échec.
/// `fin_seance` : durée de la séance en secondes, donnée par l'API de LMU
/// (`endEventTime`), car LMU ne remplit pas `mEndET` dans la mémoire partagée.
/// `garage` : état de la voiture d'après l'API de LMU (voir [`garage`]).
pub fn lent(
    d: &Donnees,
    meteo: Result<&Value, &str>,
    fin_seance: Option<f64>,
    garage: Option<&Value>,
    energies: &HashMap<String, f64>,
    voitures_lmu: &HashMap<String, VoitureLmu>,
    incidents: Result<&Value, &str>,
    chrono: &Chrono,
) -> Value {
    let si = d.scoring_info();
    let session = session(si);
    let na = session == "N/A";
    let (vitesse_vent, degres_vent, direction_vent) = vent(si);
    // Sans vent, l'angle n'a pas de sens (atan2(0, 0) donnerait 0°, soit "N").
    let sans_vent = vitesse_vent < 0.1;
    let angle_vent = if sans_vent { v("-") } else { v(r(degres_vent, 0)) };
    let cardinal_vent = if sans_vent { "-" } else { direction_vent };
    let ou_na = |texte: String| if na { v("N/A") } else { v(texte) };

    // Nombre de tours de la course ; une course au temps a un maximum énorme.
    let tours_max = si.mMaxLaps;
    let total_laps = if tours_max > 0 && tours_max < 10_000 { v(tours_max) } else { v("-") };

    let mut msg = json!({
        "sessionType": session,
        "total_laps": total_laps,
        "session": session,
        "trackName": ou_na(cbytestring(&si.mTrackName)),
        "driverName": ou_na(cbytestring(&si.mPlayerName)),
        "leaderboard": classement(d, energies, voitures_lmu, chrono),
        "strategy": chrono.strategie(d),
        "darkCloud": r(si.mDarkCloud * 100.0, 1),
        "raining": r(si.mRaining * 100.0, 1),
        "minPathWetness": r(si.mMinPathWetness * 100.0, 1),
        "maxPathWetness": r(si.mMaxPathWetness * 100.0, 1),
        "avgPathWetness": r(si.mAvgPathWetness * 100.0, 1),
        "ambiantTemp": r(si.mAmbientTemp, 1),
        "trackTemp": r(si.mTrackTemp, 1),
        "windSpeed": vitesse_vent,
        "windDegre": angle_vent,
        "windDirection": cardinal_vent,
    });

    if let (Some(s), Some(t)) = (d.s(), d.t()) {
        msg["vehicleName"] = ou_na(cbytestring(&s.mVehicleName));
        msg["frontTireName"] = v(cbytestring(&t.mFrontTireCompoundName));
        msg["rearTireName"] = v(cbytestring(&t.mRearTireCompoundName));
        msg["capacityTank"] = v(t.mFuelCapacity);
    }

    let (ecoule, fin_memoire) = (si.mCurrentET, si.mEndET);
    // `mEndET` vaut -2147483648 sous LMU : on prend alors la durée de l'API.
    let duree = if fin_memoire > 0.0 { fin_memoire } else { fin_seance.unwrap_or(fin_memoire) };
    // `forecast` : prévisions de la séance en cours, ou null avec la raison dans
    // `forecastInfo`. `forecastAll` : les 3 séances (essais, qualif, course).
    msg["forecastAll"] = meteo.map_or(Value::Null, toutes_les_seances);
    msg["garage"] = garage.cloned().unwrap_or(Value::Null);
    match incidents {
        Ok(liste) => msg["incidents"] = liste.clone(),
        Err(raison) => {
            msg["incidents"] = Value::Null;
            msg["incidentsInfo"] = v(raison);
        }
    }
    match meteo.map_err(str::to_owned).and_then(|m| previsions(m, session, ecoule, duree)) {
        Ok(p) => msg["forecast"] = p,
        Err(raison) => {
            msg["forecast"] = Value::Null;
            msg["forecastInfo"] = v(raison);
        }
    }
    msg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrondi() {
        assert_eq!(r(1.26, 1), 1.3);
        assert_eq!(r(-0.04, 1), -0.0);
        assert_eq!(kelvin_to_celsius(363.15), 90.0);
        assert_eq!(kelvin_to_celsius(273.15), 0.0);
    }

    #[test]
    fn classes() {
        assert!(is_superior_class("GT3", "Hyper"));
        assert!(!is_superior_class("Hyper", "GT3"));
        assert!(!is_superior_class("GT3", "Inconnue"));
    }

    #[test]
    fn texte_mal_encode() {
        assert_eq!(reparer_texte("DÃ©gagÃ©"), "Dégagé");
        assert_eq!(reparer_texte("Dégagé"), "Dégagé");
        assert_eq!(reparer_texte("North East"), "North East");
    }

    #[test]
    fn previsions_meteo() {
        let noeud = |temp: f64, vent: f64, ciel: &str| {
            json!({
                "WNV_TEMPERATURE": {"currentValue": temp},
                "WNV_RAIN_CHANCE": {"currentValue": 0},
                "WNV_HUMIDITY": {"currentValue": 50},
                "WNV_WINDSPEED": {"currentValue": vent},
                "WNV_WINDDIRECTION": {"currentValue": 0, "stringValue": "North"},
                "WNV_SKY": {"currentValue": 1, "stringValue": ciel},
            })
        };
        let meteo = json!({"RACE": {
            "START": noeud(10.0, 0.0, "A"),
            "NODE_25": noeud(20.0, 10.0, "B"),
            "NODE_50": noeud(20.0, 10.0, "C"),
            "NODE_75": noeud(20.0, 10.0, "D"),
            "FINISH": noeud(20.0, 10.0, "E"),
        }});

        // Course de 80 min, 10 min écoulées : 12,5 %, entre START et NODE_25
        let p = previsions(&meteo, "Race", 600.0, 4800.0).unwrap();
        assert_eq!(p["now"]["temperature"], json!(15.0));
        assert_eq!(p["now"]["windSpeed"], json!(18.0));
        assert_eq!(p["now"]["sky"], json!("B")); // t = 0,5 : point suivant

        // Les 5 points avec leur heure ; seul le départ est passé
        let points = p["points"].as_array().unwrap();
        assert_eq!(points.len(), 5);
        assert_eq!(points[1]["at"], json!(1200.0));
        assert_eq!(points[1]["windSpeed"], json!(36.0));
        assert_eq!(points[0]["past"], json!(true));
        assert_eq!(points[1]["past"], json!(false));

        // Toutes les séances : seule la course est dans cette réponse
        let toutes = toutes_les_seances(&meteo);
        assert_eq!(toutes["RACE"].as_array().unwrap().len(), 5);
        assert!(toutes.get("PRACTICE").is_none());

        // Pas de durée connue, ou séance absente
        assert!(previsions(&meteo, "Race", 0.0, 0.0).is_err());
        assert!(previsions(&meteo, "Warmup", 0.0, 4800.0).is_err());
        assert!(previsions(&meteo, "Practice", 0.0, 4800.0).is_err());
    }

    #[test]
    fn gommes_par_roue() {
        // SAFETY : structure C de nombres et d'octets, tout à zéro est valide
        let mut t: rF2VehicleTelemetry = unsafe { std::mem::zeroed() };
        t.mFrontTireCompoundIndex = 0;
        t.mRearTireCompoundIndex = 1;
        t.mFrontTireCompoundName[..4].copy_from_slice(b"Soft");
        t.mRearTireCompoundName[..6].copy_from_slice(b"Medium");
        let s = |x: &str| Some(x.to_owned());
        // Sans la mémoire de LMU : avant et arrière
        assert_eq!(gommes_roues(&t, None), [s("Soft"), s("Soft"), s("Medium"), s("Medium")]);
        // Roue par roue ; index inconnu : null
        assert_eq!(gommes_roues(&t, Some([1, 0, 0, 7])), [s("Medium"), s("Soft"), s("Soft"), None]);
    }

    #[test]
    fn rapprochement_mesure() {
        let mut r = None;
        // 100 m puis -5 m toutes les 0,2 s : 25 m/s
        assert_eq!(Rapprochement::mesurer(&mut r, 7, 10.0, 100.0), None);
        let mut v = None;
        for i in 1..=10 {
            v = Rapprochement::mesurer(&mut r, 7, 10.0 + 0.2 * f64::from(i), 100.0 - 5.0 * f64::from(i));
        }
        assert!((v.unwrap() - 25.0).abs() < 1e-9);
        // Autre voiture : on recommence
        assert_eq!(Rapprochement::mesurer(&mut r, 8, 12.2, 50.0), None);
    }

    #[test]
    fn rattrapage() {
        // Tour de 6000 m : 100 s contre 120 s → 10 m/s gagnés ; 200 m en 20 s
        assert_eq!(temps_rattrapage(200.0, 6000.0, 100.0, 120.0).map(|t| t.round()), Some(20.0));
        // La « rapide » est plus lente : pas d'estimation
        assert_eq!(temps_rattrapage(200.0, 6000.0, 120.0, 100.0), None);
        // Rythmes presque égaux : plus de 10 minutes
        assert_eq!(temps_rattrapage(290.0, 6000.0, 100.0, 100.01), None);
    }

    #[test]
    fn energie_virtuelle_par_pilote() {
        let usage = json!({
            "Ayhancan GÃ¼ven": [
                {"lap": 0, "pit": false, "stint": 1, "ve": 1.0},
                {"lap": 1, "pit": true, "stint": 1, "ve": 0.98},
            ],
            "Geoffrey Rigal": [{"fuel": 0.84, "lap": 0, "ve": 1.0}],
            "Vide": [],
        });
        let e = energies_virtuelles(&usage);
        assert_eq!(e[&cle_nom("Ayhancan Güven")], 0.98); // dernière entrée, nom réparé
        assert_eq!(e[&cle_nom("Geoffrey Rigal")], 1.0);
        assert!(!e.contains_key("vide"));
        assert_eq!(cle_nom("José María López"), cle_nom("JosÃ© MarÃ\u{ad}a LÃ³pez"));
        assert!(sans_energie_virtuelle("LMP2_ELMS") && !sans_energie_virtuelle("Hyper"));
    }

    #[test]
    fn trace_du_circuit() {
        let reponse = json!([
            {"type": 0, "x": 0.0, "y": 0.0, "z": 0.0},
            {"type": 0, "x": 5.0, "y": 0.0, "z": 0.0},
            {"type": 0, "x": 5.0, "y": 0.0, "z": 5.0},
            {"type": 1, "x": 1.0, "y": 0.0, "z": 1.0},
            {"type": 1, "x": 2.0, "y": 0.0, "z": 1.0},
            {"type": 1, "x": 100.0, "y": 0.0, "z": 100.0},
            {"type": 7, "x": 3.0, "y": 0.0, "z": 3.0},
        ]);
        let trace = trace_circuit(&reponse).unwrap();
        assert_eq!(trace["track"].as_array().unwrap().len(), 3);
        assert_eq!(trace["track"][1], json!([5.0, 0.0]));
        // Le saut de plus de 20 m coupe la voie des stands en deux morceaux
        assert_eq!(trace["pit"].as_array().unwrap().len(), 2);
        assert_eq!(trace["pit"][0].as_array().unwrap().len(), 2);
        assert!(trace_circuit(&json!([])).is_none());
    }

    #[test]
    fn etat_garage() {
        let condition = json!({
            "brakeCondition": [0.99, 1.0, 1.0, 1.0],
            "suspensionDamage": [0.0, 0.25, 0.0, 0.0],
            "tireCondition": [0.98, 0.98, 0.97, 0.97],
            "vehicleDamage": 0.1,
        });
        let stand = json!({
            "fuelInfo": {"currentVirtualEnergy": 782831424.0, "maxVirtualEnergy": 793000000.0},
            "pitStopLength": {"timeInSeconds": 2.3558},
            "racePosition": {"placeInClass": 4, "gapToFirstInClassTime": 42.6453, "gapToFirstInClassLaps": 0},
            "sessionTime": {"timeOfDay": 51469.578},
            "wearables": {"body": {"aero": 0.05}, "suspension": [0.5, 0.5, 0.5, 0.5]},
        });
        let g = garage(Some(&condition), Some(&stand)).unwrap();
        assert_eq!(g["suspension"], json!([0.0, 25.0, 0.0, 0.0])); // condition en priorité
        assert_eq!(g["brakes"][0], json!(99.0));
        assert_eq!(g["vehicle"], json!(10.0));
        assert_eq!(g["aero"], json!(5.0));
        assert_eq!(g["virtualEnergy"], json!(98.7));
        assert_eq!(g["pitStopTime"], json!(2.4));
        assert_eq!(g["placeInClass"], json!(4));
        assert_eq!(g["gapToClassLeader"], json!(42.6));
        assert_eq!(g["timeOfDay"], json!(51470.0));

        // Seulement l'écran du stand : suspensions depuis `wearables`
        let g = garage(None, Some(&stand)).unwrap();
        assert_eq!(g["suspension"], json!([50.0, 50.0, 50.0, 50.0]));
        assert_eq!(g["brakes"], Value::Null);
        // Voiture sans énergie virtuelle
        let g = garage(Some(&condition), None).unwrap();
        assert_eq!(g["virtualEnergy"], Value::Null);
        assert!(garage(None, None).is_none());
    }

    #[test]
    fn ordre_zones_pneus() {
        // SAFETY : la structure ne contient que des nombres, zéro est valide.
        let mut t: rF2VehicleTelemetry = unsafe { std::mem::zeroed() };
        // Zones gauche / centre / droite de la voiture : 10, 20, 30 °C
        let kelvins = [283.15, 293.15, 303.15];
        for roue in 0..4 {
            t.mWheels[roue].mTemperature = kelvins;
            t.mWheels[roue].mTireInnerLayerTemperature = kelvins;
            t.mWheels[roue].mTireCarcassTemperature = 313.15;
        }
        // Roue gauche : l'intérieur est à droite (30 °C)
        assert_eq!(
            temps_pneu(&t, 0),
            json!({"surface": [30.0, 20.0, 10.0], "inner": [30.0, 20.0, 10.0], "carcass": 40.0})
        );
        // Roue droite : l'intérieur est à gauche (10 °C)
        assert_eq!(temps_pneu(&t, 3)["surface"], json!([10.0, 20.0, 30.0]));
    }

    #[test]
    fn temps_secteurs() {
        // SAFETY : la structure ne contient que des nombres, zéro est valide.
        let mut s: rF2VehicleScoring = unsafe { std::mem::zeroed() };
        assert_eq!(secteurs(&s), [v("-"), v("-"), v("-"), v("-"), v("-"), v("-")]);

        // Tour précédent : 30 + 40 + 50 = 120 s ; tour en cours : S1 en 29 s.
        (s.mLastSector1, s.mLastSector2, s.mLastLapTime) = (30.0, 70.0, 120.0);
        (s.mBestSector1, s.mBestSector2, s.mBestLapTime) = (30.0, 70.0, 120.0);
        (s.mCurSector1, s.mCurSector2) = (29.0, -1.0);
        assert_eq!(
            secteurs(&s),
            [v(29.0), v(40.0), v(50.0), v(30.0), v(40.0), v(50.0)]
        );
    }

    #[test]
    fn consommation() {
        let mut s = Suivi::default();
        s.maj_carburant(1, 50.0); // tour partiel ignoré
        s.maj_carburant(2, 48.0);
        assert_eq!(s.carburant(48.0)[0], v("Unknown"));
        s.maj_carburant(3, 45.0);
        s.maj_carburant(4, 42.0);
        assert_eq!(s.carburant(42.0), [v("3.00L"), v("3.00L"), v("14.00")]);
        s.maj_carburant(1, 60.0); // nouvelle session
        assert_eq!(s.carburant(60.0)[0], v("Unknown"));
    }
}
