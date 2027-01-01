//! Serveur Pitwall : lit la mémoire partagée de LMU et pousse les données aux
//! navigateurs par WebSocket.
//!
//! ```text
//! fil "lecture" ── 20 Hz ──▶ watch::channel (dernier état seulement)
//!                                 │
//!             ┌───────────────────┼───────────────────┐
//!             ▼                   ▼                   ▼
//!        client WS 1         client WS 2         client WS n
//! ```
//!
//! Chaque client reçoit toujours l'état le plus récent : si sa connexion est
//! lente, il saute des images au lieu d'accumuler du retard.
//!
//! Lancement : double-clic sur `pitwall.exe` (code d'accès demandé, tunnel
//! Cloudflare lancé, lien public affiché), ou
//! `cargo run --release --bin pitwall -- --token MonCode --no-tunnel`.
//!
//! Le site (`static/`) est intégré dans l'exécutable : rien d'autre à copier.

use std::{
    collections::HashMap,
    net::SocketAddr,
    process::ExitCode,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use anyhow::Context;
use axum::{
    Router,
    extract::{
        Path, Query, State,
        ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
    serve::ListenerExt,
};
use clap::Parser;
use lmu_rust::{
    donnees::{Donnees, jeu_lance},
    chrono::Chrono,
    tours::{self, Tours},
    console,
    etat::{self, Suivi},
    lanceur, plugin,
    lmu::{Joueur, MemoireLmu},
    rf2::{SimInfoAPI, cbytestring, version_check},
};
use tokio::sync::watch;
use rust_embed::RustEmbed;
use tower_http::set_header::SetResponseHeaderLayer;

/// Le site web, intégré à la compilation (en debug, lu dans `static/` à chaque
/// requête : une modification se voit sans recompiler).
#[derive(RustEmbed)]
#[folder = "static/"]
#[exclude = "https/*"]
struct Site;

#[derive(Parser)]
#[command(version, about = "Pitwall LMU: live telemetry in the browser")]
struct Args {
    /// Listening address. Keep 127.0.0.1 behind Cloudflare Tunnel.
    #[arg(long, default_value = "127.0.0.1:50000")]
    adresse: SocketAddr,

    /// Site password. Without this option, it is asked at startup
    /// (and remembered for next time).
    #[arg(long, env = "PITWALL_TOKEN")]
    token: Option<String>,

    /// No Cloudflare tunnel: site only reachable from this PC.
    #[arg(long)]
    no_tunnel: bool,

    /// Set up (or change) the fixed tunnel on your own domain: asks for its
    /// public URL and token, then starts as usual.
    #[arg(long)]
    setup_tunnel: bool,

    /// Use a temporary trycloudflare.com link even if a fixed tunnel is set up.
    #[arg(long)]
    quick_tunnel: bool,

    /// Reads (and sends) per second.
    #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=120))]
    hz: u32,
}

/// Dernier état connu, déjà encodé en JSON (une seule fois pour tous les
/// clients ; `Utf8Bytes` se clone sans copier le texte).
struct Instantane {
    rapide: Utf8Bytes,
    lent: Utf8Bytes,
    /// Change à chaque nouveau message `lent`, pour ne l'envoyer qu'une fois.
    version_lent: u64,
}

/// Ce que l'API locale de LMU nous apprend sur la séance.
struct ApiLmu {
    /// Réponse de `/rest/sessions/weather` (prévisions), ou la raison de l'échec.
    meteo: Result<serde_json::Value, String>,
    /// Durée de la séance en secondes (`endEventTime` de `/rest/watch/sessionInfo`).
    fin_seance: Option<f64>,
    /// État de la voiture (dégâts, usure, énergie…), voir `etat::garage`.
    garage: Option<serde_json::Value>,
    /// Énergie virtuelle des pilotes (`etat::energies_virtuelles`).
    energies: HashMap<String, f64>,
    /// Incidents de la séance (`/rest/watch/getIncidentsList/`), ou la raison
    /// de l'échec.
    incidents: Result<serde_json::Value, String>,
    /// Tracé du circuit (`etat::trace_circuit`) déjà en JSON, servi par
    /// `/trackmap`, et son numéro de version (change avec le tracé).
    trace: Option<Arc<str>>,
    version_trace: u64,
}
type Meteo = Arc<Mutex<ApiLmu>>;

/// Ce qu'on enregistre pendant la séance : chronométrage de toutes les
/// voitures et historique de tes tours (exports CSV).
#[derive(Default)]
struct Enregistrement {
    chrono: Chrono,
    tours: Tours,
}
type Historique = Arc<Mutex<Enregistrement>>;

/// API locale de LMU (celle de l'interface du jeu).
/// `localhost` plutôt que 127.0.0.1 : le jeu peut n'écouter qu'en IPv6 (::1).
const URL_METEO: &str = "http://localhost:6397/rest/sessions/weather";
const URL_SEANCE: &str = "http://localhost:6397/rest/watch/sessionInfo";
const PERIODE_METEO: Duration = Duration::from_secs(30);
/// Tracé du circuit et de la voie des stands (lu avec la météo).
const URL_TRACE: &str = "http://localhost:6397/rest/watch/trackmap";
/// État de la voiture (suspensions, freins, pneus, dégâts) : réponse légère.
const URL_CONDITION: &str = "http://localhost:6397/rest/garage/getVehicleCondition";
/// Écran réparation/ravitaillement (aéro, énergie virtuelle, arrêt au stand,
/// position dans la classe, heure) : réponse lourde, lue moins souvent.
const URL_STAND: &str = "http://localhost:6397/rest/garage/UIScreen/RepairAndRefuel";
/// Énergie virtuelle de chaque pilote, tour par tour (lu comme l'écran du stand).
const URL_USAGE: &str = "http://localhost:6397/rest/strategy/usage";
/// Incidents de la séance (format à confirmer : transmis tel quel au site).
/// Route du jeu : `/rest/watch/getIncidentsList/{minTimeBetweenContacts}` ; le
/// paramètre (s) regroupe sans doute les contacts répétés trop rapprochés.
const URL_INCIDENTS: &str = "http://localhost:6397/rest/watch/getIncidentsList/1";
/// Les incidents sont lus un tour de boucle sur `TOURS_INCIDENTS` (toutes les 4 s).
const TOURS_INCIDENTS: u64 = 2;
const PERIODE_CONDITION: Duration = Duration::from_secs(2);
/// L'écran du stand est lu un tour de boucle sur `TOURS_STAND` (toutes les 6 s).
const TOURS_STAND: u64 = 3;

#[derive(Clone)]
struct AppState {
    etat: watch::Receiver<Arc<Instantane>>,
    api: Meteo,
    historique: Historique,
    token: Option<Arc<str>>,
}

fn main() -> ExitCode {
    let mut args = Args::parse();
    console::activer();
    console::info(format!("Pitwall LMU v{}", env!("CARGO_PKG_VERSION")));
    // Lancé par double-clic (sans --token) : code demandé dans la console
    let lance_a_la_main = args.token.is_none();
    if lance_a_la_main {
        args.token = Some(lanceur::demander_code());
    }
    verifier_plugin();
    // Questions dans la console avant de démarrer quoi que ce soit
    if args.setup_tunnel
        && let Err(e) = lanceur::configurer_tunnel()
    {
        console::erreur(format!("Fixed tunnel not saved: {e:#}"));
    }
    let resultat = tokio::runtime::Runtime::new()
        .context("starting tokio")
        .and_then(|rt| rt.block_on(serveur(args)));
    match resultat {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            console::erreur(format!("{e:#}"));
            // Port déjà pris : le plus souvent, Pitwall tourne déjà dans une autre fenêtre
            if e.chain().any(|c| {
                c.downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::AddrInUse)
            }) {
                console::aide("Pitwall is probably already running: close the other Pitwall window, then try again");
            }
            // Lancé par double-clic : la fenêtre ne doit pas se fermer avant qu'on lise
            if lance_a_la_main {
                lanceur::attendre_entree();
            }
            ExitCode::FAILURE
        }
    }
}

/// Plugin de mémoire partagée rF2 dans le jeu : installé et activé si besoin.
fn verifier_plugin() {
    match plugin::verifier(jeu_lance()) {
        plugin::Etat::Pret => console::ok("rF2 shared memory plugin installed and enabled in LMU"),
        plugin::Etat::Installe { copie, active } => {
            let quoi = match (copie, active) {
                (true, true) => "installed and enabled",
                (true, false) => "installed",
                _ => "enabled",
            };
            console::ok(format!("rF2 shared memory plugin {quoi} in LMU"));
        }
        plugin::Etat::JeuLance => {
            console::attention("rF2 shared memory plugin missing or disabled");
            console::aide("Close Le Mans Ultimate, then restart Pitwall: it will set the plugin up");
        }
        plugin::Etat::Impossible(raison) => {
            console::attention(format!("Cannot set up the rF2 shared memory plugin: {raison}"));
            console::aide(
                "Relaunch PitwallSetup.exe to reinstall the plugin (Le Mans Ultimate must be installed with Steam)",
            );
        }
    }
    // Jeu fermé : un seul conseil ici, pas répété par les autres messages
    if !jeu_lance() {
        console::aide("Start Le Mans Ultimate: Pitwall connects to it automatically, no need to restart");
    }
}

/// Sert un fichier du site intégré.
fn fichier_site(chemin: &str) -> Response {
    let Some(fichier) = Site::get(chemin) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let type_mime = match chemin.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, type_mime)], fichier.data).into_response()
}

/// Page d'accueil, avec la version de Pitwall (celle de Cargo.toml) en bas.
async fn page_index() -> Response {
    let Some(fichier) = Site::get("index.html") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let page = String::from_utf8_lossy(&fichier.data)
        .replace("{{VERSION}}", env!("CARGO_PKG_VERSION"));
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], page).into_response()
}

async fn page_static(Path(chemin): Path<String>) -> Response {
    fichier_site(&chemin)
}

/// Dossier des fonds d'écran, dans le site.
const DOSSIER_FONDS: &str = "img/backgrounds/";

/// Images de `static/img/backgrounds/` (noms de fichiers) pour le menu du site.
async fn liste_fonds() -> Response {
    let mut fonds: Vec<String> = Site::iter()
        .filter_map(|f| f.strip_prefix(DOSSIER_FONDS).map(str::to_owned))
        .filter(|nom| {
            let nom = nom.to_lowercase();
            !nom.contains('/') && [".jpg", ".jpeg", ".png", ".webp"].iter().any(|e| nom.ends_with(e))
        })
        .collect();
    fonds.sort();
    axum::Json(fonds).into_response()
}

async fn serveur(args: Args) -> anyhow::Result<()> {
    anyhow::ensure!(
        Site::get("index.html").is_some(),
        "index.html missing from the embedded site (static/ folder at build time)"
    );
    let token = args.token.clone().unwrap_or_default();

    let vide = etat::hors_ligne(false, false).to_string();
    let (tx, rx) = watch::channel(Arc::new(Instantane {
        rapide: vide.clone().into(),
        lent: vide.into(),
        version_lent: 0,
    }));
    let meteo: Meteo = Arc::new(Mutex::new(ApiLmu {
        meteo: Err("LMU weather API not queried yet".into()),
        fin_seance: None,
        garage: None,
        energies: HashMap::new(),
        incidents: Err("LMU incidents API not queried yet".into()),
        trace: None,
        version_trace: 0,
    }));
    tokio::spawn(boucle_meteo(Arc::clone(&meteo)));
    tokio::spawn(boucle_garage(Arc::clone(&meteo)));
    let api = Arc::clone(&meteo);
    let historique: Historique = Arc::default();
    let historique_lecture = Arc::clone(&historique);

    let hz = args.hz;
    let _lecture = thread::Builder::new()
        .name("lecture".into())
        .spawn(move || boucle_lecture(&tx, hz, &meteo, &historique_lecture))
        .context("starting the reading thread")?;

    let state = AppState {
        etat: rx,
        api,
        historique,
        token: (!token.is_empty()).then(|| Arc::from(token.as_str())),
    };
    if state.token.is_none() {
        console::attention("Empty password: anyone can connect.");
        console::aide("Restart Pitwall and type a password (or leave empty for a random one)");
    }

    let app = Router::new()
        .route("/ws", get(ws_handler))
        .route("/trackmap", get(trackmap_handler))
        .route("/auth", get(auth_handler))
        .route("/backgrounds", get(liste_fonds))
        .route("/export/laps.csv", get(export_tours))
        .route("/export/cars.csv", get(export_voitures))
        .route("/", get(page_index))
        .route("/static/{*chemin}", get(page_static))
        // Le navigateur revérifie la page à chaque chargement : une modification
        // de index.html, index.css ou script.js est visible tout de suite.
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        ))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(args.adresse)
        .await
        .with_context(|| format!("listening on {}", args.adresse))?
        // Pas d'algorithme de Nagle : les petits messages partent tout de suite.
        .tap_io(|tcp| {
            if let Err(e) = tcp.set_nodelay(true) {
                console::attention(format!("Cannot set TCP_NODELAY: {e}"));
            }
        });
    console::ok(format!("Server started ({hz} Hz): http://{}/", args.adresse));

    // Tunnel Cloudflare : lien public à donner aux amis, avec le code d'accès
    let _tunnel = if args.no_tunnel {
        None
    } else {
        let fixe = if args.quick_tunnel {
            None
        } else {
            lanceur::tunnel_fixe()
        };
        console::info(match &fixe {
            Some(f) => format!("Opening Cloudflare tunnel ({})...", f.url),
            None => "Opening Cloudflare tunnel (temporary link)...".to_owned(),
        });
        // Attente de l'adresse (jusqu'à 30 s) hors des fils de tokio
        let adresse = args.adresse;
        let tunnel = tokio::task::spawn_blocking(move || lanceur::lancer_tunnel(adresse, fixe.as_ref()))
            .await
            .context("starting the tunnel")?;
        match tunnel {
            Ok((tunnel, Some(url))) => {
                console::ok("Cloudflare tunnel open");
                if lanceur::copier(&url) {
                    console::info("Link copied to clipboard");
                }
                console::valeurs(&[("Link", url.as_str()), ("Password", token.as_str())]);
                Some(tunnel)
            }
            Ok((tunnel, None)) => {
                console::attention("Tunnel not ready after 30 s (no internet? wrong token?): local access only for now.");
                console::aide("Check your internet connection, or run \"pitwall --setup-tunnel\" to enter the tunnel token again");
                Some(tunnel)
            }
            Err(e) => {
                console::attention(format!("Tunnel failed: {e:#}. Local access only."));
                console::aide("Relaunch PitwallSetup.exe if cloudflared.exe is missing, or check your internet connection");
                None
            }
        }
    };
    axum::serve(listener, app).await?;
    Ok(())
}

// ───────────────────────────── Lecture du jeu ─────────────────────────────

/// Interroge l'API de LMU (prévisions et durée de la séance) toutes les
/// `PERIODE_METEO`. Elles ne changent qu'avec la séance : inutile d'aller plus vite.
async fn boucle_meteo(meteo: Meteo) {
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(5)).build() {
        Ok(c) => c,
        Err(e) => {
            console::erreur(format!("Cannot create HTTP client, no weather forecast: {e}"));
            return;
        }
    };
    let mut intervalle = tokio::time::interval(PERIODE_METEO);
    // Dernier état affiché dans le terminal : on ne l'écrit que quand il change.
    let mut dernier_etat: Option<Result<(), String>> = None;
    loop {
        intervalle.tick().await;
        let lire = |url: &'static str| {
            let client = client.clone();
            async move {
                let octets = client.get(url).send().await?.error_for_status()?.bytes().await?;
                anyhow::Ok(serde_json::from_slice::<serde_json::Value>(&octets)?)
            }
        };
        let reponse = lire(URL_METEO)
            .await
            .map_err(|e| format!("LMU weather API ({URL_METEO}) : {e:#}"));
        let fin_seance = lire(URL_SEANCE)
            .await
            .ok()
            .and_then(|info| info.get("endEventTime")?.as_f64())
            .filter(|&fin| fin > 0.0);

        let etat = reponse.as_ref().map(|_| ()).map_err(Clone::clone);
        if dernier_etat.as_ref() != Some(&etat) {
            match &etat {
                Ok(()) => console::ok("LMU weather API: forecast available"),
                Err(e) => {
                    if jeu_lance() {
                        console::attention(format!("Weather forecast unavailable: {e}"));
                        console::aide("Wait for the game menus to load: LMU's local API starts with them");
                    } else {
                        console::attention(format!(
                            "Weather forecast unavailable (normal: Le Mans Ultimate is not launched): {e}"
                        ));
                    }
                }
            }
            dernier_etat = Some(etat);
        }
        // Tracé : on garde l'ancien si le jeu ne répond pas (il ne change qu'avec le circuit)
        let trace = lire(URL_TRACE)
            .await
            .ok()
            .and_then(|t| etat::trace_circuit(&t))
            .map(|t| Arc::<str>::from(t.to_string()));

        let mut api = meteo.lock().unwrap();
        api.meteo = reponse;
        api.fin_seance = fin_seance;
        if let Some(trace) = trace
            && api.trace.as_deref() != Some(&*trace)
        {
            api.trace = Some(trace);
            api.version_trace += 1;
        }
    }
}

/// Lit l'état de la voiture dans l'API de LMU (voir `etat::garage`).
async fn boucle_garage(api: Meteo) {
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(2)).build() {
        Ok(c) => c,
        Err(e) => {
            console::erreur(format!("Cannot create HTTP client, no car status: {e}"));
            return;
        }
    };
    let lire = |url: &'static str| {
        let client = client.clone();
        async move {
            let octets = client.get(url).send().await?.error_for_status()?.bytes().await?;
            anyhow::Ok(serde_json::from_slice::<serde_json::Value>(&octets)?)
        }
    };
    let mut intervalle = tokio::time::interval(PERIODE_CONDITION);
    let mut stand: Option<serde_json::Value> = None;
    let mut energies = HashMap::new();
    let mut incidents: Result<serde_json::Value, String> =
        Err("LMU incidents API not queried yet".into());
    let mut joignable: Option<bool> = None;
    for tour in 0u64.. {
        intervalle.tick().await;
        let condition = lire(URL_CONDITION).await.ok();
        if tour % TOURS_STAND == 0 {
            stand = lire(URL_STAND).await.ok();
            energies = lire(URL_USAGE)
                .await
                .map(|u| etat::energies_virtuelles(&u))
                .unwrap_or_default();
        }
        if tour % TOURS_INCIDENTS == 0 {
            incidents = lire(URL_INCIDENTS)
                .await
                .map(etat::derniers_incidents)
                .map_err(|e| format!("LMU incidents API ({URL_INCIDENTS}) : {e:#}"));
        }
        // On n'interroge l'écran du stand que quand le jeu répond ; sinon on
        // ne garde pas une vieille réponse.
        if condition.is_none() {
            stand = None;
            energies.clear();
        }

        let ok = condition.is_some() || stand.is_some();
        if joignable != Some(ok) {
            if ok {
                console::ok("LMU API: car status available");
            } else {
                console::attention("LMU API: car status unavailable (not on track?)");
                console::aide("Normal outside a session: join a session and get in the car");
            }
            joignable = Some(ok);
        }
        let mut etat_api = api.lock().unwrap();
        etat_api.garage = etat::garage(condition.as_ref(), stand.as_ref());
        etat_api.energies.clone_from(&energies);
        etat_api.incidents.clone_from(&incidents);
    }
}

fn boucle_lecture(
    tx: &watch::Sender<Arc<Instantane>>,
    hz: u32,
    meteo: &Meteo,
    historique: &Historique,
) {
    const VERIF_PROCESSUS: Duration = Duration::from_secs(2);
    const REESSAI_MEMOIRE: Duration = Duration::from_secs(5);

    let periode = Duration::from_secs_f64(1.0 / f64::from(hz));
    let ticks_lent = u64::from((hz / 2).max(1)); // message `lent` à ~2 Hz

    let mut info: Option<SimInfoAPI> = None;
    let mut dernier_essai_memoire: Option<Instant> = None;
    let mut erreur_memoire = String::new();
    // Plugin rF2 vu en marche dans le jeu (None : pas encore signalé) et depuis
    // quand le jeu tourne sans lui
    let mut plugin_signale: Option<bool> = None;
    let mut sans_plugin_depuis: Option<Instant> = None;
    // Mémoire propre à LMU (réglages TC/ABS…) : créée par le jeu, absente tant
    // qu'il ne tourne pas. Facultative : sans elle, le reste marche.
    let mut lmu: Option<MemoireLmu> = None;
    let mut dernier_essai_lmu: Option<Instant> = None;
    let mut erreur_lmu = String::new();
    let mut jeu = false;
    let mut derniere_verif: Option<Instant> = None;
    let mut suivi = Suivi::default();
    let mut lent = Utf8Bytes::from_static("{}");
    let mut version_lent = 0u64;
    let mut prochain = Instant::now();

    for tick in 0u64.. {
        let maintenant = Instant::now();
        if info.is_none() && dernier_essai_memoire.is_none_or(|t| t.elapsed() >= REESSAI_MEMOIRE) {
            dernier_essai_memoire = Some(maintenant);
            match SimInfoAPI::new() {
                Ok(i) => {
                    console::ok("Game shared memory open (telemetry)");
                    info = Some(i);
                }
                // Une seule fois par erreur, pas toutes les 5 s
                Err(e) => {
                    let texte = e.to_string();
                    if texte != erreur_memoire {
                        console::attention(format!("Game shared memory unavailable (is the game running?): {texte}"));
                        if jeu_lance() {
                            console::aide(
                                "LMU is running without the rF2 plugin: close it, relaunch PitwallSetup.exe \
                                 (or restart Pitwall), then start LMU",
                            );
                        }
                        erreur_memoire = texte;
                    }
                }
            }
        }
        if derniere_verif.is_none_or(|t| t.elapsed() >= VERIF_PROCESSUS) {
            derniere_verif = Some(maintenant);
            let avant = jeu;
            jeu = jeu_lance();
            // Signalé quand on le voit démarrer (ou déjà lancé au démarrage de Pitwall)
            if jeu && !avant {
                console::ok("LMU launched");
            }
            // Le jeu fermé, sa mémoire disparaît : on la rouvrira au prochain lancement.
            if !jeu {
                lmu = None;
            }
        }
        if jeu && lmu.is_none() && dernier_essai_lmu.is_none_or(|t| t.elapsed() >= REESSAI_MEMOIRE) {
            dernier_essai_lmu = Some(maintenant);
            match MemoireLmu::ouvrir() {
                Ok(m) => {
                    console::ok("LMU shared memory open (TC/ABS settings)");
                    erreur_lmu.clear();
                    lmu = Some(m);
                }
                Err(e) => {
                    // Une seule fois par erreur, pas toutes les 5 s
                    let texte = e.to_string();
                    if texte != erreur_lmu {
                        console::attention(format!("LMU shared memory unavailable: {texte}"));
                        console::aide("Normal while LMU is starting; if it lasts, update Le Mans Ultimate (TC/ABS settings need a recent version)");
                        erreur_lmu = texte;
                    }
                }
            }
        }

        let envoyer_lent = tick % ticks_lent == 0;
        let (rapide, nouveau_lent) = match &info {
            Some(info) => {
                let d = Donnees::lire(info);
                let plugin = version_check(d.e()).1;
                // Jeu lancé mais pas de télémétrie : le plugin n'est pas chargé.
                // On laisse au jeu le temps de démarrer avant de le signaler.
                if plugin {
                    sans_plugin_depuis = None;
                    if plugin_signale != Some(true) {
                        console::ok("rF2 shared memory plugin running in the game");
                        plugin_signale = Some(true);
                    }
                } else if jeu {
                    let depuis = *sans_plugin_depuis.get_or_insert(maintenant);
                    if depuis.elapsed() >= Duration::from_secs(60) && plugin_signale != Some(false) {
                        console::attention(
                            "LMU is running but the rF2 shared memory plugin is not: no telemetry",
                        );
                        console::aide(
                            "rF2 shared memory plugin is not set up: close LMU, relaunch PitwallSetup.exe \
                             (or restart Pitwall), then start LMU",
                        );
                        plugin_signale = Some(false);
                    }
                } else {
                    sans_plugin_depuis = None;
                }
                let lecture_lmu = match (lmu.as_mut(), d.t()) {
                    (Some(m), Some(t)) => {
                        let nom = t.mVehicleName;
                        m.lire(Joueur { id: t.mID, nom_vehicule: &nom }).ok_or_else(|| {
                            format!(
                                "car \"{}\" not found in LMU shared memory",
                                cbytestring(&nom)
                            )
                        })
                    }
                    (None, _) if erreur_lmu.is_empty() => Err("LMU shared memory not opened yet".to_owned()),
                    (None, _) => Err(format!("LMU shared memory unavailable: {erreur_lmu}")),
                    (Some(_), None) => Err("no player car".to_owned()),
                };
                // Chronométrage de toutes les voitures et historique de tes tours
                let mut h = historique.lock().unwrap();
                // Modèle et gommes de chaque voiture (mémoire de LMU) : chronométrage
                // (relais) et classement (colonnes Model et Tyres)
                let voitures_lmu = lmu.as_mut().map(MemoireLmu::voitures).unwrap_or_default();
                h.chrono.maj(&d, &voitures_lmu);
                let invalide = lecture_lmu.as_ref().ok().map(|l| l.course.tour_invalide);
                h.tours.maj(&d, invalide, || {
                    let api = meteo.lock().unwrap();
                    api.garage.as_ref()?.get("virtualEnergy")?.as_f64()
                });
                let mut rapide = etat::rapide(&d, jeu, plugin, &mut suivi, lecture_lmu.as_ref().ok());
                // Raison affichée sur le site quand les réglages manquent
                if let Err(raison) = &lecture_lmu {
                    rapide["electronicsInfo"] = raison.as_str().into();
                }
                let lent = envoyer_lent.then(|| {
                    let api = meteo.lock().unwrap();
                    let mut lent = etat::lent(
                        &d,
                        api.meteo.as_ref().map_err(String::as_str),
                        api.fin_seance,
                        api.garage.as_ref(),
                        &api.energies,
                        &voitures_lmu,
                        api.incidents.as_ref().map_err(String::as_str),
                        &h.chrono,
                    );
                    // Perte de vie moyenne par tour de chaque pneu (Tire Data)
                    lent["tyreDegradation"] = h.tours.degradation();
                    // Le site recharge `/trackmap` quand ce numéro change
                    if api.trace.is_some() {
                        lent["trackMapVersion"] = api.version_trace.into();
                    }
                    lent
                });
                (rapide, lent)
            }
            None => (etat::hors_ligne(jeu, false), None),
        };
        if let Some(l) = nouveau_lent {
            lent = l.to_string().into();
            version_lent += 1;
        }
        tx.send_replace(Arc::new(Instantane {
            rapide: rapide.to_string().into(),
            lent: lent.clone(),
            version_lent,
        }));

        // Cadence fixe ; si on a pris du retard, on repart de maintenant.
        prochain += periode;
        let maintenant = Instant::now();
        if prochain > maintenant {
            thread::sleep(prochain - maintenant);
        } else {
            prochain = maintenant;
        }
    }
}

// ───────────────────────────── WebSocket ─────────────────────────────

async fn ws_handler(
    ws: WebSocketUpgrade,
    Query(params): Query<HashMap<String, String>>,
    State(state): State<AppState>,
) -> Response {
    if !jeton_valide(&state, &params) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    ws.on_upgrade(move |socket| client(socket, state.etat))
}

/// Le jeton de la requête est-il le bon ? (toujours oui sans `--token`)
fn jeton_valide(state: &AppState, params: &HashMap<String, String>) -> bool {
    state
        .token
        .as_deref()
        .is_none_or(|attendu| params.get("token").map(String::as_str) == Some(attendu))
}

/// Vérifie un jeton saisi sur le site : 204 s'il est bon, 401 sinon.
/// (Un refus de `/ws` n'est pas visible par la page, d'où cette route.)
async fn auth_handler(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<AppState>,
) -> StatusCode {
    if jeton_valide(&state, &params) {
        StatusCode::NO_CONTENT
    } else {
        // Ralentit qui essaierait des jetons au hasard
        tokio::time::sleep(Duration::from_millis(500)).await;
        StatusCode::UNAUTHORIZED
    }
}

/// Fichier CSV à télécharger (`Content-Disposition: attachment`).
fn reponse_csv(nom: &str, contenu: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_owned()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nom}\"")),
        ],
        contenu,
    )
        .into_response()
}

/// Tes tours en détail, depuis le début de la séance.
async fn export_tours(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<AppState>,
) -> Response {
    if !jeton_valide(&state, &params) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let csv = state.historique.lock().unwrap().tours.csv();
    reponse_csv("pitwall-my-laps.csv", csv)
}

/// Les tours de toutes les voitures.
async fn export_voitures(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<AppState>,
) -> Response {
    if !jeton_valide(&state, &params) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let csv = tours::csv_voitures(&state.historique.lock().unwrap().chrono);
    reponse_csv("pitwall-all-cars.csv", csv)
}

/// Tracé du circuit pour la carte de Session Data (même jeton que `/ws`).
async fn trackmap_handler(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<AppState>,
) -> Response {
    if !jeton_valide(&state, &params) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let trace = state.api.lock().unwrap().trace.clone();
    match trace {
        Some(t) => ([(header::CONTENT_TYPE, "application/json")], t.to_string()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Envoie l'état à un navigateur jusqu'à ce qu'il se déconnecte.
async fn client(mut socket: WebSocket, mut etat: watch::Receiver<Arc<Instantane>>) {
    let mut version_lent_envoyee = None;
    loop {
        let snap = etat.borrow_and_update().clone();
        if version_lent_envoyee != Some(snap.version_lent) {
            if socket.send(Message::Text(snap.lent.clone())).await.is_err() {
                return;
            }
            version_lent_envoyee = Some(snap.version_lent);
        }
        if socket.send(Message::Text(snap.rapide.clone())).await.is_err() {
            return;
        }

        // Attend le prochain état, tout en lisant ce que le navigateur envoie
        // (sinon on ne verrait pas la déconnexion).
        loop {
            tokio::select! {
                r = etat.changed() => {
                    if r.is_err() {
                        return;
                    }
                    break;
                }
                msg = socket.recv() => match msg {
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => {}
                },
            }
        }
    }
}
