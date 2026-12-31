//! Chronométrage de toutes les voitures, mis à jour à chaque lecture (20 Hz) :
//! passages sur la ligne (écarts au joueur tour par tour), relais avec leurs
//! pneus, et arrêts au stand (temps dans la voie, temps à l'arrêt).
//!
//! La mémoire partagée ne donne que l'état présent : l'historique n'existe que
//! si on le garde ici. Il repart de zéro à chaque nouvelle séance.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};

use crate::donnees::Donnees;
use crate::lmu::VoitureLmu;
use crate::rf2::{cbytestring, rF2VehicleTelemetry};

/// Passages gardés par voiture (de quoi couvrir une course de 24 h).
const MAX_TOURS: usize = 2000;
/// Points de l'historique d'écart envoyés au site.
const POINTS_ECART: usize = 10;
/// Tours utilisés pour la tendance de l'écart (s/tour).
const TOURS_TENDANCE: usize = 5;
/// Arrêt de moins que ça : passage par la voie des stands sans changer de
/// relais (drive-through…).
const ARRET_MIN: f64 = 2.0;
/// Vitesse (m/s) sous laquelle la voiture est considérée à l'arrêt.
const VITESSE_ARRET: f64 = 0.5;
/// `mPitState` : 3 = à l'arrêt dans son stand.
const STAND_ARRET: u8 = 3;

/// Gomme montée sur chaque roue (avant gauche, avant droit, arrière gauche,
/// arrière droit), d'après la télémétrie rF2 `t` de la voiture (nom et index
/// des gommes avant et arrière) et, si connus, les index par roue de la
/// mémoire de LMU. Un index qui n'est ni celui de l'avant ni celui de
/// l'arrière donne null (nom inconnu).
pub fn gommes_roues(t: &rF2VehicleTelemetry, par_roue: Option<[u8; 4]>) -> [Option<String>; 4] {
    let (i_avant, i_arriere) = (t.mFrontTireCompoundIndex, t.mRearTireCompoundIndex);
    let (avant, arriere) = (cbytestring(&t.mFrontTireCompoundName), cbytestring(&t.mRearTireCompoundName));
    let nom = |n: &String| (!n.is_empty()).then(|| n.clone());
    match par_roue {
        Some(index) => index.map(|i| {
            if i == i_avant {
                nom(&avant)
            } else if i == i_arriere {
                nom(&arriere)
            } else {
                None
            }
        }),
        None => [nom(&avant), nom(&avant), nom(&arriere), nom(&arriere)],
    }
}

/// Vie restante de chaque pneu en % (100 = neuf, 0 = mort), dans le même
/// ordre ; `None` si le jeu ne la donne pas pour cette voiture (tout à 0, ex.
/// voiture d'un autre joueur en ligne).
pub fn vie_pneus(t: &rF2VehicleTelemetry) -> Option<[f64; 4]> {
    let restant = t.mWheels.map(|w| w.mWear); // 1 = neuf
    if restant.iter().all(|&w| w == 0.0) {
        return None;
    }
    Some(restant.map(|w| (w * 1000.0).round() / 10.0))
}

/// Gomme de chaque roue : avant gauche, avant droit, arrière gauche, arrière
/// droit ("" si inconnue).
#[derive(Clone, Default, PartialEq, Eq)]
struct Gommes {
    roues: [String; 4],
}

impl Gommes {
    fn connues(&self) -> bool {
        self.roues.iter().any(|g| !g.is_empty())
    }

    /// `"Medium"` ; `"Medium / Soft"` (avant / arrière) ; sinon roue par roue.
    fn texte(&self) -> Value {
        let [ag, ad, rg, rd] = &self.roues;
        if !self.connues() {
            return Value::Null;
        }
        let ou = |g: &String| if g.is_empty() { "?".to_owned() } else { g.clone() };
        if ag == ad && rg == rd {
            return if ag == rg { ou(ag).into() } else { format!("{} / {}", ou(ag), ou(rg)).into() };
        }
        format!("FL {} · FR {} · RL {} · RR {}", ou(ag), ou(ad), ou(rg), ou(rd)).into()
    }

    /// `[AVG, AVD, ARG, ARD]`, null pour une roue inconnue.
    fn json(&self) -> Value {
        self.roues.iter().map(|g| if g.is_empty() { Value::Null } else { g.as_str().into() }).collect()
    }
}

struct Relais {
    /// Tours bouclés au début du relais.
    debut: i16,
    /// Tours bouclés à la fin (`None` : relais en cours).
    fin: Option<i16>,
    gommes: Gommes,
}

struct Arret {
    /// Tours bouclés en entrant dans la voie des stands.
    tour: i16,
    /// Temps dans la voie des stands (s).
    voie: f64,
    /// Temps à l'arrêt (s).
    immobile: f64,
    avant: Gommes,
    apres: Gommes,
}

struct ArretEnCours {
    tour: i16,
    entree: f64,
    immobile: f64,
    avant: Gommes,
}

/// Un tour bouclé, pour l'export CSV de toutes les voitures.
struct InfoTour {
    temps: Option<f64>,
    place: u8,
    stand: bool,
}

/// Ligne de l'export CSV des tours de toutes les voitures.
pub struct LigneTour<'a> {
    pub tour: i16,
    pub pilote: &'a str,
    pub classe: &'a str,
    pub vehicule: &'a str,
    pub passage: f64,
    pub temps: Option<f64>,
    pub place: u8,
    pub stand: bool,
}

#[derive(Default)]
struct Voiture {
    pilote: String,
    classe: String,
    vehicule: String,
    /// Tour bouclé → instant (temps de séance) du passage sur la ligne.
    passages: BTreeMap<i16, f64>,
    /// Tour bouclé → temps, position, passage au stand pendant le tour.
    infos: BTreeMap<i16, InfoTour>,
    /// Passé par la voie des stands pendant le tour en cours
    stand_tour: bool,
    tours: i16,
    relais: Vec<Relais>,
    arrets: Vec<Arret>,
    en_cours: Option<ArretEnCours>,
}

impl Voiture {
    fn relais_actuel(&mut self) -> Option<&mut Relais> {
        self.relais.last_mut().filter(|r| r.fin.is_none())
    }
}

#[derive(Default)]
pub struct Chrono {
    /// `(mSession, nom du circuit)` de la séance suivie.
    seance: Option<(i32, String)>,
    dernier_et: f64,
    voitures: HashMap<i32, Voiture>,
}

/// Écart d'une voiture au joueur, au passage sur la ligne.
pub struct Ecart {
    /// Dernier écart (s) : positif = derrière le joueur, négatif = devant.
    pub actuel: f64,
    /// Variation par tour (s) : positif = le joueur gagne du temps sur elle.
    pub tendance: Option<f64>,
    /// Derniers écarts, du plus ancien au plus récent.
    pub historique: Vec<f64>,
}

impl Chrono {
    /// Prend en compte une nouvelle lecture du jeu.
    /// `voitures_lmu` : gommes roue par roue de chaque voiture (mémoire de LMU).
    pub fn maj(&mut self, d: &Donnees, voitures_lmu: &HashMap<String, VoitureLmu>) {
        let si = d.scoring_info();
        let et = si.mCurrentET;
        let seance = (si.mSession, cbytestring(&si.mTrackName));
        // Nouvelle séance (ou retour en arrière du temps : séance relancée)
        if self.seance.as_ref() != Some(&seance) || et + 5.0 < self.dernier_et {
            self.voitures.clear();
            self.seance = Some(seance);
            self.dernier_et = et;
        }
        let dt = (et - self.dernier_et).clamp(0.0, 1.0);
        self.dernier_et = et;

        // Pneus de chaque voiture, dans la télémétrie (repérée par mID)
        let nb = usize::try_from(d.tele.mNumVehicles).unwrap_or(0).min(d.tele.mVehicles.len());
        let gommes: HashMap<i32, Gommes> = d.tele.mVehicles[..nb]
            .iter()
            .map(|t| {
                let par_roue = voitures_lmu.get(&cbytestring(&t.mVehicleName)).map(|v| v.gommes);
                let roues = gommes_roues(t, par_roue).map(Option::unwrap_or_default);
                (t.mID, Gommes { roues })
            })
            .collect();

        for c in d.cars() {
            if c.mPlace == 0 {
                continue;
            }
            let (id, tours, debut_tour) = (c.mID, c.mTotalLaps, c.mLapStartET);
            let (au_stand, etat_stand) = (c.mInPits != 0, c.mPitState);
            let vel = c.mLocalVel;
            let vitesse = (vel.x * vel.x + vel.y * vel.y + vel.z * vel.z).sqrt();
            let g = gommes.get(&id).cloned().unwrap_or_default();
            let v = self.voitures.entry(id).or_default();

            v.stand_tour |= au_stand;
            // Première fois qu'on la voit : premier relais
            if v.relais.is_empty() {
                v.pilote = cbytestring(&c.mDriverName);
                v.classe = cbytestring(&c.mVehicleClass);
                v.vehicule = cbytestring(&c.mVehicleName);
                v.tours = tours;
                v.relais.push(Relais { debut: tours, fin: None, gommes: g.clone() });
            }

            // Passage sur la ligne : début du nouveau tour = fin du précédent
            if tours > v.tours {
                // Temps du jeu, sinon écart entre deux passages
                let temps = Some(c.mLastLapTime)
                    .filter(|&t| t > 0.0)
                    .or_else(|| v.passages.get(&(tours - 1)).map(|&avant| debut_tour - avant));
                v.passages.insert(tours, debut_tour);
                v.infos.insert(tours, InfoTour { temps, place: c.mPlace, stand: v.stand_tour });
                v.stand_tour = au_stand;
                // Changement de pilote (endurance)
                v.pilote = cbytestring(&c.mDriverName);
                while v.passages.len() > MAX_TOURS {
                    v.passages.pop_first();
                }
                while v.infos.len() > MAX_TOURS {
                    v.infos.pop_first();
                }
            }
            v.tours = tours;

            match (au_stand, v.en_cours.is_some()) {
                // Entrée dans la voie des stands
                (true, false) => {
                    let avant = v.relais_actuel().map(|r| r.gommes.clone()).unwrap_or_default();
                    v.en_cours = Some(ArretEnCours { tour: tours, entree: et, immobile: 0.0, avant });
                }
                (true, true) => {
                    if (etat_stand == STAND_ARRET || vitesse < VITESSE_ARRET)
                        && let Some(a) = v.en_cours.as_mut()
                    {
                        a.immobile += dt;
                    }
                }
                // Sortie : arrêt terminé ; nouveau relais s'il y a eu un vrai arrêt.
                // Sortie du garage avant d'avoir roulé (début de séance) : pas un arrêt.
                (false, true) => {
                    let pas_encore_roule = v.relais_actuel().is_some_and(|r| r.debut == tours);
                    if let Some(a) = v.en_cours.take()
                        && !pas_encore_roule
                    {
                        if a.immobile >= ARRET_MIN {
                            if let Some(r) = v.relais_actuel() {
                                r.fin = Some(tours);
                            }
                            v.relais.push(Relais { debut: tours, fin: None, gommes: g.clone() });
                        }
                        v.arrets.push(Arret {
                            tour: a.tour,
                            voie: et - a.entree,
                            immobile: a.immobile,
                            avant: a.avant,
                            apres: g.clone(),
                        });
                    }
                }
                (false, false) => {}
            }

            // Pneus du relais en cours : en piste, ou au stand tant que le relais
            // n'a pas commencé (garage en début de séance). Pendant un vrai arrêt,
            // les nouveaux pneus iront au relais suivant.
            if g.connues()
                && let Some(r) = v.relais_actuel()
                && (!au_stand || r.debut == tours)
            {
                r.gommes = g;
            }
        }
    }

    /// Écart de la voiture `id` au joueur `joueur`, tour par tour.
    pub fn ecart(&self, id: i32, joueur: i32) -> Option<Ecart> {
        if id == joueur {
            return None;
        }
        let (v, j) = (self.voitures.get(&id)?, self.voitures.get(&joueur)?);
        let historique: Vec<f64> = j
            .passages
            .iter()
            .rev()
            .filter_map(|(tour, &t_joueur)| Some(v.passages.get(tour)? - t_joueur))
            .take(POINTS_ECART)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let actuel = *historique.last()?;
        let recents = &historique[historique.len().saturating_sub(TOURS_TENDANCE)..];
        let tendance = (recents.len() >= 2)
            .then(|| (recents[recents.len() - 1] - recents[0]) / (recents.len() - 1) as f64);
        Some(Ecart { actuel, tendance, historique })
    }

    /// Tous les tours bouclés de toutes les voitures, dans l'ordre des passages.
    pub fn tours_voitures(&self) -> Vec<LigneTour<'_>> {
        let mut lignes: Vec<LigneTour<'_>> = self
            .voitures
            .values()
            .flat_map(|v| {
                v.infos.iter().map(move |(&tour, i)| LigneTour {
                    tour,
                    pilote: &v.pilote,
                    classe: &v.classe,
                    vehicule: &v.vehicule,
                    passage: v.passages.get(&tour).copied().unwrap_or(0.0),
                    temps: i.temps,
                    place: i.place,
                    stand: i.stand,
                })
            })
            .collect();
        lignes.sort_by(|a, b| a.passage.total_cmp(&b.passage));
        lignes
    }

    /// Relais et arrêts de chaque voiture, dans l'ordre du classement.
    pub fn strategie(&self, d: &Donnees) -> Value {
        // Vie restante des pneus de chaque voiture (télémétrie rF2, par mID)
        let nb = usize::try_from(d.tele.mNumVehicles).unwrap_or(0).min(d.tele.mVehicles.len());
        let vies: HashMap<i32, [f64; 4]> =
            d.tele.mVehicles[..nb].iter().filter_map(|t| Some((t.mID, vie_pneus(t)?))).collect();
        let mut voitures: Vec<_> = d.cars().iter().filter(|c| c.mPlace > 0).collect();
        voitures.sort_by_key(|c| c.mPlace);
        let lignes = voitures
            .into_iter()
            .filter_map(|c| {
                let v = self.voitures.get(&c.mID)?;
                let relais: Vec<Value> = v
                    .relais
                    .iter()
                    .map(|r| {
                        let fin = r.fin.unwrap_or(v.tours);
                        json!({
                            "compound": r.gommes.texte(),
                            "tyres": r.gommes.json(),
                            "start": r.debut,
                            "laps": fin - r.debut,
                            "current": r.fin.is_none(),
                        })
                    })
                    .collect();
                let arrets: Vec<Value> = v
                    .arrets
                    .iter()
                    .map(|a| {
                        json!({
                            "lap": a.tour,
                            "lane": (a.voie * 10.0).round() / 10.0,
                            "stationary": (a.immobile * 10.0).round() / 10.0,
                            "before": a.avant.texte(),
                            "after": a.apres.texte(),
                            "beforeTyres": a.avant.json(),
                            "afterTyres": a.apres.json(),
                        })
                    })
                    .collect();
                Some(json!({
                    "place": c.mPlace,
                    "name": cbytestring(&c.mDriverName),
                    "category": cbytestring(&c.mVehicleClass),
                    "player": c.mIsPlayer != 0,
                    "inPits": c.mInPits != 0,
                    "laps": c.mTotalLaps,
                    "stints": relais,
                    // Vie restante en % de chaque pneu [AVG, AVD, ARG, ARD]
                    // (100 = neuf), null si inconnue
                    "tyreLife": vies.get(&c.mID),
                    "stops": arrets,
                }))
            })
            .collect();
        Value::Array(lignes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voiture(passages: &[(i16, f64)]) -> Voiture {
        Voiture { passages: passages.iter().copied().collect(), ..Voiture::default() }
    }

    #[test]
    fn ecart_et_tendance() {
        let mut chrono = Chrono::default();
        // Joueur : un tour toutes les 100 s
        chrono.voitures.insert(1, voiture(&[(1, 100.0), (2, 200.0), (3, 300.0)]));
        // Voiture devant de 5 s, puis 4 s, puis 3 s : le joueur revient de 1 s/tour
        chrono.voitures.insert(2, voiture(&[(1, 95.0), (2, 196.0), (3, 297.0)]));
        let e = chrono.ecart(2, 1).unwrap();
        assert_eq!(e.historique, vec![-5.0, -4.0, -3.0]);
        assert_eq!(e.actuel, -3.0);
        assert_eq!(e.tendance, Some(1.0));
        // Pas d'écart avec soi-même, ni sans tour en commun
        assert!(chrono.ecart(1, 1).is_none());
        chrono.voitures.insert(3, voiture(&[(7, 50.0)]));
        assert!(chrono.ecart(3, 1).is_none());
    }

    #[test]
    fn nom_des_pneus() {
        let g = |r: [&str; 4]| Gommes { roues: r.map(str::to_owned) }.texte();
        assert_eq!(g(["Medium"; 4]), Value::from("Medium"));
        assert_eq!(g(["Medium", "Medium", "Soft", "Soft"]), Value::from("Medium / Soft"));
        assert_eq!(g(["Soft", "Medium", "Soft", "Medium"]), Value::from("FL Soft · FR Medium · RL Soft · RR Medium"));
        assert_eq!(g([""; 4]), Value::Null);
    }
}
