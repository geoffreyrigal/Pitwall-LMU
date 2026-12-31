#![allow(non_snake_case)]

use anyhow::Context;
use lmu_rust::donnees::Donnees;
use lmu_rust::lmu::{Joueur, MemoireLmu};
use lmu_rust::rf2::{SimInfoAPI, cbytestring};

// ───────────────────────────── Test ─────────────────────────────

/// Affiche ce qui a été lu, pour vérifier les valeurs face au script Python.
fn main() -> anyhow::Result<()> {
    let info = SimInfoAPI::new().context("opening shared memory")?;
    let (msg, ok) = info.versionCheck();
    println!("{}", msg.trim());
    if !ok {
        anyhow::bail!("Plugins not connected");
    }

    let d = Donnees::lire(&info);
    let si = d.scoring_info();
    let (session, phase) = (si.mSession, si.mGamePhase);
    println!(
        "Track: {} | session {session} | phase {phase} | {} cars",
        cbytestring(&si.mTrackName),
        d.cars().len()
    );
    println!("Session started: {}", d.e().mSessionStarted != 0);

    match (d.s(), d.t()) {
        (Some(s), Some(t)) => {
            let (place, flag) = (s.mPlace, s.mFlag);
            let (gear, rpm, fuel) = (t.mGear, t.mEngineRPM, t.mFuel);
            println!(
                "Player: {} ({}) | P{place} | flag {flag} | gear {gear} | {rpm:.0} rpm | {fuel:.1} L",
                cbytestring(&s.mDriverName),
                cbytestring(&s.mVehicleClass),
            );

            // Vérifie qu'on lit bien la télémétrie de la voiture du joueur.
            let (id_scor, id_tele) = (s.mID, t.mID);
            let nb_tele = d.tele.mNumVehicles;
            println!(
                "scoring mID = {id_scor} | telemetry mID = {id_tele} | cars in telemetry = {nb_tele} | telemetry vehicle = {}",
                cbytestring(&t.mVehicleName),
            );

            // Valeurs brutes des roues, sans conversion.
            for (nom, roue) in ["FL", "FR", "RL", "RR"].iter().zip(t.mWheels) {
                let temp = roue.mTemperature;
                let interieur = roue.mTireInnerLayerTemperature;
                let (carcasse, pression, usure) =
                    (roue.mTireCarcassTemperature, roue.mPressure, roue.mWear);
                let (frein, pression_frein, charge) =
                    (roue.mBrakeTemp, roue.mBrakePressure, roue.mTireLoad);
                println!(
                    "{nom}: temp {temp:?} | inner layer {interieur:?} | carcass {carcasse:.1} | pressure {pression:.1} | wear {usure:.4} | brake {frein:.1} | brake pressure {pression_frein:.3} | load {charge:.0}"
                );
            }

            // Réglages du volant, depuis la mémoire propre à LMU
            let nom = t.mVehicleName;
            let joueur = Joueur { id: id_tele, nom_vehicule: &nom };
            match MemoireLmu::ouvrir() {
                Ok(mut lmu) => {
                    match lmu.electronique(joueur) {
                        Some(e) => println!("LMU memory: {e:#?}"),
                        None => println!("LMU memory: player car not found at the expected place"),
                    }
                    print!("{}", lmu.diagnostic(joueur));
                }
                Err(e) => println!("LMU memory unavailable: {e}"),
            }
        }
        _ => println!("No player on track"),
    }
    Ok(())
}
