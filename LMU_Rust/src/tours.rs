//! Historique de tes tours, enregistré au passage sur la ligne (que le site
//! soit ouvert ou non), et exports CSV : tes tours en détail, et les tours de
//! toutes les voitures (`Chrono`).
//!
//! CSV pour Excel en français : séparateur `;`, virgule décimale, UTF-8 avec BOM.

use std::fmt::Write as _;

use crate::chrono::Chrono;
use crate::donnees::Donnees;
use crate::rf2::cbytestring;

/// Tours gardés (largement assez pour 24 h).
const MAX_TOURS: usize = 2000;

/// Ce qu'on observe pendant le tour en cours.
#[derive(Default)]
struct EnCours {
    invalide: bool,
    stand: bool,
    vitesse_max: f64,
    /// Carburant (L) et énergie virtuelle (%) au début du tour, si connus
    carburant: Option<f64>,
    energie: Option<f64>,
}

/// Un tour bouclé.
struct Tour {
    numero: i16,
    /// Temps de séance au passage sur la ligne (s)
    passage: f64,
    temps: Option<f64>,
    secteurs: [Option<f64>; 3],
    /// `None` : inconnu (mémoire LMU absente)
    valide: Option<bool>,
    stand: bool,
    place: u8,
    place_classe: usize,
    pneus: (String, String),
    carburant: f64,
    carburant_utilise: Option<f64>,
    energie: Option<f64>,
    energie_utilisee: Option<f64>,
    /// Usure restante (%) : AvG, AvD, ArG, ArD
    usure: [f64; 4],
    /// Température de surface moyenne (°C), mêmes roues
    temperature_pneus: [f64; 4],
    vitesse_max: f64,
    piste: f64,
    air: f64,
    pluie: f64,
    humidite_piste: f64,
}

#[derive(Default)]
pub struct Tours {
    seance: Option<(i32, String)>,
    dernier: Option<i16>,
    en_cours: EnCours,
    /// Tour invalidé, vu dans la mémoire LMU pendant le tour
    invalide_connu: bool,
    tours: Vec<Tour>,
}

const KELVIN: f64 = 273.15;

impl Tours {
    /// Nouvelle lecture. `invalide` : drapeau « tour invalidé » de la mémoire
    /// LMU (`None` si indisponible) ; `energie` : énergie virtuelle (%), lue
    /// seulement au passage sur la ligne.
    pub fn maj(&mut self, d: &Donnees, invalide: Option<bool>, energie: impl FnOnce() -> Option<f64>) {
        let si = d.scoring_info();
        let seance = (si.mSession, cbytestring(&si.mTrackName));
        if self.seance.as_ref() != Some(&seance) {
            *self = Self { seance: Some(seance), ..Self::default() };
        }
        let (Some(s), Some(t)) = (d.s(), d.t()) else {
            return;
        };
        let tours = s.mTotalLaps;
        let vel = t.mLocalVel;
        let vitesse = (vel.x * vel.x + vel.y * vel.y + vel.z * vel.z).sqrt() * 3.6;

        // Pendant le tour
        let e = &mut self.en_cours;
        e.vitesse_max = e.vitesse_max.max(vitesse);
        e.stand |= s.mInPits != 0;
        if let Some(i) = invalide {
            e.invalide |= i;
            self.invalide_connu = true;
        }

        let precedent = self.dernier.replace(tours);
        let Some(precedent) = precedent else {
            // Premier passage : tour en cours partiel, consommation inconnue
            self.en_cours = EnCours { vitesse_max: vitesse, ..EnCours::default() };
            return;
        };
        if tours < precedent {
            // Compteur revenu en arrière (séance relancée)
            self.tours.clear();
            self.en_cours = EnCours::default();
            return;
        }
        if tours == precedent {
            return;
        }

        // Passage sur la ligne : on enregistre le tour qui vient de finir
        let (fuel, energie) = (t.mFuel, energie());
        let fini = std::mem::take(&mut self.en_cours);
        let positif = |x: f64| (x > 0.0).then_some(x);
        let (dernier, s1, s12) = (s.mLastLapTime, s.mLastSector1, s.mLastSector2);
        let temps = positif(dernier);
        let secteurs = [
            positif(s1),
            positif(s12).zip(positif(s1)).map(|(a, b)| a - b),
            temps.zip(positif(s12)).map(|(a, b)| a - b),
        ];
        let classe = s.mVehicleClass;
        let place = s.mPlace;
        let place_classe = 1 + d
            .cars()
            .iter()
            .filter(|c| c.mVehicleClass == classe && c.mPlace > 0 && c.mPlace < place)
            .count();
        let w = t.mWheels;
        let roue = |f: fn(&crate::rf2::rF2Wheel) -> f64| [f(&w[0]), f(&w[1]), f(&w[2]), f(&w[3])];
        self.tours.push(Tour {
            numero: tours,
            passage: si.mCurrentET,
            temps,
            secteurs,
            valide: self.invalide_connu.then_some(!fini.invalide),
            stand: fini.stand,
            place,
            place_classe,
            pneus: (cbytestring(&t.mFrontTireCompoundName), cbytestring(&t.mRearTireCompoundName)),
            carburant: fuel,
            carburant_utilise: fini.carburant.map(|debut| debut - fuel).filter(|&u| u >= 0.0),
            energie,
            energie_utilisee: fini.energie.zip(energie).map(|(a, b)| a - b).filter(|&u| u >= 0.0),
            usure: roue(|r| r.mWear * 100.0),
            temperature_pneus: roue(|r| {
                let t = r.mTemperature;
                (t[0] + t[1] + t[2]) / 3.0 - KELVIN
            }),
            vitesse_max: fini.vitesse_max,
            piste: si.mTrackTemp,
            air: si.mAmbientTemp,
            pluie: si.mRaining * 100.0,
            humidite_piste: si.mAvgPathWetness * 100.0,
        });
        if self.tours.len() > MAX_TOURS {
            self.tours.remove(0);
        }
        // Nouveau tour : on part du carburant et de l'énergie actuels
        self.en_cours = EnCours {
            carburant: Some(fuel),
            energie,
            vitesse_max: vitesse,
            ..EnCours::default()
        };
    }

    /// Tes tours, un par ligne.
    pub fn csv(&self) -> String {
        let mut sortie = String::from("\u{feff}");
        let _ = writeln!(
            sortie,
            "Lap;Session time;Lap time;Lap time (s);S1;S2;S3;Valid;Pit;Position;Class position;\
             Front tyres;Rear tyres;Fuel (L);Fuel used (L);Virtual energy (%);VE used (%);\
             Tyre life FL (%);Tyre life FR (%);Tyre life RL (%);Tyre life RR (%);\
             Tyre temp FL (°C);Tyre temp FR (°C);Tyre temp RL (°C);Tyre temp RR (°C);\
             Top speed (km/h);Track temp (°C);Air temp (°C);Rain (%);Track wetness (%)"
        );
        for t in &self.tours {
            let mut ligne = vec![
                t.numero.to_string(),
                hhmmss(t.passage),
                t.temps.map(temps_tour).unwrap_or_default(),
                nombre(t.temps, 3),
            ];
            ligne.extend(t.secteurs.iter().map(|&s| nombre(s, 3)));
            ligne.push(match t.valide {
                Some(true) => "Yes".into(),
                Some(false) => "No".into(),
                None => String::new(),
            });
            ligne.push(if t.stand { "Yes" } else { "No" }.into());
            ligne.push(t.place.to_string());
            ligne.push(t.place_classe.to_string());
            ligne.push(texte(&t.pneus.0));
            ligne.push(texte(&t.pneus.1));
            ligne.push(nombre(Some(t.carburant), 2));
            ligne.push(nombre(t.carburant_utilise, 2));
            ligne.push(nombre(t.energie, 1));
            ligne.push(nombre(t.energie_utilisee, 1));
            ligne.extend(t.usure.iter().map(|&u| nombre(Some(u), 1)));
            ligne.extend(t.temperature_pneus.iter().map(|&u| nombre(Some(u), 1)));
            for x in [t.vitesse_max, t.piste, t.air, t.pluie, t.humidite_piste] {
                ligne.push(nombre(Some(x), 1));
            }
            let _ = writeln!(sortie, "{}", ligne.join(";"));
        }
        sortie
    }
}

/// Tours de toutes les voitures (temps, position, passage au stand).
pub fn csv_voitures(chrono: &Chrono) -> String {
    let mut sortie = String::from("\u{feff}");
    let _ = writeln!(sortie, "Lap;Driver;Class;Vehicle;Session time;Lap time;Lap time (s);Position;Pit");
    for l in chrono.tours_voitures() {
        let _ = writeln!(
            sortie,
            "{};{};{};{};{};{};{};{};{}",
            l.tour,
            texte(l.pilote),
            texte(l.classe),
            texte(l.vehicule),
            hhmmss(l.passage),
            l.temps.map(temps_tour).unwrap_or_default(),
            nombre(l.temps, 3),
            l.place,
            if l.stand { "Yes" } else { "No" },
        );
    }
    sortie
}

/// Nombre avec virgule décimale (vide si inconnu).
fn nombre(x: Option<f64>, decimales: usize) -> String {
    x.filter(|x| x.is_finite())
        .map(|x| format!("{x:.decimales$}").replace('.', ","))
        .unwrap_or_default()
}

/// Texte sans `;` ni guillemets qui casseraient les colonnes.
fn texte(t: &str) -> String {
    t.replace([';', '"', '\n', '\r'], " ")
}

/// 1:42.315 (temps au tour)
fn temps_tour(t: f64) -> String {
    let min = (t / 60.0).floor();
    format!("{}:{:06.3}", min as i64, t - min * 60.0).replace('.', ",")
}

/// 01:05:12 (temps de séance)
fn hhmmss(t: f64) -> String {
    let t = t.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(nombre(Some(1.5), 2), "1,50");
        assert_eq!(nombre(None, 2), "");
        assert_eq!(temps_tour(102.315), "1:42,315");
        assert_eq!(hhmmss(3912.4), "01:05:12");
        assert_eq!(texte("a;b\"c"), "a b c");
    }
}
