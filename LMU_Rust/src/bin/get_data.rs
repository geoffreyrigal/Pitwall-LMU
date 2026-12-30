#![allow(non_snake_case)]

use anyhow::Context;
use lmu_rust::donnees::Donnees;
use lmu_rust::lmu::{Joueur, MemoireLmu};
use lmu_rust::rf2::{SimInfoAPI, cbytestring};

// ───────────────────────────── Test ─────────────────────────────

/// Affiche ce qui a été lu, pour vérifier les valeurs face au script Python.
fn main() -> anyhow::Result<()> {
    let info = SimInfoAPI::new().context("ouverture de la mémoire partagée")?;
    let (msg, ok) = info.versionCheck();
    println!("{}", msg.trim());
    if !ok {
        anyhow::bail!("Plugins not connected");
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

            // Vérifie qu'on lit bien la télémétrie de la voiture du joueur.
            let (id_scor, id_tele) = (s.mID, t.mID);
            let nb_tele = d.tele.mNumVehicles;
            println!(
                "mID scoring = {id_scor} | mID télémétrie = {id_tele} | voitures en télémétrie = {nb_tele} | véhicule télémétrie = {}",
                cbytestring(&t.mVehicleName),
            );

            // Valeurs brutes des roues, sans conversion.
            for (nom, roue) in ["AVG", "AVD", "ARG", "ARD"].iter().zip(t.mWheels) {
                let temp = roue.mTemperature;
                let interieur = roue.mTireInnerLayerTemperature;
                let (carcasse, pression, usure) =
                    (roue.mTireCarcassTemperature, roue.mPressure, roue.mWear);
                let (frein, pression_frein, charge) =
                    (roue.mBrakeTemp, roue.mBrakePressure, roue.mTireLoad);
                println!(
                    "{nom} : temp {temp:?} | couche int. {interieur:?} | carcasse {carcasse:.1} | pression {pression:.1} | usure {usure:.4} | frein {frein:.1} | pression frein {pression_frein:.3} | charge {charge:.0}"
                );
            }

            // Réglages du volant, depuis la mémoire propre à LMU
            let nom = t.mVehicleName;
            let joueur = Joueur { id: id_tele, nom_vehicule: &nom };
            match MemoireLmu::ouvrir() {
                Ok(mut lmu) => {
                    match lmu.electronique(joueur) {
                        Some(e) => println!("Mémoire LMU : {e:#?}"),
                        None => println!("Mémoire LMU : voiture du joueur introuvable à l'endroit prévu"),
                    }
                    print!("{}", lmu.diagnostic(joueur));
                }
                Err(e) => println!("Mémoire LMU indisponible : {e}"),
            }
        }
        _ => println!("Aucun joueur en piste"),
    }
    Ok(())
}
