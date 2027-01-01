window.addEventListener("DOMContentLoaded", function () {
    showPage("global");
    // L'en-tête est fixe : on décale la page de sa hauteur, qui change avec
    // la largeur de l'écran (téléphone, rotation) et les encadrés d'écart
    const header = document.querySelector(".fixed-head");
    if (header) {
        const decaler = () => { document.body.style.marginTop = header.offsetHeight + "px"; };
        decaler();
        new ResizeObserver(decaler).observe(header);
    }
});

function showPage(name) {
    document.querySelectorAll('.page-section').forEach(section => {
    section.style.display = 'none';
    });
    const activePage = document.getElementById("page_" + name);
    
    if (activePage) {
        if (name === 'car') {
            activePage.style.display = 'flex';
        } else {
            activePage.style.display = 'block';
        }
    }

    document.querySelectorAll('.page-button').forEach(btn => {
    btn.classList.remove('active-button');
    });
    const activeBtn = document.getElementById("btn_" + name);
    if (activeBtn) activeBtn.classList.add('active-button');
}

// ----------------------- Fond d'écran --------------------------- //
// Images de static/img/backgrounds, choisies dans le menu « Background » ;
// le choix est mémorisé dans le navigateur. L'image est assombrie pour que
// le texte reste lisible.
// Fonds unis ("uni:…") et images ; Uni Black par défaut.
const FONDS_UNIS = { "uni:black": "#111", "uni:white": "#f2f2f2" };
const FOND_DEFAUT = "uni:black";

function appliquerFond(choix) {
    const uni = FONDS_UNIS[choix];
    document.body.style.backgroundColor = uni ?? "";
    document.body.style.backgroundImage = uni || !choix
        ? "none"
        : `linear-gradient(rgba(0, 0, 0, 0.55), rgba(0, 0, 0, 0.55)), url("/static/img/backgrounds/${encodeURIComponent(choix)}")`;
}

async function chargerFonds() {
    const menu = document.getElementById("bg_select");
    if (!menu) return;
    const choisi = localStorage.getItem("pitwallBackground") || FOND_DEFAUT;
    let fonds = [];
    try {
        const reponse = await fetch("/backgrounds", { cache: "no-store" });
        if (reponse.ok) fonds = await reponse.json();
    } catch { /* serveur injoignable : pas de fond */ }
    for (const fichier of fonds) {
        const option = document.createElement("option");
        option.value = fichier;
        // "le-mans_nuit.jpg" → "le mans nuit"
        option.textContent = fichier.replace(/\.[^.]+$/, "").replace(/[-_]+/g, " ");
        menu.appendChild(option);
    }
    // Image supprimée depuis : on revient au fond par défaut
    const valide = choisi in FONDS_UNIS || fonds.includes(choisi) ? choisi : FOND_DEFAUT;
    menu.value = valide;
    appliquerFond(valide);
    menu.addEventListener("change", () => {
        localStorage.setItem("pitwallBackground", menu.value);
        appliquerFond(menu.value);
    });
}
chargerFonds();

// ----------------------- Connexion WebSocket --------------------------- //
// Le serveur pousse deux types de messages (rapide ~20 Hz, lent ~2 Hz) qu'on
// fusionne dans `etat`. L'affichage est mis à jour au plus une fois par image.
const etat = {};
let etatModifie = false;

// ----------------------- Jeton d'accès --------------------------- //
// Choisi par celui qui fait tourner le serveur. Pris dans l'URL (?token=…) ou
// saisi dans la fenêtre d'accès, puis mémorisé dans le navigateur.
let jeton = new URLSearchParams(location.search).get("token")
    ?? localStorage.getItem("pitwallToken") ?? "";
const avecJeton = (chemin) => `${chemin}?token=${encodeURIComponent(jeton)}`;

// 204 : bon jeton, 401 : mauvais ; autre réponse ou erreur : serveur injoignable
async function verifierJeton(candidat) {
    const reponse = await fetch(`/auth?token=${encodeURIComponent(candidat)}`, { cache: "no-store" });
    if (reponse.status === 401) return false;
    if (!reponse.ok) throw new Error(`HTTP ${reponse.status}`);
    return true;
}

function demanderJeton(message = "") {
    const fenetre = document.getElementById("token_overlay");
    const champ = document.getElementById("token_input");
    const erreur = document.getElementById("token_error");
    fenetre.hidden = false;
    erreur.textContent = message;
    champ.value = "";
    champ.focus();
}

document.getElementById("token_form")?.addEventListener("submit", async (evt) => {
    evt.preventDefault();
    const candidat = document.getElementById("token_input").value.trim();
    const erreur = document.getElementById("token_error");
    if (!candidat) return;
    erreur.textContent = "Checking…";
    try {
        if (!(await verifierJeton(candidat))) {
            demanderJeton("Wrong access code");
            return;
        }
    } catch {
        erreur.textContent = "Server unreachable, try again";
        return;
    }
    jeton = candidat;
    localStorage.setItem("pitwallToken", jeton);
    // Retire le jeton de la barre d'adresse (il reste mémorisé)
    history.replaceState(null, "", location.pathname);
    document.getElementById("token_overlay").hidden = true;
    connecter();
});

// Au chargement : vérifie le jeton connu avant de se connecter
async function demarrer() {
    try {
        if (!(await verifierJeton(jeton))) {
            localStorage.removeItem("pitwallToken");
            demanderJeton(jeton ? "Access code expired or wrong" : "");
            return;
        }
    } catch {
        // Serveur injoignable : on tente quand même, la reconnexion s'en chargera
    }
    if (jeton) localStorage.setItem("pitwallToken", jeton);
    history.replaceState(null, "", location.pathname);
    connecter();
}

function connecter() {
    const protocole = location.protocol === "https:" ? "wss" : "ws";
    const ws = new WebSocket(`${protocole}://${location.host}${avecJeton("/ws")}`);
    let recu = false;

    ws.onmessage = (evt) => {
        recu = true;
        Object.assign(etat, JSON.parse(evt.data));
        etatModifie = true;
    };
    ws.onclose = async () => {
        afficherDeconnexion();
        // Fermée sans rien recevoir : peut-être que le jeton a changé (serveur relancé)
        if (!recu) {
            try {
                if (!(await verifierJeton(jeton))) {
                    localStorage.removeItem("pitwallToken");
                    demanderJeton("The access code has changed");
                    return;
                }
            } catch { /* serveur injoignable : on réessaie */ }
        }
        setTimeout(connecter, 1000);
    };
}

function afficherDeconnexion() {
    const flagElement = document.getElementById("flagDisplay");
    const flagBox = document.querySelector(".flag-box");
    if (flagElement) {
        flagElement.textContent = "Connection to the server lost, reconnecting…";
        flagElement.style.color = "red";
    }
    if (flagBox) flagBox.style.backgroundColor = "lightgray";
    if (typeof mobileDeconnecte === "function") mobileDeconnecte();
}

function boucleAffichage() {
    if (etatModifie) {
        etatModifie = false;
        try {
            updateData(etat);
        } catch (err) {
            console.error("Error while displaying data:", err);
        }
    }
    requestAnimationFrame(boucleAffichage);
}

demarrer();
requestAnimationFrame(boucleAffichage);

// Échappe un texte avant de l'insérer avec innerHTML : les noms de pilotes
// viennent des autres joueurs, ils pourraient contenir du HTML ou un script.
function esc(texte) {
    return String(texte ?? "")
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;")
        .replaceAll("'", "&#39;");
}

function updateData(data){
    // Interface téléphone (mobile.js), si l'écran est étroit
    if (typeof majMobile === "function") majMobile(data);
    // All pages
    majChampCapacite(data);
    fetchCurrentFlag(data);
    fetchBasicRaceInfo(data);
    fetchIncidents(data);
    updateTrackMap(data);
    fetchStrategy(data);
    fetchWeather_Status(data);
    fetchWind_Status(data);
    fetchForecast(data);

    // Sans voiture en piste, il n'y a pas de télémétrie à afficher.
    if (data.RF2_running !== "True" || data.pluginInjected !== "True" || data.inCar !== true) {
        document.querySelector(".car_in_front").innerHTML = "";
        document.querySelector(".car_behind").innerHTML = "";
        return;
    }

    fetchWarnCarInFront(data);
    fetchWarnCarBehind(data);
    // Page 1
    fetchRace_Status(data);
    fetchSectorTimes(data);
    fetchLeaderboard(data);
    updateLapGraph(data);
    // Page 2
    fetchCar_Infos(data);
    fetchCar_Data(data);
    fetchBrakes_Data(data);
    updateBrakeGraph(data);
    updateForceGraph(data);
    // Page 3
    updateDriverGraph(data);
    // Page 4
    fetchTire_Data(data);
}

// ----------------------- Warn Cars Around --------------------------- //
// Message court : "P3 GT3 · 270m · ~14s · 2 cars"
// (position dans la catégorie, catégorie, distance de la plus proche, temps
// estimé avant de se rejoindre d'après les rythmes au tour, nombre de voitures)
function messageTrafic(position, categorie, distance, nombre, rattrapage) {
    const morceaux = [
        `${typeof position === "number" ? `P${position} ` : ""}${categorie ?? ""}`.trim(),
        `${Math.round(distance)}m`,
        typeof rattrapage === "number" ? `~${rattrapage < 60 ? `${Math.round(rattrapage)}s` : duree(rattrapage)}` : "",
        `${nombre} car${nombre > 1 ? "s" : ""}`,
    ];
    return morceaux.filter(Boolean).join(" · ");
}

// Position dans sa catégorie d'une voiture, retrouvée dans le classement par le
// nom du véhicule (secours si le serveur ne l'a pas envoyée).
function positionDansCategorie(data, vehicule, envoyee) {
    if (typeof envoyee === "number") return envoyee;
    const classement = data.leaderboard ?? [];
    const voiture = classement.find(l => l.vehicle === vehicule);
    if (!voiture) return null;
    return classement.filter(l => l.category === voiture.category && l.place <= voiture.place).length;
}

function afficherAlerte(selecteur, classe, active, message) {
    const container = document.querySelector(selecteur);
    container.innerHTML = "";
    if (!active) return;
    const alertBox = document.createElement("div");
    alertBox.className = classe;
    alertBox.textContent = message;
    container.appendChild(alertBox);
}

function fetchWarnCarInFront(data) {
    const active = data.warn_infront === "True";
    afficherAlerte(".car_in_front", "car-warning-box-in-front", active, active && messageTrafic(
        positionDansCategorie(data, data.veih_clother_infront, data.class_pos_infront), data.cat_clother_infront, data.max_dist_infront, data.nbr_veih_infront, data.catch_infront));
}

function fetchWarnCarBehind(data) {
    const active = data.warn_behind === "True";
    afficherAlerte(".car_behind", "car-warning-box-behind", active, active && messageTrafic(
        positionDansCategorie(data, data.veih_clother_behind, data.class_pos_behind), data.cat_clother_behind, data.max_dist_behind, data.nbr_veih_behind, data.catch_behind));
}

// ----------------------- Display Flag --------------------------- //
async function fetchCurrentFlag(data) {
    const flagElement = document.getElementById("flagDisplay");
    const flagBox = document.querySelector(".flag-box");

    if (data.RF2_running !== "True" || data.pluginInjected !== "True") {
        flagElement.textContent = "LMU not running or Shared Memory Plugin not/badly injected";
        flagElement.style.color = "red";
        flagBox.style.backgroundColor = "lightgray";
        return;
    }

    const flag = data.currentFlag ?? "NOTHING";
    flagElement.textContent = `${flag}`;

    switch (flag) {
        case "GREEN":
        flagElement.style.color = "white";
        flagBox.style.backgroundColor = "green";
        break;
        case "BLUE":
        flagElement.style.color = "white";
        flagBox.style.backgroundColor = "blue";
        break;
        case "FCY":
        flagElement.style.color = "black";
        flagBox.style.backgroundColor = "yellow";
        break;
        case "STOPPED":
        flagElement.style.color = "white";
        flagBox.style.backgroundColor = "red";
        break;
        case "CHEQUERED":
        flagElement.style.color = "white";
        flagBox.style.backgroundColor = "black";
        break;
        case "DSQ":
        flagElement.style.color = "black";
        flagBox.style.backgroundColor = "white";
        break;
        case "NOTHING":
        flagElement.style.color = "black";
        flagBox.style.backgroundColor = "magenta";
        break;
        default:
        flagElement.style.color = "black";
        flagBox.style.backgroundColor = "gray";
        break;
    }
}

// ----------------------- Global Page --------------------------- //
async function fetchBasicRaceInfo(data) {
    if (data.RF2_running !== "True") {
        document.getElementById("basic_race_info").innerHTML = `
        <div><strong>Please, launch LMU</strong></div><br>
        `;
        return;
    }
    const lmu = data.lmu ?? {};
    const restant = typeof lmu.sessionTimeRemaining === "number" ? duree(lmu.sessionTimeRemaining) : "-";

    // Limites de piste : "3 / 6 pts" (points / points pour une pénalité)
    let limites = "-";
    if (typeof lmu.trackLimitPoints === "number") {
        limites = typeof lmu.trackLimitPointsPerPenalty === "number"
            ? `${lmu.trackLimitPoints} / ${lmu.trackLimitPointsPerPenalty} pts`
            : `${lmu.trackLimitPoints} pts`;
    }
    const penalites = typeof data.penalties === "number" ? data.penalties : "-";
    const alerte = (cond) => (cond ? ' class="info-alert"' : "");

    document.getElementById("basic_race_info").innerHTML = `
        <div><strong>Current Session:</strong> ${esc(data.sessionType ?? "N/A")}</div>
        <div><strong>Time Remaining:</strong> ${restant}</div>
        <div><strong>Track Name:</strong> ${esc(data.trackName ?? "N/A")}</div>
        <div><strong>Vehicule Name:</strong> ${esc(data.vehicleName ?? "N/A")}</div>
        <div><strong>Driver Name:</strong> ${esc(data.driverName ?? "N/A")}</div>
        <div><strong>Track Limits:</strong> <span${alerte(lmu.trackLimitPoints > 0)}>${limites}</span></div>
        <div><strong>Penalties:</strong> <span${alerte(penalites > 0)}>${penalites}</span></div>
    `;
}

async function fetchRace_Status(data) {
    const delta = data.last_lap - data.best_lap;
    let deltaColor = "gray";
    if (delta < 0) deltaColor = "rgb(0, 170, 0)";
    else if (delta > 0) deltaColor = "rgb(170, 0, 0)";
    let bestLapDisplay = typeof data.best_lap === "number" ? `${data.best_lap.toFixed(3)} s` : `${data.best_lap}`;
    let lastLapDisplay = typeof data.last_lap === "number" ? `${data.last_lap.toFixed(3)} s` : `${data.last_lap}`;
    let deltaDisplay = typeof data.delta_last_lap === "number"
        ? `<span style="color:${deltaColor}">${data.delta_last_lap.toFixed(3)} s</span>`
        : `<span>${data.delta_last_lap}</span>`;


    // Delta en direct avec le meilleur tour (mémoire LMU)
    const lmu = data.lmu ?? {};
    let deltaDirect = "-";
    if (typeof lmu.deltaBest === "number") {
        const d = lmu.deltaBest;
        const couleur = d < 0 ? "rgb(0, 200, 0)" : d > 0 ? "rgb(220, 50, 50)" : "gray";
        deltaDirect = `<span class="live-delta" style="color:${couleur}">${d > 0 ? "+" : ""}${d.toFixed(3)} s</span>`;
    }
    const invalide = lmu.lapInvalidated
        ? `<div class="lap-invalidated">LAP INVALIDATED</div>` : "";

    document.getElementById("race_status").innerHTML = `
        ${invalide}
        <strong>Live Delta:</strong> ${deltaDirect}<br>
        <strong>Lap:</strong> ${data.lap}/${data.total_laps}<br>
        <strong>Position:</strong> ${data.position}<br>
        <strong>Best Lap:</strong> ${bestLapDisplay}<br>
        <strong>Last Lap:</strong> ${lastLapDisplay}<br>
        <strong>Delta Last Lap:</strong> ${deltaDisplay}<br>
    `;
}

async function fetchSectorTimes(data) {
    const sectors = [
        { name: "Sector 1", current: data.sector1, best: data.best_sector1 },
        { name: "Sector 2", current: data.sector2, best: data.best_sector2 },
        { name: "Sector 3", current: data.sector3, best: data.best_sector3 }
    ];

    let html = "<table><tr><th>Sector</th><th>Time</th></tr>";

    sectors.forEach((s) => {
        // "-" : secteur pas encore chronométré
        if (typeof s.current !== "number") {
        html += `<tr><td>${s.name}</td><td style="color:gray">-</td></tr>`;
        return;
        }

        let color = "gold";
        if (typeof s.best === "number") {
        if (s.current < s.best) color = "purple";
        else if (s.current === s.best) color = "green";
        }
        html += `<tr><td>${s.name}</td><td style="color:${color}">${s.current.toFixed(3)} s</td></tr>`;
    });

    html += "</table>";
    document.getElementById("sectorTable").innerHTML = html;
}


let dernierClassement = null;

// Énergie virtuelle restante (%) : chiffre + petite barre, rouge sous 10 %,
// orange sous 25 %. "-" pour les voitures qui n'en ont pas (LMP2, LMP3).
function energieVirtuelle(ve) {
    if (typeof ve !== "number") return "-";
    const couleur = ve < 10 ? "#e74c3c" : ve < 25 ? "#f5a623" : "#4a90d9";
    return `<div class="ve-cell">
        <span>${ve}%</span>
        <div class="ve-bar"><div style="width:${Math.max(0, Math.min(100, ve))}%; background-color:${couleur}"></div></div>
    </div>`;
}

// Couleur de fond d'une ligne du classement selon la catégorie de la voiture.
// Le nom de classe du jeu varie ("Hyper", "LMP2_ELMS"…) : on cherche un morceau.
function classeCategorie(categorie) {
    const c = String(categorie ?? "").toUpperCase();
    if (c.includes("HYPER")) return "lb-hyper";
    if (c.includes("LMP2")) return "lb-lmp2"; // WEC et ELMS
    if (c.includes("GT3")) return "lb-gt3";
    if (c.includes("GTE")) return "lb-gte";
    if (c.includes("INNOV")) return "lb-innovative";
    return "";
}

// Écarts en secondes avec la voiture devant et derrière (mémoire LMU) :
// sur la piste, et au classement (place devant / derrière).
function afficherEcarts(data) {
    const el = document.getElementById("leaderboard_gaps");
    if (!el) return;
    const lmu = data.lmu ?? {};
    const ecart = (x, signe) => (typeof x === "number" ? `${signe}${x.toFixed(2)} s` : "-");
    el.innerHTML = `
        <div><span class="gap-label">Car ahead (track)</span> ${ecart(lmu.gapCarAhead, "-")}</div>
        <div><span class="gap-label">Car behind (track)</span> ${ecart(lmu.gapCarBehind, "+")}</div>
        <div><span class="gap-label">Position ahead</span> ${ecart(lmu.gapPlaceAhead, "-")}</div>
        <div><span class="gap-label">Position behind</span> ${ecart(lmu.gapPlaceBehind, "+")}</div>
    `;
}

// Temps au tour : 1:42.315 (ou 42.315 sous la minute)
function tempsTour(t) {
    if (typeof t !== "number" || t <= 0) return "-";
    const min = Math.floor(t / 60), sec = t - min * 60;
    return min > 0 ? `${min}:${sec.toFixed(3).padStart(6, "0")}` : sec.toFixed(3);
}

// Dernier tour : violet = meilleur de la catégorie, vert = record personnel
function dernierTour(d, meilleursParClasse) {
    if (typeof d.lastLap !== "number") return "-";
    const egal = (a, b) => typeof b === "number" && Math.abs(a - b) < 0.0005;
    const classe = egal(d.lastLap, meilleursParClasse[d.category]) ? "lap-class-best"
        : egal(d.lastLap, d.bestLap) ? "lap-personal-best" : "";
    return `<span class="${classe}">${tempsTour(d.lastLap)}</span>`;
}

// Écart au joueur au passage sur la ligne : + derrière, - devant
function ecartJoueur(d, nomJoueur) {
    if (d.name === nomJoueur) return `<span class="gap-you">You</span>`;
    if (typeof d.gapToPlayer !== "number") return "-";
    const g = d.gapToPlayer;
    return `${g >= 0 ? "+" : "-"}${Math.abs(g).toFixed(1)} s`;
}

// Petite courbe de l'écart (SVG) + variation par tour.
// Tendance positive : le joueur gagne du temps sur cette voiture (vert).
function tendanceEcart(d) {
    const h = Array.isArray(d.gapHistory) ? d.gapHistory : [];
    if (h.length < 2 || typeof d.gapTrend !== "number") return "-";
    const [l, ht] = [60, 18];
    const min = Math.min(...h), max = Math.max(...h);
    const etendue = Math.max(max - min, 0.1);
    const points = h.map((g, i) =>
        `${(i / (h.length - 1) * l).toFixed(1)},${(ht - 2 - (g - min) / etendue * (ht - 4)).toFixed(1)}`).join(" ");
    const t = d.gapTrend;
    const stable = Math.abs(t) < 0.05;
    const classe = stable ? "trend-flat" : t > 0 ? "trend-gain" : "trend-loss";
    const fleche = stable ? "=" : t > 0 ? "▲" : "▼";
    return `<span class="trend ${classe}" title="Gap over the last ${h.length} laps: ${h.map(g => g.toFixed(1)).join(", ")} s">
        <svg width="${l}" height="${ht}" viewBox="0 0 ${l} ${ht}"><polyline points="${points}" /></svg>
        ${fleche} ${Math.abs(t).toFixed(2)}/lap
    </span>`;
}

async function fetchLeaderboard(data) {
    // Le classement n'arrive que ~2 fois par seconde : inutile de reconstruire
    // le tableau à chaque image s'il n'a pas changé.
    afficherEcarts(data);  // 20 fois par seconde, même si le classement n'a pas changé
    if (data.leaderboard === dernierClassement) return;
    dernierClassement = data.leaderboard;

    const tbody = document.querySelector("#leaderboard tbody");
    tbody.innerHTML = "";

    // Meilleur tour de chaque catégorie (pour le dernier tour en violet)
    const meilleursParClasse = {};
    for (const d of data.leaderboard ?? []) {
        if (typeof d.bestLap !== "number") continue;
        const m = meilleursParClasse[d.category];
        if (m === undefined || d.bestLap < m) meilleursParClasse[d.category] = d.bestLap;
    }

    (data.leaderboard ?? []).forEach(driver => {
        const row = document.createElement("tr");

        const classe = classeCategorie(driver.category);
        if (classe) row.classList.add(classe);
        // Ma ligne : la couleur reste celle de la catégorie, avec un contour
        if (driver.name === data.driverName) row.classList.add("lb-player");

        row.innerHTML = `
        <td>${esc(driver.place)}</td>
        <td>${esc(driver.name)}</td>
        <td>${esc(driver.category)}</td>
        <td title="${esc(driver.vehicle)}">${esc(driver.model || "-")}</td>
        <td>${pneusRoues(driver.tyres, driver.tyreLife)}</td>
        <td>${esc(driver.laps)}</td>
        <td>${driver.place === 1 ? "-" : "+" + esc(driver.behind)}</td>
        <td>${driver.interval === "-" ? "-" : "+" + esc(driver.interval)}</td>
        <td>${dernierTour(driver, meilleursParClasse)}</td>
        <td>${ecartJoueur(driver, data.driverName)}</td>
        <td>${tendanceEcart(driver)}</td>
        <td>${energieVirtuelle(driver.virtualEnergy)}</td>
        `;
        tbody.appendChild(row);
    });
}

// Dernier temps ajouté au graphique : on ajoute un point quand il change.
// (On ne se fie pas au numéro de tour : il change avant le temps au tour,
// qui n'est mis à jour qu'à 5 Hz par le jeu.)
let dernierTempsAuTour = null;

async function updateLapGraph(data) {
    const lapTime = data.last_lap;
    if (typeof lapTime !== "number" || lapTime <= 0 || lapTime === dernierTempsAuTour) return;
    dernierTempsAuTour = lapTime;

    // `data.lap` est le tour en cours : le temps reçu est celui du tour d'avant.
    lapChart.data.labels.push("Lap " + (data.lap - 1));
    lapChart.data.datasets[0].data.push(lapTime);
    lapChart.data.datasets[1].data.push(data.best_lap);
    lapChart.update();
}

const ctx = document.getElementById('driverChart').getContext('2d');

const lapChart = new Chart(ctx, {
    type: 'line',
    data: {
    labels: [],
    datasets: [
        {
        label: 'Current Lap Time',
        data: [],
        borderColor: 'rgba(0, 200, 255, 1)',
        backgroundColor: 'rgba(0, 200, 255, 0.2)',
        tension: 0.3,
        fill: false
        },
        {
        label: 'Best Lap Time',
        data: [],
        borderColor: 'rgba(100, 0, 0, 1)',
        backgroundColor: 'rgba(100, 0, 0, 0.2)',
        tension: 0.3,
        fill: false
        }
    ]
    },
    options: {
    responsive: true,
    animation: false,
    scales: {
        x: { title: { display: true, text: 'Lap' } },
        y: { title: { display: true, text: 'Time (s)' } }
    }
    }
});

// Météo actuelle. LMU ne remplit pas le vent ni les nuages dans la mémoire
// partagée (toujours 0) : on prend le point "Now" des prévisions de l'API
// quand il est disponible. Les températures et l'humidité de la piste, elles,
// viennent bien de la mémoire partagée.
async function fetchWeather_Status(data) {
    const maintenant = data.forecast?.now;
    const pct = (x) => (typeof x === "number" ? x : "-");

    // Ciel : icône + texte du jeu ; sans prévisions, noirceur des nuages
    const ciel = maintenant
        ? `<span class="sky-tile">${iconeCiel(maintenant, data.garage?.timeOfDay)}<span>${esc(maintenant.sky ?? "-")}</span></span>`
        : `${pct(data.darkCloud)}<small>% clouds</small>`;
    const pluie = maintenant && typeof maintenant.rainChance === "number"
        ? tuile("Rain Chance", maintenant.rainChance, { unite: "%" })
        : tuile("Rain", pct(data.raining), { unite: "%" });
    const humidite = maintenant && typeof maintenant.humidity === "number" ? maintenant.humidity : "-";

    document.getElementById("weather_data").innerHTML = [
        tuile("Sky", ciel, { large: true }),
        pluie,
        tuile("Air Humidity", humidite, { unite: typeof humidite === "number" ? "%" : "" }),
    ].join("");

    document.getElementById("temperature_data").innerHTML = [
        tuile("Ambient", pct(data.ambiantTemp), { unite: "°C" }),
        tuile("Track", pct(data.trackTemp), { unite: "°C" }),
    ].join("");

    // Humidité de la piste (0 % = sèche) : barre pour chaque valeur
    const mouille = (nom, x) => tuile(nom, pct(x), {
        unite: "%", barre: typeof x === "number" ? x / 100 : null,
    });
    document.getElementById("wetness_data").innerHTML = [
        mouille("Min", data.minPathWetness),
        mouille("Average", data.avgPathWetness),
        mouille("Max", data.maxPathWetness),
    ].join("");
}

async function fetchWind_Status(data) {
    const maintenant = data.forecast?.now;
    let vitesse, direction;
    if (maintenant && typeof maintenant.windSpeed === "number") {
        vitesse = maintenant.windSpeed;
        direction = directionVent(maintenant);
    } else {
        vitesse = data.windSpeed;
        direction = esc(data.windDirection ?? "-");
    }
    document.getElementById("wind_data").innerHTML = [
        tuile("Speed", typeof vitesse === "number" ? vitesse : "-", { unite: "km/h" }),
        tuile("Direction", direction),
    ].join("");
}

// ----------------------- Prévisions météo (API de LMU) --------------------------- //
// Séance en cours : "Now" (interpolé) + les 5 points de LMU avec leur heure.
// En dessous, dépliables : les prévisions des 3 séances (essais, qualif, course).
let dernieresPrevisions = {};  // valeur impossible : premier affichage forcé

const NOMS_SEANCES = { PRACTICE: "Practice", QUALIFY: "Qualifying", RACE: "Race" };
const NOMS_POINTS = ["Start", "25 %", "50 %", "75 %", "Finish"];

// Icône du ciel selon son numéro dans LMU (`skyIndex`, `currentValue` de
// WNV_SKY). Liste des ciels de rFactor 2, dont LMU hérite : seuls 0 à 3 ont été
// vus dans l'API ("Dégagé", "Légèrement nuageux", "Partiellement nuageux",
// "Nuageux"), la suite est à confirmer en jeu.
// Pas d'icône de nuit : l'heure de la journée n'est pas connue.
const ICONES_CIEL = [
    "clear-day",              // 0 : dégagé
    "mostly-clear-day",       // 1 : légèrement nuageux
    "partly-cloudy-day",      // 2 : partiellement nuageux
    "overcast-day",           // 3 : nuageux
    "overcast-day",           // 4 : couvert
    "drizzle",                // 5 : nuageux et bruine
    "partly-cloudy-day-rain", // 6 : nuageux et pluie légère
    "rain",                   // 7 : couvert et pluie légère
    "rain",                   // 8 : couvert et pluie
    "extreme-rain",           // 9 : couvert et forte pluie
    "thunderstorms-day",      // 10 : couvert et orage
];

// Direction du vent abrégée ("North West" → "NW"), d'après son numéro dans LMU
// (0 = nord, dans le sens des aiguilles d'une montre) ; à défaut, les initiales
// du texte du jeu.
const DIRECTIONS_VENT = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

function directionVent(point) {
    const abrege = DIRECTIONS_VENT[point.windDirectionIndex];
    if (abrege) return abrege;
    if (!point.windDirection) return "-";
    return esc(point.windDirection.split(/\s+/).map(mot => mot[0]).join("").toUpperCase());
}

// Icônes qui ont une variante de nuit (`-night` au lieu de `-day`)
const ICONES_AVEC_NUIT = new Set([
    "clear-day", "mostly-clear-day", "partly-cloudy-day", "overcast-day",
    "partly-cloudy-day-rain", "thunderstorms-day",
]);

// Nuit entre 20 h 30 et 6 h 30 (approximation : le lever et le coucher du
// soleil dépendent du circuit et de la date, que l'API ne donne pas).
function estNuit(secondesDepuisMinuit) {
    if (typeof secondesDepuisMinuit !== "number") return false;
    const h = (((secondesDepuisMinuit / 3600) % 24) + 24) % 24;
    return h >= 20.5 || h < 6.5;
}

// `heure` : heure en piste du point (secondes depuis minuit), si connue
function iconeCiel(point, heure) {
    let nom = ICONES_CIEL[point.skyIndex] ?? "not-available";
    if (estNuit(heure) && ICONES_AVEC_NUIT.has(nom)) nom = nom.replace("-day", "-night");
    const texte = esc(point.sky ?? "Unknown");
    return `<img class="sky-icon" src="/static/img/icon/${nom}.svg" alt="${texte}" title="${texte}">`;
}

// 1234 s → "20:34" ; 4000 s → "1:06:40"
function duree(sec) {
    const s = Math.round(sec);
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
    const mm = String(m).padStart(h > 0 ? 2 : 1, "0"), ss = String(r).padStart(2, "0");
    return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

// Tableau météo : une colonne par point, une ligne par info.
// `colonnes` : [{ titre, point, passe, heure }]  (heure : en piste, s depuis minuit)
function tableMeteo(colonnes) {
    const nombre = (x, unite) => (typeof x === "number" ? `${x}${unite}` : "-");
    const lignes = [
        ["Sky", (p, c) => iconeCiel(p, c.heure)],
        ["Temperature", p => nombre(p.temperature, " °C")],
        ["Rain Chance", p => nombre(p.rainChance, " %")],
        ["Humidity", p => nombre(p.humidity, " %")],
        ["Wind Speed", p => nombre(p.windSpeed, " km/h")],
        ["Wind Direction", directionVent],
    ];
    const classe = (c) => (c.passe ? ' class="forecast-past"' : "");
    return `
        <table class="forecast-table">
            <tr><th></th>${colonnes.map(c => `<th${classe(c)}>${c.titre}</th>`).join("")}</tr>
            ${lignes.map(([titre, f]) => `<tr><td><strong>${titre}</strong></td>${
                colonnes.map(c => `<td${classe(c)}>${f(c.point, c)}</td>`).join("")
            }</tr>`).join("")}
        </table>`;
}

function fetchForecast(data) {
    // Arrive ~2 fois par seconde : on ne reconstruit que si ça a changé.
    if (data.forecast === dernieresPrevisions) return;
    dernieresPrevisions = data.forecast;

    const el = document.getElementById("forecast_data");
    if (!el) return;

    let html = "";
    const f = data.forecast;
    if (f && Array.isArray(f.points)) {
        html += `<p><strong>${NOMS_SEANCES[f.session] ?? esc(f.session)}</strong>
            — ${duree(f.elapsed)} / ${duree(f.duration)}</p>`;
        // Heure en piste maintenant, et donc à chaque point de la séance
        const maintenant = data.garage?.timeOfDay;
        const heure = (at) => (typeof maintenant === "number" ? maintenant + (at - f.elapsed) : undefined);
        html += tableMeteo([
            { titre: "Now", point: f.now, passe: false, heure: maintenant },
            ...f.points.map((p, i) => ({
                titre: `${NOMS_POINTS[i]}<br><small>${duree(p.at)}</small>`,
                point: p,
                passe: p.past,
                heure: heure(p.at),
            })),
        ]);
    } else {
        html += `<em>Forecast unavailable: ${esc(data.forecastInfo ?? "no data yet")}</em>`;
    }

    // Toutes les séances du week-end
    const toutes = data.forecastAll;
    if (toutes && Object.keys(toutes).length > 0) {
        html += `<details class="forecast-all"><summary>All sessions</summary>`;
        for (const [cle, points] of Object.entries(toutes)) {
            html += `<h4>${NOMS_SEANCES[cle] ?? esc(cle)}</h4>`;
            html += tableMeteo(points.map((p, i) => ({ titre: NOMS_POINTS[i], point: p, passe: false })));
        }
        html += `</details>`;
    }

    // Garde le bloc "All sessions" ouvert s'il l'était
    const ouvert = el.querySelector("details.forecast-all")?.open ?? false;
    el.innerHTML = html;
    const details = el.querySelector("details.forecast-all");
    if (details) details.open = ouvert;
}

// ----------------------- Session Data : carte du circuit --------------------------- //
// La mémoire partagée ne donne pas le tracé du circuit : on le dessine à partir
// des endroits où passent les voitures (une grille de cases de PAS_TRACE mètres).
// `carMap` : [[x, z, place, classe, joueur, au stand], …]
const PAS_TRACE = 4;          // m
const MAX_POINTS_TRACE = 30000;
const COULEURS_CATEGORIE = {
    "lb-hyper": "rgb(220, 60, 60)",
    "lb-lmp2": "rgb(60, 120, 230)",
    "lb-gt3": "rgb(50, 180, 90)",
    "lb-gte": "rgb(240, 150, 30)",
    "lb-innovative": "rgb(160, 160, 160)",
};
const carteCircuit = {
    circuit: null,               // nom du circuit du tracé en cours
    trace: new Map(),            // "i,j" → [x, z]
    min: [Infinity, Infinity],
    max: [-Infinity, -Infinity],
    fond: null,                  // tracé pré-dessiné (canvas hors écran)
    fondAJour: false,
    dernierFond: 0,
    officiel: null,              // tracé du jeu : {track: [[x, z]…], pit: [[[x, z]…]…]}
    versionOfficielle: null,
    chargement: false,
    // Réglages en plus de l'orientation par défaut (déjà dans le bon sens)
    miroir: localStorage.getItem("mapFlipV2") === "1",
    rotation: Number(localStorage.getItem("mapRotateV2") ?? 0) || 0,  // en quarts de tour
};
// Anciens réglages (avant l'orientation par défaut) : ils la fausseraient
localStorage.removeItem("mapFlip");
localStorage.removeItem("mapRotate");

function oublierTrace(circuit) {
    carteCircuit.circuit = circuit;
    carteCircuit.trace.clear();
    carteCircuit.min = [Infinity, Infinity];
    carteCircuit.max = [-Infinity, -Infinity];
    carteCircuit.fondAJour = false;
}

// Flip reste bleu tant que la carte est en miroir
const boutonMiroir = document.getElementById("map_flip");
boutonMiroir?.classList.toggle("active-button", carteCircuit.miroir);
boutonMiroir?.addEventListener("click", () => {
    carteCircuit.miroir = !carteCircuit.miroir;
    boutonMiroir.classList.toggle("active-button", carteCircuit.miroir);
    localStorage.setItem("mapFlipV2", carteCircuit.miroir ? "1" : "0");
    carteCircuit.fondAJour = false;
});
document.getElementById("map_rotate")?.addEventListener("click", () => {
    carteCircuit.rotation = (carteCircuit.rotation + 1) % 4;
    localStorage.setItem("mapRotateV2", String(carteCircuit.rotation));
    carteCircuit.fondAJour = false;
});
document.getElementById("map_reset")?.addEventListener("click", () => oublierTrace(carteCircuit.circuit));

// Tracé officiel du jeu (`/rest/watch/trackmap` via le serveur), rechargé quand
// le serveur annonce une nouvelle version
async function chargerTraceOfficiel(version) {
    if (carteCircuit.chargement || version === carteCircuit.versionOfficielle) return;
    carteCircuit.chargement = true;
    try {
        const reponse = await fetch(avecJeton("/trackmap"), { cache: "no-store" });
        if (!reponse.ok) throw new Error(`HTTP ${reponse.status}`);
        const trace = await reponse.json();
        if (!Array.isArray(trace.track) || trace.track.length < 3) throw new Error("empty track");
        carteCircuit.officiel = trace;
        carteCircuit.boiteOfficielle = boiteOfficielle(trace);
        carteCircuit.versionOfficielle = version;
        carteCircuit.fondAJour = false;
    } catch (e) {
        console.warn("Track map unavailable:", e);
    } finally {
        carteCircuit.chargement = false;
    }
}

// Boîte englobante du tracé officiel
function boiteOfficielle(trace) {
    const min = [Infinity, Infinity], max = [-Infinity, -Infinity];
    for (const [x, z] of [trace.track, ...trace.pit].flat()) {
        min[0] = Math.min(min[0], x); min[1] = Math.min(min[1], z);
        max[0] = Math.max(max[0], x); max[1] = Math.max(max[1], z);
    }
    return { min, max };
}

// Monde (x, z) → pixels du canvas, avec miroir et rotation
function projection(largeur, hauteur) {
    const { miroir, rotation } = carteCircuit;
    const { min, max } = carteCircuit.officiel ? carteCircuit.boiteOfficielle : carteCircuit;
    const tourner = ([x, z]) => {
        // Vue de dessus dans le bon sens (miroir + quart de tour) : (x, z) → (-z, -x)
        let p = [-z, -x];
        if (miroir) p = [-p[0], p[1]];
        for (let i = 0; i < rotation; i++) p = [-p[1], p[0]];
        return p;
    };
    // Boîte englobante après rotation
    const coins = [[min[0], min[1]], [max[0], min[1]], [min[0], max[1]], [max[0], max[1]]].map(tourner);
    const bx = [Math.min(...coins.map(c => c[0])), Math.max(...coins.map(c => c[0]))];
    const bz = [Math.min(...coins.map(c => c[1])), Math.max(...coins.map(c => c[1]))];
    const marge = 20;
    const echelle = Math.min(
        (largeur - 2 * marge) / Math.max(1, bx[1] - bx[0]),
        (hauteur - 2 * marge) / Math.max(1, bz[1] - bz[0]),
    );
    const dx = (largeur - echelle * (bx[1] - bx[0])) / 2;
    const dz = (hauteur - echelle * (bz[1] - bz[0])) / 2;
    return (point) => {
        const [x, z] = tourner(point);
        return [dx + (x - bx[0]) * echelle, dz + (z - bz[0]) * echelle];
    };
}

function updateTrackMap(data) {
    const voitures = Array.isArray(data.carMap) ? data.carMap : [];
    if (data.trackName !== carteCircuit.circuit) {
        oublierTrace(data.trackName);
        carteCircuit.officiel = null;   // celui de l'ancien circuit
        carteCircuit.versionOfficielle = null;
    }
    if (data.trackMapVersion != null) chargerTraceOfficiel(data.trackMapVersion);

    // 1. Agrandit le tracé avec les voitures en piste (pas au stand)
    for (const [x, z, , , , auStand] of voitures) {
        if (auStand || carteCircuit.trace.size >= MAX_POINTS_TRACE) continue;
        const cle = `${Math.round(x / PAS_TRACE)},${Math.round(z / PAS_TRACE)}`;
        if (carteCircuit.trace.has(cle)) continue;
        carteCircuit.trace.set(cle, [x, z]);
        carteCircuit.min = [Math.min(carteCircuit.min[0], x), Math.min(carteCircuit.min[1], z)];
        carteCircuit.max = [Math.max(carteCircuit.max[0], x), Math.max(carteCircuit.max[1], z)];
        carteCircuit.fondAJour = false;
    }

    // 2. Dessin, seulement si l'onglet est affiché
    const page = document.getElementById("page_session");
    const canvas = document.getElementById("trackMap");
    if (!canvas || !page || page.style.display === "none") return;
    const cadre = canvas.parentElement.getBoundingClientRect();
    const ratio = window.devicePixelRatio || 1;
    const [largeur, hauteur] = [Math.round(cadre.width), Math.round(cadre.height)];
    if (canvas.width !== largeur * ratio || canvas.height !== hauteur * ratio) {
        canvas.width = largeur * ratio;
        canvas.height = hauteur * ratio;
        carteCircuit.fondAJour = false;
    }
    const ctx = canvas.getContext("2d");
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, largeur, hauteur);
    if (carteCircuit.trace.size === 0 && !carteCircuit.officiel) {
        ctx.fillStyle = "#9a9a9a";
        ctx.font = "16px sans-serif";
        ctx.textAlign = "center";
        ctx.fillText("Waiting for cars on track…", largeur / 2, hauteur / 2);
        return;
    }
    const versEcran = projection(largeur, hauteur);

    // Tracé : redessiné au plus une fois par seconde (il ne change qu'en début de séance)
    const maintenant = performance.now();
    // …sauf si l'échelle a changé (tracé agrandi) : sinon les voitures seraient décalées
    const echelle = `${carteCircuit.versionOfficielle},${carteCircuit.officiel ? "" : carteCircuit.min + "," + carteCircuit.max},${canvas.width},${canvas.height},${carteCircuit.miroir},${carteCircuit.rotation}`;
    const echelleChangee = echelle !== carteCircuit.echelleFond;
    if (echelleChangee || (!carteCircuit.fondAJour && maintenant - carteCircuit.dernierFond > 1000)) {
        const fond = carteCircuit.fond ?? document.createElement("canvas");
        fond.width = canvas.width;
        fond.height = canvas.height;
        const f = fond.getContext("2d");
        f.setTransform(ratio, 0, 0, ratio, 0, 0);
        if (carteCircuit.officiel) {
            // Tracé du jeu : la piste (boucle fermée) et la voie des stands
            const ligne = (points, ferme) => {
                f.beginPath();
                points.forEach((p, i) => {
                    const [px, py] = versEcran(p);
                    if (i === 0) f.moveTo(px, py); else f.lineTo(px, py);
                });
                if (ferme) f.closePath();
                f.stroke();
            };
            f.lineJoin = "round";
            f.lineCap = "round";
            f.strokeStyle = "#3a3a3a";
            f.lineWidth = 4;
            for (const morceau of carteCircuit.officiel.pit) ligne(morceau, false);
            f.strokeStyle = "#1a1a1a";
            f.lineWidth = 12;
            ligne(carteCircuit.officiel.track, true);
            f.strokeStyle = "#6a6a6a";
            f.lineWidth = 8;
            ligne(carteCircuit.officiel.track, true);
            // Ligne d'arrivée : premier point de la piste
            const [p0, p1] = carteCircuit.officiel.track;
            const [ax, ay] = versEcran(p0), [bx, by] = versEcran(p1);
            const n = Math.hypot(bx - ax, by - ay) || 1;
            const [nx, ny] = [-(by - ay) / n * 9, (bx - ax) / n * 9];
            f.strokeStyle = "#fff";
            f.lineWidth = 3;
            f.lineCap = "butt";
            f.beginPath();
            f.moveTo(ax - nx, ay - ny);
            f.lineTo(ax + nx, ay + ny);
            f.stroke();
        } else {
            f.fillStyle = "#555";
            for (const point of carteCircuit.trace.values()) {
                const [px, py] = versEcran(point);
                f.beginPath();
                f.arc(px, py, 3, 0, 2 * Math.PI);
                f.fill();
            }
        }
        carteCircuit.fond = fond;
        carteCircuit.echelleFond = echelle;
        carteCircuit.fondAJour = true;
        carteCircuit.dernierFond = maintenant;
    }
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(carteCircuit.fond, 0, 0);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);

    // Voitures : les dernières places d'abord, pour que les premières soient dessus ;
    // le joueur en tout dernier
    const ordre = [...voitures].sort((a, b) => (a[4] - b[4]) || (b[2] - a[2]));
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.font = "bold 9px sans-serif";
    for (const [x, z, place, categorie, joueur, auStand] of ordre) {
        const [px, py] = versEcran([x, z]);
        const rayon = joueur ? 9 : 7;
        ctx.globalAlpha = auStand ? 0.4 : 1;
        ctx.beginPath();
        ctx.arc(px, py, rayon, 0, 2 * Math.PI);
        ctx.fillStyle = COULEURS_CATEGORIE[classeCategorie(categorie)] ?? "#bbb";
        ctx.fill();
        ctx.lineWidth = joueur ? 3 : 1;
        ctx.strokeStyle = joueur ? "#fff" : "#111";
        ctx.stroke();
        ctx.fillStyle = "#fff";
        ctx.fillText(String(place), px, py + 0.5);
    }
    ctx.globalAlpha = 1;
}

// ----------------------- Session Data : export CSV --------------------------- //
// Le serveur enregistre les tours en continu : le fichier contient tout depuis
// le début de la séance, à n'importe quel moment.
function telecharger(chemin) {
    const lien = document.createElement("a");
    lien.href = avecJeton(chemin);
    document.body.appendChild(lien);
    lien.click();
    lien.remove();
}
document.getElementById("export_laps")?.addEventListener("click", () => telecharger("/export/laps.csv"));
document.getElementById("export_cars")?.addEventListener("click", () => telecharger("/export/cars.csv"));

// ----------------------- Session Data : relais et arrêts --------------------------- //
// `strategy` : [{place, name, category, player, inPits, laps,
//                stints: [{compound, start, laps, current}],
//                stops: [{lap, lane, stationary, before, after}]}]
let derniereStrategie = null;

// Lettre et couleur d'un mélange de pneus (nom du jeu : "Medium", "Soft", "Wet"…)
function gomme(nom) {
    const n = String(nom ?? "").toLowerCase();
    if (!n) return { lettre: "?", classe: "tyre-unknown" };
    if (n.includes("soft")) return { lettre: "S", classe: "tyre-soft" };
    if (n.includes("medium")) return { lettre: "M", classe: "tyre-medium" };
    if (n.includes("hard")) return { lettre: "H", classe: "tyre-hard" };
    if (n.includes("inter")) return { lettre: "I", classe: "tyre-inter" };
    if (n.includes("wet") || n.includes("rain")) return { lettre: "W", classe: "tyre-wet" };
    return { lettre: n[0].toUpperCase(), classe: "tyre-unknown" };
}

// Gommes des 4 roues en carré : avant en haut, gauche à gauche.
// `pneus` : [AVG, AVD, ARG, ARD], noms de gomme ou null.
// `vie` (facultatif) : vie restante en % de chaque pneu (100 = neuf), même ordre.
const ROUES_COURTES = ["FL", "FR", "RL", "RR"];
function pneusRoues(pneus, vie) {
    if (!Array.isArray(pneus) || pneus.length !== 4) return "-";
    const v = Array.isArray(vie) && vie.length === 4 ? vie : null;
    const titre = pneus.map((p, i) =>
        `${ROUES_COURTES[i]}: ${p ?? "unknown"}${v ? ` · ${v[i].toFixed(0)}% life` : ""}`).join("\n");
    return `<span class="tyre-cell" title="${esc(titre)}"><span class="tyre-quad">${pneus.map(p => {
        const g = gomme(p);
        return `<span class="tyre-dot ${g.classe}">${g.lettre}</span>`;
    }).join("")}</span>${v ? vieMoyenne(v) : ""}</span>`;
}

// Vie des pneus (100 % = neuf, 0 % = mort) : vert de 100 à 30 %, orange
// de 30 à 20 %, rouge vif sous 20 %. Même code couleur partout (classement,
// Tire Data, Session Data, vue mobile).
function classeVie(vie) {
    return vie >= 30 ? "life-ok" : vie >= 20 ? "life-mid" : "life-low";
}

// Vie moyenne des 4 pneus, colorée
function vieMoyenne(vie) {
    const m = vie.reduce((a, b) => a + b, 0) / vie.length;
    return `<span class="tyre-life ${classeVie(m)}">${m.toFixed(0)}%</span>`;
}

// Gommes d'un relais ou d'un arrêt : une pastille si les 4 roues ont la même
// gomme, sinon le carré des 4 roues. `petit` : version du tableau des arrêts.
function pastilleGommes(nom, roues, petit = false) {
    const connues = Array.isArray(roues) ? roues : [];
    const differentes = connues.length === 4 && new Set(connues.map(r => r ?? "")).size > 1;
    if (differentes) return pneusRoues(roues);
    const g = gomme(nom ?? connues.find(Boolean));
    return `<span class="tyre-badge ${petit ? "small " : ""}${g.classe}">${g.lettre}</span>`;
}

// Gomme qui donne sa couleur à la barre d'un relais : la plus montée
function gommePrincipale(r) {
    const roues = (Array.isArray(r.tyres) ? r.tyres : []).filter(Boolean);
    if (roues.length === 0) return gomme(r.compound);
    const compte = {};
    for (const n of roues) compte[n] = (compte[n] ?? 0) + 1;
    return gomme(Object.entries(compte).sort((a, b) => b[1] - a[1])[0][0]);
}

function nomCourt(nom) {
    const mots = String(nom ?? "").trim().split(/\s+/);
    return mots.length > 1 ? `${mots[0][0]}. ${mots.slice(1).join(" ")}` : mots[0];
}

function descriptionArret(a) {
    const pneus = a.before === a.after || !a.after ? "" : ` · ${a.before ?? "?"} → ${a.after}`;
    return `Lap ${a.lap} · pit lane ${a.lane.toFixed(1)} s · stopped ${a.stationary.toFixed(1)} s${pneus}`;
}

function fetchStrategy(data) {
    const page = document.getElementById("page_session");
    if (!page || page.style.display === "none") return;
    if (data.strategy === derniereStrategie) return;
    derniereStrategie = data.strategy;
    const graphique = document.getElementById("strategy_chart");
    const tableau = document.getElementById("pit_stops");
    // Seulement ma catégorie (toutes les voitures si je ne suis pas en piste)
    const toutes = Array.isArray(data.strategy) ? data.strategy : [];
    const maClasse = toutes.find(v => v.player)?.category;
    const voitures = maClasse === undefined ? toutes : toutes.filter(v => v.category === maClasse);
    if (voitures.length === 0) {
        graphique.innerHTML = `<em>Waiting for cars on track…</em>`;
        tableau.innerHTML = "";
        return;
    }

    // Échelle commune : le plus grand nombre de tours suivis
    const toursMax = Math.max(1, ...voitures.map(v =>
        v.stints.reduce((total, r) => total + Math.max(0, r.laps), 0)));

    graphique.innerHTML = voitures.map((v, indexClasse) => {
        // Arrêts qui ont ouvert un relais : celui qui commence à ce tour-là
        const arretsParTour = {};
        for (const a of v.stops) if (a.stationary >= 2) arretsParTour[a.lap] = a;
        const relais = v.stints.map((r, i) => {
            const g = gommePrincipale(r);
            const largeur = Math.max(0, r.laps) / toursMax * 100;
            const arret = i > 0 ? Object.values(arretsParTour).find(a => Math.abs(a.lap - r.start) <= 1) : null;
            const titre = `${r.compound ?? "Unknown tyres"} · ${r.laps} lap${r.laps > 1 ? "s" : ""}`
                + (arret ? `\n${descriptionArret(arret)}` : "");
            const fin = r.current
                ? `<span class="tyre-end ${g.classe}">${r.laps}</span>`
                : (r.laps > 0 ? `<span class="stint-laps">${r.laps}</span>` : "");
            return `<div class="stint" style="flex-basis:${largeur}%" title="${esc(titre)}">
                ${pastilleGommes(r.compound, r.tyres)}
                <div class="stint-bar ${g.classe}">${r.current ? "" : fin}</div>
                ${r.current ? fin : ""}
            </div>`;
        }).join("");
        const classe = classeCategorie(v.category);
        return `<div class="strategy-row ${classe} ${v.player ? "strategy-player" : ""}">
            <div class="strategy-name" title="${esc(v.name)} · ${esc(v.category)} · P${esc(v.place)} overall">
                <span class="strategy-pos">P${maClasse === undefined ? esc(v.place) : indexClasse + 1}</span>
                <span class="strategy-driver">${esc(nomCourt(v.name))}</span>
                ${v.inPits ? `<span class="strategy-pit">PIT</span>` : ""}
            </div>
            <div class="strategy-stints">${relais}</div>
            ${Array.isArray(v.tyreLife) ? `<span class="strategy-life" title="${esc(v.tyreLife.map((w, i) => `${ROUES_COURTES[i]}: ${w.toFixed(0)}% life`).join("\n"))}">${vieMoyenne(v.tyreLife)}</span>` : ""}
        </div>`;
    }).join("");

    // Tableau des arrêts, le plus récent en haut
    const arrets = voitures.flatMap(v => v.stops.map(a => ({ ...a, name: v.name, player: v.player })))
        .sort((a, b) => b.lap - a.lap);
    if (arrets.length === 0) {
        tableau.innerHTML = `<em>No pit stop yet</em>`;
        return;
    }
    tableau.innerHTML = `
        <table class="incidents-table">
            <thead><tr><th>Lap</th><th>Driver</th><th>Pit lane</th><th>Stopped</th><th>Tyres</th></tr></thead>
            <tbody>${arrets.map(a => {
                const pneus = a.stationary < 2 ? "Drive-through"
                    : `${pastilleGommes(a.before, a.beforeTyres, true)} → ${pastilleGommes(a.after, a.afterTyres, true)}`;
                return `<tr${a.player ? ' class="incident-player"' : ""}>
                    <td>${esc(a.lap)}</td><td>${esc(a.name)}</td>
                    <td>${a.lane.toFixed(1)} s</td><td>${a.stationary.toFixed(1)} s</td><td>${pneus}</td></tr>`;
            }).join("")}</tbody>
        </table>`;
}

// ----------------------- Session Data : incidents --------------------------- //
// Format de /rest/watch/getIncidentsList/ pas encore connu : on affiche ce qui
// arrive. Liste d'objets → tableau (une colonne par champ) ; sinon, texte brut.
let derniersIncidents = {};  // valeur impossible : premier affichage forcé
let derniersNomsIncidents = "";

function celluleIncident(x) {
    if (x === null || x === undefined) return "-";
    if (typeof x === "object") return `<code>${esc(JSON.stringify(x))}</code>`;
    return esc(x);
}

// Temps de séance toujours en hh:mm:ss (00:00:31)
function hhmmss(sec) {
    const t = Math.max(0, Math.floor(sec));
    return [Math.floor(t / 3600), Math.floor((t % 3600) / 60), t % 60]
        .map(n => String(n).padStart(2, "0")).join(":");
}

// Texte réduit aux lettres et chiffres ASCII en minuscules : les noms de l'API
// de LMU sont parfois mal encodés (accents), comme pour l'énergie virtuelle
const cleTexte = (x) => String(x ?? "").toLowerCase().replace(/[^a-z0-9]/g, "");

// Un incident me concerne s'il cite mon nom de pilote ou le nom de ma voiture
function incidentJoueur(incident, noms) {
    const texte = cleTexte(JSON.stringify(incident));
    return noms.some(n => texte.includes(n));
}

function fetchIncidents(data) {
    // Arrive ~2 fois par seconde : on ne reconstruit que si ça a changé
    const noms = [data.driverName, data.vehicleName]
        .map(cleTexte)
        .filter(n => n.length >= 3 && n !== "na");
    const cle = data.incidents ?? data.incidentsInfo;
    const cleNoms = noms.join("|");
    if (cle === derniersIncidents && cleNoms === derniersNomsIncidents) return;
    derniersIncidents = cle;
    derniersNomsIncidents = cleNoms;
    const el = document.getElementById("incidents_data");
    if (!el) return;

    const liste = data.incidents;
    if (liste === null || liste === undefined) {
        el.innerHTML = `<em>Incidents unavailable: ${esc(data.incidentsInfo ?? "no data yet")}</em>`;
        return;
    }
    if (Array.isArray(liste)) {
        if (liste.length === 0) {
            el.innerHTML = `<em>No incident this session</em>`;
            return;
        }
        // Format connu : {player, contactWith, et}
        if (liste.every(x => x && typeof x === "object" && "player" in x && "contactWith" in x)) {
            const lignes = [...liste].reverse().map(inc => {
                const moi = incidentJoueur(inc, noms);
                const contre = inc.contactWith === "Immovable"
                    ? `<span class="incident-wall">Wall / barrier</span>`
                    : esc(inc.contactWith ?? "-");
                const heure = typeof inc.et === "number" ? hhmmss(inc.et) : "-";
                return `<tr${moi ? ' class="incident-player"' : ""}>
                    <td>${heure}</td><td>${esc(inc.player ?? "-")}</td><td>${contre}</td></tr>`;
            }).join("");
            const miens = liste.filter(inc => incidentJoueur(inc, noms)).length;
            el.innerHTML = `
                <p>${liste.length} contact${liste.length > 1 ? "s" : ""} this session
                   · <strong>${miens}</strong> involving you (most recent first)</p>
                <table class="incidents-table">
                    <thead><tr><th>Session time</th><th>Driver</th><th>Contact with</th></tr></thead>
                    <tbody>${lignes}</tbody>
                </table>`;
            return;
        }
        if (liste.every(x => x && typeof x === "object" && !Array.isArray(x))) {
            const colonnes = [...new Set(liste.flatMap(Object.keys))];
            // Plus récent en haut
            const lignes = [...liste].reverse().map(inc =>
                `<tr${incidentJoueur(inc, noms) ? ' class="incident-player"' : ""}>${colonnes.map(c => `<td>${celluleIncident(inc[c])}</td>`).join("")}</tr>`).join("");
            el.innerHTML = `
                <p>${liste.length} incident${liste.length > 1 ? "s" : ""} (most recent first)</p>
                <table class="incidents-table">
                    <thead><tr>${colonnes.map(c => `<th>${esc(c)}</th>`).join("")}</tr></thead>
                    <tbody>${lignes}</tbody>
                </table>`;
            return;
        }
        el.innerHTML = `<ul class="incidents-list">${[...liste].reverse().map(x =>
            `<li${incidentJoueur(x, noms) ? ' class="incident-player"' : ""}>${celluleIncident(x)}</li>`).join("")}</ul>`;
        return;
    }
    el.innerHTML = `<pre class="incidents-raw">${esc(JSON.stringify(liste, null, 2))}</pre>`;
}

// ----------------------- Car Data --------------------------- //

// Tuile : libellé en petit, valeur en gros, unité et détail en petit.
// `options` : { unite, detail, barre (0 à 1), classe, large }
function tuile(libelle, valeur, options = {}) {
    const { unite = "", detail = "", barre = null, classe = "", large = false } = options;
    const classes = ["tile", classe, large ? "tile-wide" : ""].filter(Boolean).join(" ");
    const jauge = typeof barre === "number" && Number.isFinite(barre)
        ? `<div class="tile-bar"><div style="width:${Math.max(0, Math.min(1, barre)) * 100}%"></div></div>`
        : "";
    return `
        <div class="${classes}">
            <span class="tile-label">${libelle}</span>
            <span class="tile-value">${valeur}${unite ? `<small>${unite}</small>` : ""}</span>
            ${detail ? `<span class="tile-detail">${detail}</span>` : ""}
            ${jauge}
        </div>`;
}

const nombre = (x, decimales = 0) => (typeof x === "number" ? x.toFixed(decimales) : "-");

// Position dans la classe et écart au premier de la classe (API de LMU)
function positionClasse(g) {
    if (typeof g?.placeInClass !== "number") return tuile("Class Position", "-");
    let ecart = "class leader";
    if (g.placeInClass > 1) {
        ecart = g.lapsToClassLeader > 0
            ? `+${g.lapsToClassLeader} lap${g.lapsToClassLeader > 1 ? "s" : ""} to leader`
            : `+${nombre(g.gapToClassLeader, 1)} s to leader`;
    }
    return tuile("Class Position", `P${g.placeInClass}`, { detail: ecart });
}

async function fetchCar_Infos(data) {
    const rapport = data.gear === -1 ? "R" : data.gear === 0 ? "N" : data.gear;
    const arriere = data.rearBreakBias;
    const limiteur = data.speedLimiterAvailable === "True"
        ? tuile("Pit Limiter", esc(data.speedLimiter), { classe: data.speedLimiter === "On" ? "tile-on" : "" })
        : tuile("Pit Limiter", "N/A");
    document.getElementById("car_infos").innerHTML = [
        tuile("Gear", rapport, { classe: "tile-gear" }),
        positionClasse(data.garage),
        tuile("Speed", nombre(data.speed), { unite: "km/h" }),
        tuile("RPM", nombre(data.rpm)),
        tuile("Brake Balance", nombre(100 - arriere, 1), {
            unite: "%", detail: `front · rear ${nombre(arriere, 1)}%`,
        }),
        limiteur,
        tuile("Headlights", esc(data.headlights), { classe: data.headlights === "On" ? "tile-on" : "" }),
    ].join("");
}

// Réglages du volant (mémoire LMU) : chaque réglage vaut [valeur, max], ou
// null si la voiture ne l'a pas. TC et ABS s'allument quand ils agissent.
const REGLAGES_VOITURE = [
    ["tc", "TC", "tcActive"],
    ["tcCut", "TC Cut"],
    ["tcSlip", "TC Slip"],
    ["abs", "ABS", "absActive"],
    ["motorMap", "Engine Map"],
    ["brakeMigration", "Brake Migration"],
    ["frontAntiRoll", "Front ARB"],
    ["rearAntiRoll", "Rear ARB"],
];

function fetchElectronics(data) {
    const e = data.electronics;
    const el = document.getElementById("car_electronics");
    if (!e) {
        el.innerHTML = `<p class="tile-empty">Unavailable: ${esc(data.electronicsInfo ?? "unknown reason")}</p>`;
        return;
    }
    const tuiles = REGLAGES_VOITURE
        .filter(([cle]) => Array.isArray(e[cle]))
        .map(([cle, nom, actif]) => {
            const [valeur, max] = e[cle];
            return tuile(nom, valeur, {
                unite: `/ ${max}`,
                barre: max > 0 ? valeur / max : null,
                classe: actif && e[actif] ? "tile-active" : "",
            });
        });
    el.innerHTML = tuiles.length
        ? tuiles.join("")
        : `<p class="tile-empty">No adjustable electronics on this car</p>`;
}

async function fetchCar_Data(data) {
    updateDamageMap(data);
    fetchDamageDetails(data);
    fetchElectronics(data);

    const capacite = data.capacityTank;
    const surchauffe = data.isOverheating === "True";
    document.getElementById("car_data").innerHTML = [
        tuile("Fuel", nombre(data.fuel, 1), {
            unite: typeof capacite === "number" ? `/ ${nombre(capacite, 0)} L` : "L",
            barre: typeof capacite === "number" && capacite > 0 ? data.fuel / capacite : null,
            large: true,
        }),
        ...(typeof data.garage?.virtualEnergy === "number" ? [tuile("Virtual Energy", nombre(data.garage.virtualEnergy, 1), {
            unite: "%", barre: data.garage.virtualEnergy / 100, large: true,
        })] : []),
        tuile("Laps Left", esc(data.fuelEstimation), { detail: "with current average" }),
        tuile("Fuel / Lap", esc(data.fuelUsedAverage), { detail: `last lap: ${esc(data.fuelUsedLastLap)}` }),
        tuile("Oil", nombre(data.oilTemp, 1), { unite: "°C", classe: surchauffe ? "tile-alert" : "" }),
        tuile("Water", nombre(data.waterTemp, 1), { unite: "°C", classe: surchauffe ? "tile-alert" : "" }),
        tuile("Pit Stop", nombre(data.garage?.pitStopTime, 1), {
            unite: typeof data.garage?.pitStopTime === "number" ? "s" : "", detail: "estimated stop time",
        }),
        tuile("Overheating", surchauffe ? "YES" : "No", { classe: surchauffe ? "tile-alert" : "" }),
    ].join("");
}

async function fetchBrakes_Data(data) {
    // Pressions déjà en % (0 à 100) ; températures en °C.
    const roues = [
        ["FL", data.front_Left_Break_Temp, data.front_Left_Break_Press],
        ["FR", data.front_Right_Break_Temp, data.front_Right_Break_Press],
        ["RL", data.rear_Left_Break_Temp, data.rear_Left_Break_Press],
        ["RR", data.rear_Right_Break_Temp, data.rear_Right_Break_Press],
    ];
    // État restant des freins (API de LMU), 100 % = neufs
    const etat = data.garage?.brakes;
    document.getElementById("brakes_data").innerHTML = roues
        .map(([nom, temp, pression], i) => {
            const usure = Array.isArray(etat) && typeof etat[i] === "number"
                ? ` · condition ${nombre(etat[i], 1)}%` : "";
            return tuile(nom, nombre(temp, 0), {
                unite: "°C",
                detail: `pressure ${nombre(pression, 0)}%${usure}`,
                barre: typeof pression === "number" ? pression / 100 : null,
            });
        })
        .join("");
}

// Couleur d'une tuile de dégâts (en %, 0 = intact)
const classeDegats = (x) => (typeof x !== "number" ? "" : x <= 0 ? "tile-ok" : x < 25 ? "tile-warn" : "tile-alert");

const NOMS_ROUES = ["Front Left", "Front Right", "Rear Left", "Rear Right"];

// Mêmes couleurs que Bodywork (classes .low/.med/.high-damage de .zone) :
// vert = intact, jaune = moins de 25 % de dégâts, rouge au-delà.
function couleurDegats(x) {
    if (typeof x !== "number") return "";
    return x <= 0 ? "low-damage" : x < 25 ? "med-damage" : "high-damage";
}

// Case de dégâts, dans le style des zones Bodywork
function caseDegats(texte, classe) {
    return `<div class="zone ${classe}">${texte}</div>`;
}

// Dégâts des suspensions (API de LMU), en % : 0 = intacte
function fetchSuspension(data) {
    const el = document.getElementById("damage_suspension");
    if (!el) return;
    const susp = data.garage?.suspension;
    if (!Array.isArray(susp)) {
        el.innerHTML = `<p class="tile-empty">Unavailable (LMU API not reachable)</p>`;
        return;
    }
    el.innerHTML = NOMS_ROUES.map((nom, i) => {
        const x = susp[i];
        const texte = typeof x === "number" ? `${nombre(x, x > 0 && x < 10 ? 1 : 0)}%` : "-";
        return caseDegats(`${nom} : ${texte}`, couleurDegats(x));
    }).join("");
}

// Dégâts hors carrosserie : roues, pièces détachées, moteur, chocs.
function fetchDamageDetails(data) {
    fetchSuspension(data);
    const g = data.garage ?? {};
    const dmg = data.damage;
    const roues = document.getElementById("damage_wheels");
    const details = document.getElementById("damage_details");
    if (!roues || !details) return;
    if (!dmg) {
        roues.innerHTML = "";
        details.innerHTML = `<p class="tile-empty">No data</p>`;
        return;
    }

    // Gomme de chaque pneu : le jeu la donne par essieu (avant / arrière)
    const gommes = [data.frontTireName, data.frontTireName, data.rearTireName, data.rearTireName];
    roues.innerHTML = NOMS_ROUES.map((nom, i) => {
        const r = dmg.wheels?.[i] ?? {};
        const gomme = gommes[i] ? esc(gommes[i]) : "-";
        if (r.detached) return caseDegats(`${nom} : Detached`, couleurDegats(100));
        if (r.flat) return caseDegats(`${nom} : ${gomme} – Puncture`, couleurDegats(100));
        return caseDegats(`${nom} : ${gomme}`, couleurDegats(0));
    }).join("");

    // "il y a 75 s" → "1:15 ago"
    const depuis = (s) => (s < 60 ? `${s} s ago` : `${duree(s)} ago`);
    const choc = dmg.lastImpact;
    const pourcentDegats = (nom, x, detail) => tuile(nom, typeof x === "number" ? nombre(x, 1) : "-", {
        unite: typeof x === "number" ? "%" : "", classe: classeDegats(x), detail,
    });
    details.innerHTML = [
        pourcentDegats("Aero", g.aero, "aerodynamic damage"),
        pourcentDegats("Overall", g.vehicle, "vehicle damage"),
        tuile("Parts", dmg.detachedParts ? "DETACHED" : "All on",
            { classe: dmg.detachedParts ? "tile-alert" : "tile-ok", detail: "bodywork parts" }),
        tuile("Engine", dmg.overheating ? "OVERHEAT" : "OK",
            { classe: dmg.overheating ? "tile-alert" : "tile-ok" }),
        tuile("Last Impact", choc ? choc.magnitude : "None",
            { detail: choc ? depuis(choc.ago) : "since car reset" }),
        tuile("Biggest Impact", nombre(dmg.maxImpact)),
        tuile("Total Impacts", nombre(dmg.totalImpact), { detail: "accumulated force" }),
    ].join("");
}

function updateDamageMap(data) {
    const zoneMap = {
    "F": data.F,
    "FL": data.FL,
    "CL": data.CL,
    "BL": data.BL,
    "R": data.R,
    "BR": data.BR,
    "CR": data.CR,
    "FR": data.FR
    };

    Object.entries(zoneMap).forEach(([id, value]) => {
    const el = document.getElementById(id);
    if (!el) return;

    el.classList.remove("low-damage", "med-damage", "high-damage");

    if (value > 1) {
        el.classList.add("high-damage");
    } else if (value > 0) {
        el.classList.add("med-damage");
    } else {
        el.classList.add("low-damage");
    }
    });
}


// ----------------------- Brake Pressure Graphs --------------------------- //
// 5 secondes d'historique à 20 Hz : assez pour voir un freinage entier.
const maxPoints_bp = 100;

function creerGraphFrein(idCanvas, couleur) {
    return new Chart(document.getElementById(idCanvas).getContext('2d'), {
        type: 'line',
        data: {
            labels: [],
            datasets: [{
                data: [],
                borderColor: couleur,
                backgroundColor: couleur.replace(", 1)", ", 0.15)"),
                borderWidth: 2,
                pointRadius: 0,   // une courbe, pas un nuage de points
                tension: 0.2,
                fill: true,
            }]
        },
        options: {
            // S'adapte à la largeur de son cadre (.bp-chart), hauteur fixée en CSS
            responsive: true,
            maintainAspectRatio: false,
            // 20 mises à jour par seconde : l'animation ferait trembler la courbe
            animation: false,
            plugins: { legend: { display: false } },  // le titre est dans le <h2>
            scales: {
                x: { display: false },
                y: {
                    min: 0,
                    // 100 % par défaut, mais l'axe s'agrandit si le jeu envoie plus
                    suggestedMax: 100,
                    title: { display: true, text: 'Pressure (%)' },
                },
            },
        },
    });
}

const chartBPFL = creerGraphFrein('chartBPFL', 'rgba(255, 99, 99, 1)');
const chartBPFR = creerGraphFrein('chartBPFR', 'rgba(255, 159, 64, 1)');
const chartBPRL = creerGraphFrein('chartBPRL', 'rgba(54, 162, 235, 1)');
const chartBPRR = creerGraphFrein('chartBPRR', 'rgba(75, 192, 192, 1)');
const graphsFrein = [chartBPFL, chartBPFR, chartBPRL, chartBPRR];

const ctxForce = document.getElementById('chartForce').getContext('2d');
let chartForce = new Chart(ctxForce, {
    type: 'scatter',
    data: {
        datasets: [{
            label: 'Live G-Force',
            data: [{x: 0, y: 0}],
            backgroundColor: 'red',
            pointRadius: 6,
            pointHoverRadius: 8,
        }]
    },
    options: {
        responsive: true,
        // Remplit son cadre (.force_part, 300 px de haut) sans le dépasser
        maintainAspectRatio: false,
        animation: false,
        scales: {
            x: {
                min: -5,
                max: 5,
                grid: { color: 'rgba(255, 255, 255, 0.1)' },
                title: { display: true, text: 'Lateral (G)' }
            },
            y: {
                min: -5,
                max: 5,
                grid: { color: 'rgba(255, 255, 255, 0.1)' },
                title: { display: true, text: 'Longitudinal (G)' }
            }
        },
        plugins: {
            legend: { display: false }
        }
    }
});


async function updateBrakeGraph(data) {
    // Le serveur envoie la pression en % (0 à 100), dans l'ordre AVG, AVD, ARG, ARD.
    const valeurs = [
        data.front_Left_Break_Press,
        data.front_Right_Break_Press,
        data.rear_Left_Break_Press,
        data.rear_Right_Break_Press,
    ];

    graphsFrein.forEach((chart, i) => {
        chart.data.labels.push("");
        chart.data.datasets[0].data.push(valeurs[i]);
        if (chart.data.labels.length > maxPoints_bp) {
            chart.data.labels.shift();
            chart.data.datasets[0].data.shift();
        }
        chart.update('none');
    });
}

async function updateForceGraph(data) {
    const lat = data.lateral_G_force;
    const long = data.longitudinal_G_force;
    chartForce.data.datasets[0].data = [{x: lat, y: long}];
    chartForce.update();
}


// ----------------------- Page 3 : Driver Data --------------------------- //
const maxPoints = 100;
let tickCounter = 0;

const ctxThrottle = document.getElementById('chartThrottle').getContext('2d');
const ctxBrake = document.getElementById('chartBrake').getContext('2d');
const ctxCombined = document.getElementById('chartCombined').getContext('2d');
const ctxDirec = document.getElementById('chartDirec').getContext('2d');

const commonOptions = (minY, maxY, labelY) => ({
    responsive: true,
    // Un trait, sans point à chaque mesure
    elements: { point: { radius: 0, hoverRadius: 0 } },
    // La taille vient du conteneur .driver-chart (largeur de l'écran, hauteur fixe)
    maintainAspectRatio: false,
    animation: false,
    scales: {
    y: {
        min: minY,
        max: maxY,
        title: { display: true, text: labelY }
    },
    x: { display: false }
    }
});

const chartThrottle = new Chart(ctxThrottle, {
    type: 'line',
    data: {
    labels: [],
    datasets: [
        {
        label: 'Throttle Live (%)',
        data: [],
        borderColor: 'rgba(0, 200, 255, 1)',
        fill: false
        },
        {
        label: 'Throttle Filtered (%)',
        data: [],
        borderColor: 'rgba(150, 130, 255, 0.7)',
        borderDash: [5, 5],
        fill: false
        }
    ]
    },
    options: commonOptions(0, 100, 'Throttle (%)')
});

const chartBrake = new Chart(ctxBrake, {
    type: 'line',
    data: {
    labels: [],
    datasets: [
        {
        label: 'Brake Live (%)',
        data: [],
        borderColor: 'rgba(200, 0, 0, 1)',
        fill: false
        },
        {
        label: 'Brake Filtered (%)',
        data: [],
        borderColor: 'rgba(125, 75, 0, 0.8)',
        borderDash: [5, 5],
        fill: false
        }
    ]
    },
    options: commonOptions(0, 100, 'Frein (%)')
});

const chartCombined = new Chart(ctxCombined, {
    type: 'line',
    data: {
    labels: [],
    datasets: [
        {
        label: 'Throttle Live',
        data: [],
        borderColor: 'rgba(0, 200, 255, 1)',
        fill: false
        },
        {
        label: 'Brake Live',
        data: [],
        borderColor: 'rgba(200, 0, 0, 1)',
        fill: false
        },
        {
        label: 'Input on Wheel Live',
        data: [],
        borderColor: 'rgba(85, 150, 85, 1)',
        fill: false
        },
    ]
    },
    options: commonOptions(0, 100, "")
});

const chartDirec = new Chart(ctxDirec, {
    type: 'line',
    data: {
    labels: [],
    datasets: [
        {
        label: 'Input on Wheel Live',
        data: [],
        borderColor: 'rgba(0, 200, 0, 1)',
        fill: false
        },
        {
        label: 'Input Filtered',
        data: [],
        borderColor: 'rgba(166, 200, 0, 0.7)',
        borderDash: [5, 5],
        fill: false
        }
    ]
    },
    options: commonOptions(-1, 1, 'Direction (−1 ↔ +1)')
});

async function updateDriverGraph(data) {
    const throttleLive = data.live_throttle * 100;
    const throttleSmooth = data.live_throttle_smooth * 100;
    const brakeLive = data.live_brake * 100;
    const brakeSmooth = data.live_brake_smooth * 100;
    const direcLive = data.live_direc;
    const direcSmooth = data.live_direc_smooth;

    const label = `t+${tickCounter++}`;

    [chartThrottle, chartBrake, chartCombined, chartDirec].forEach(chart => {
    chart.data.labels.push(label);
    });

    chartThrottle.data.datasets[0].data.push(throttleLive);
    chartThrottle.data.datasets[1].data.push(throttleSmooth);

    chartBrake.data.datasets[0].data.push(brakeLive);
    chartBrake.data.datasets[1].data.push(brakeSmooth);

    chartCombined.data.datasets[0].data.push(throttleLive);
    chartCombined.data.datasets[1].data.push(brakeLive);
    chartCombined.data.datasets[2].data.push((direcLive + 1) * 50);

    chartDirec.data.datasets[0].data.push(direcLive);
    chartDirec.data.datasets[1].data.push(direcSmooth);

    [chartThrottle, chartBrake, chartCombined, chartDirec].forEach(chart => {
    while (chart.data.labels.length > maxPoints) {
        chart.data.labels.shift();
        chart.data.datasets.forEach(ds => ds.data.shift());
    }
    chart.update();
    });
}

// ----------------------- Page 4 : Tire Data --------------------------- //
// Les données des pneus et la capacité du réservoir sont mises à jour par
// `updateData` à chaque message du serveur.
document.addEventListener("DOMContentLoaded", () => {
    initChartTire();
    bindEvents();
});

let chartTire = null;
const inputValues = {};

function initChartTire() {
    const ctxTire = document.getElementById('chartTire').getContext('2d');
    chartTire = new Chart(ctxTire, {
    type: 'line',
    data: {
        labels: [],
        datasets: [
        {
            label: 'Tire Simulation (%)',
            data: [],
            borderColor: "rgba(255, 255, 255, 1)",
            backgroundColor: "rgba(255, 255, 255, 0.2)",
            fill: true,
            yAxisID: 'y'
        },
        {
            label: 'Fuel Simulation (%)',
            data: [],
            borderColor: "rgba(206, 175, 127, 0.7)",
            fill: false,
            yAxisID: 'y'
        },
        {
            label: 'Estimated Lap Time (s)',
            data: [],
            borderColor: "rgba(150, 0, 255, 0.7)",
            fill: false,
            yAxisID: 'y1'
        }
        ]
    },
    options: {
        responsive: true,
        scales: {
        y: {
            type: 'linear',
            position: 'left',
            beginAtZero: true,
            max: 100,
            title: {
            display: true,
            text: 'Degradation / Fuel (%)'
            }
        },
        y1: {
            type: 'linear',
            position: 'right',
            beginAtZero: true,
            reverse: true,
            title: {
            display: true,
            text: 'Lap Time (s)'
            },
            grid: {
            drawOnChartArea: false
            }
        }
        }
    }

    });
}

// Hachures sous la courbe de dégradation : couleur du pneu sous 30 % de gomme
// restante, gris foncé sous 20 %.
const SEUIL_USURE = 30;
const SEUIL_CRITIQUE = 20;
const GRIS_FONCE = "rgba(90, 90, 90, 1)";

// Motif de diagonales de la couleur donnée, pour remplir sous une courbe.
function hachures(couleur) {
    const taille = 10;
    const motif = document.createElement("canvas");
    motif.width = motif.height = taille;
    const g = motif.getContext("2d");
    g.strokeStyle = couleur;
    g.lineWidth = 2;
    g.beginPath();
    g.moveTo(0, taille);
    g.lineTo(taille, 0);
    // Bouts de diagonale dans les coins, pour que le motif se raccorde
    g.moveTo(-1, 1);
    g.lineTo(1, -1);
    g.moveTo(taille - 1, taille + 1);
    g.lineTo(taille + 1, taille - 1);
    g.stroke();
    return chartTire.ctx.createPattern(motif, "repeat");
}

// [id, coefficient de consommation et d'usure, index pour le temps au tour]
// 4 % d'écart entre deux rythmes (10 % avant, trop fort : en fast pace avec
// 2,6 L/tour et 75 L, le réservoir se vidait au 27e tour au lieu du 28e).
const pace_array = [
    ["economy_pace", 0.88, 0],
    ["very_slow_pace", 0.92, 1],
    ["slow_pace", 0.96, 2],
    ["mid_pace", 1.0, 3],
    ["fast_pace", 1.04, 4],
    ["very_fast_pace", 1.08, 5],
    ["quali_pace", 1.12, 6]
];
const tire_array = [
    ["soft_tire", 1.2, 0.995, "rgba(200, 0, 0, 1)", "rgba(200, 0, 0, 0.05)"], ["medium_tire", 1, 1, "rgba(247, 206, 0, 1)", "rgba(247, 206, 0, 0.05)"], ["hard_tire", 0.8, 1.005, "rgba(255, 255, 255, 1)", "rgba(255, 255, 255, 0.05)"], ["wet_tire", 0.4, 1.08, "rgba(0, 140, 255, 1)", "rgba(0, 140, 255, 0.05)"]
];

function getSelectedRadioValue(name) {
    const selected = document.querySelector(`input[name="${name}"]:checked`);
    return selected ? selected.id : null;
}

function updateNumericInputs() {
    let filled = true;
    document.querySelectorAll('#page_tire input[type="number"]').forEach(input => {
    const id = input.id;
    const value = input.value;
    if (value === "") filled = false;
    inputValues[id] = value !== "" ? parseFloat(value) : null;
    });
    const waterInput = document.getElementById("thickness");
    inputValues["water_thickness"] = waterInput ? parseFloat(waterInput.value) : 0;

    if (filled) updateTireSimulation();
}

let dead_car_lap = 0
function updateTireSimulation() {
    const result = usage_Coef();
    if (!result || isNaN(result.coef)) return;

    const { coef, tirecolor, backgroundtirecolor, tire_compound, pace } = result;
    // Garde-fou : pas plus de 300 tours, même avec une usure minuscule.
    const laps = 300;
    const datafuel = [];
    let datatire = [];
    const paceId = getSelectedRadioValue("pace");
    const paceEntry = pace_array.find(([id]) => id === paceId);
    const paceFactor = paceEntry?.[1] ?? 1;

    // Une usure nulle ou négative ferait tourner la boucle à l'infini.
    if (coef <= 0) return;

    let dead_tire_lap = 0
    let tireWear = 100;
    while (tireWear > 0 && dead_tire_lap < laps) {
    tireWear -= coef;
    datatire.push(Math.max(tireWear, 0));
    dead_tire_lap += 1;
    }

    // Le graphique dure toute la vie des pneus
    const labels = Array.from({ length: dead_tire_lap }, (_, i) => `Lap ${i + 1}`);
    chartTire.data.labels = labels;
    chartTire.data.datasets[0].data = datatire;
    chartTire.data.datasets[0].borderColor = tirecolor;
    chartTire.data.datasets[0].backgroundColor = backgroundtirecolor;
    // Remplissage de chaque segment selon la gomme restante à la fin du segment
    const motifPneu = hachures(tirecolor);
    const motifCritique = hachures(GRIS_FONCE);
    chartTire.data.datasets[0].segment = {
        backgroundColor: (seg) => {
            const reste = seg.p1.parsed.y;
            if (reste < SEUIL_CRITIQUE) return motifCritique;
            if (reste < SEUIL_USURE) return motifPneu;
            return undefined;  // remplissage normal (couleur transparente du pneu)
        },
    };
    chartTire.update();

    // Niveau au départ de chaque relais (en % du réservoir)
    const fuelStart = inputValues["fuelselected"];
    // Champ "Tank Capacity" : valeur du jeu en piste (`majChampCapacite`).
    const fuelCapacity = inputValues["capacityTank"];
    const fuelPerLap = ((inputValues["prog_fuel_used"] * 100) / fuelCapacity) * paceFactor;

    // La simulation dure toute la vie des pneus : quand le réservoir est vide,
    // on ravitaille (retour au niveau de départ) et on repart sur les mêmes pneus.
    dead_car_lap = dead_tire_lap;
    // Sans capacité connue ou sans consommation, pas de simulation du carburant.
    if (fuelPerLap > 0 && Number.isFinite(fuelPerLap) && fuelStart > 0) {
        let fuellevel = fuelStart;
        for (let tour = 0; tour < dead_car_lap; tour++) {
            if (fuellevel <= 0) fuellevel = fuelStart;  // ravitaillement
            fuellevel -= fuelPerLap;
            datafuel.push(Math.max(fuellevel, 0));
        }
    }
    calcul_estimated_laptime(datatire, datafuel);
    chartTire.data.labels = labels;
    chartTire.data.datasets[1].data = datafuel;
    chartTire.update();
}


function usage_Coef() {
    const paceId = getSelectedRadioValue("pace");
    const tireId = getSelectedRadioValue("typetire");

    const paceEntry = pace_array.find(([id]) => id === paceId);
    const tireEntry = tire_array.find(([id]) => id === tireId);

    const tirecolor = tireEntry?.[3] ?? null;
    const backgroundtirecolor = tireEntry?.[4] ?? null;
    const pace = paceEntry?.[1] ?? null;
    const tire_compound = tireEntry?.[1] ?? null;

    const fl = inputValues["prog_tire_degradation_fl"];
    const fr = inputValues["prog_tire_degradation_fr"];
    const rl = inputValues["prog_tire_degradation_rl"];
    const rr = inputValues["prog_tire_degradation_rr"];

    if ([fl, fr, rl, rr].some(v => typeof v !== "number")) return null;
    if (pace === null || tire_compound === null) return null;

    const coef_degradation = (fl + fr + rl + rr) / 4;
    const coef = coef_degradation * pace * tire_compound;

    return { coef, tirecolor, backgroundtirecolor, tire_compound, pace };
}

// ----------------------- Estimation des temps au tour --------------------------- //
// Temps de chaque tour = temps du rythme choisi + effet des pneus + effet du
// carburant + eau. Début de relais : la voiture s'allège plus vite que les
// pneus ne s'usent, les temps baissent ; puis l'usure s'accélère et les temps
// remontent (courbe en U).
//
// Valeurs indicatives, à ajuster selon tes relevés :
const PERTE_PNEUS_FIN_DE_VIE = 1.5;  // s perdues à 20 % de gomme restante
const COURBURE_USURE = 2;            // 1 = perte linéaire ; plus grand = perte tardive et brutale
const GAIN_CARBURANT = 0.0001;       // fraction du temps au tour gagnée par litre en moins
                                     // (≈ 0,01 s par litre pour un tour de 100 s)
const PERTE_EAU_SLICK = 2.0;         // s perdues par mm d'eau en pneus slicks
const PERTE_EAU_PLUIE = 0.3;         // s perdues par mm d'eau en pneus pluie

// Perte de temps (s) due à l'usure, pour une gomme restante en %.
// 0 avec des pneus neufs, PERTE_PNEUS_FIN_DE_VIE à 20 %, et plus au-delà.
function perteUsure(gomme) {
    const usureRelative = (100 - gomme) / (100 - SEUIL_CRITIQUE);
    return PERTE_PNEUS_FIN_DE_VIE * Math.pow(usureRelative, COURBURE_USURE);
}

// Temps estimé de chaque tour sur toute la vie des pneus (`dead_car_lap`), à
// partir de la gomme restante (`datatire`, en %) et du carburant (`datafuel`,
// en % du réservoir, remis au niveau de départ à chaque ravitaillement).
//
// Références : "Average Lap Time" = rythme Regular avec un demi-réservoir et des
// pneus neufs ; "Quali Lap Time" = rythme Quali.
function calcul_estimated_laptime(datatire, datafuel) {
    const labels = Array.from({ length: dead_car_lap }, (_, i) => `Lap ${i + 1}`);
    const paceEntry = pace_array.find(([id]) => id === getSelectedRadioValue("pace"));
    const tireEntry = tire_array.find(([id]) => id === getSelectedRadioValue("typetire"));

    const avglap = inputValues["prog_avg_lap_time"];
    const qualilap = inputValues["prog_quali_lap_time"];
    const crans = paceEntry?.[2] ?? 3;        // 0 = Ultra Economy … 3 = Regular … 6 = Quali
    const coefGomme = tireEntry?.[2] ?? 1;    // soft plus rapide, hard et pluie plus lents
    const pneusPluie = tireEntry?.[0] === "wet_tire";
    const eau = inputValues["water_thickness"] || 0;
    const capacite = inputValues["capacityTank"] || 0;
    const fuelDepart = inputValues["fuelselected"] ?? 100;

    // Rythme : chaque cran vaut 1/3 de l'écart entre le temps moyen et la qualif
    // (Regular = temps moyen, Quali = temps de qualif, Ultra Economy = moyen + écart).
    const ecartParCran = (avglap - qualilap) / 3;
    const base = (avglap - (crans - 3) * ecartParCran) * coefGomme;
    const penaliteEau = eau * (pneusPluie ? PERTE_EAU_PLUIE : PERTE_EAU_SLICK);
    const gainParLitre = base * GAIN_CARBURANT;

    const datatime = [];
    for (let k = 0; k < dead_car_lap; k++) {
        // Valeurs au milieu du tour : moyenne entre le début et la fin du tour.
        const gommeDebut = k === 0 ? 100 : datatire[k - 1];
        const gomme = (gommeDebut + datatire[k]) / 2;
        // Réservoir vide à la fin du tour précédent : on a ravitaillé.
        const fuelDebut = (k === 0 || datafuel[k - 1] <= 0) ? fuelDepart : (datafuel[k - 1] ?? 0);
        const litres = ((fuelDebut + (datafuel[k] ?? 0)) / 2) * capacite / 100;

        const temps = base + penaliteEau + perteUsure(gomme)
            + (litres - capacite / 2) * gainParLitre;
        datatime.push(Math.round(temps * 1000) / 1000);
    }

    // Axe : au moins 3 s d'amplitude, pour ne pas grossir des écarts de quelques
    // dixièmes. Inversé : le plus rapide en haut.
    const y1 = chartTire.options.scales.y1;
    if (datatime.length > 0) {
        const min = Math.min(...datatime);
        const max = Math.max(...datatime);
        const milieu = (min + max) / 2;
        const demiAmplitude = Math.max((max - min) / 2 + 0.5, 1.5);
        y1.min = Math.floor((milieu - demiAmplitude) * 2) / 2;
        y1.max = Math.ceil((milieu + demiAmplitude) * 2) / 2;
    }
    y1.reverse = true;
    y1.beginAtZero = false;

    chartTire.data.labels = labels;
    chartTire.data.datasets[2].data = datatime;
    chartTire.update();
}

function bindEvents() {
    document.getElementById("fuelselected").addEventListener("input", updateNumericInputs);
    document.getElementById("thickness").addEventListener("input", updateNumericInputs);
    document.querySelectorAll('input[type="radio"][name="pace"], input[type="radio"][name="typetire"]').forEach(radio => {
    radio.addEventListener('change', () => {
        inputValues[radio.id] = true;
        updateNumericInputs();
    });
    });

    document.querySelectorAll('.inputs_category input[type="number"]').forEach(input => {
    input.addEventListener('input', updateNumericInputs);
    });
}

// Champ "Tank Capacity" : en piste, il affiche la capacité donnée par le jeu et
// est verrouillé ; hors piste, il redevient modifiable (et garde la dernière
// valeur du jeu).
function majChampCapacite(data) {
    const champ = document.getElementById("capacityTank");
    if (!champ) return;

    const capacite = data.capacityTank;
    const enPiste = data.RF2_running === "True" && data.pluginInjected === "True"
        && data.inCar === true && typeof capacite === "number" && capacite > 0;

    if (champ.disabled !== enPiste) {
        champ.disabled = enPiste;
        champ.title = enPiste ? "Value from the game: editable only when not on track" : "";
    }
    if (enPiste && Number(champ.value) !== capacite) {
        champ.value = capacite;
        updateNumericInputs();
    }
}

async function fetchTire_Data(data) {
    updateTempTire(data);
    updateEtatPneus(data);
}

// Températures des 4 pneus : surface et couche intérieure (intérieur, centre,
// extérieur du pneu) puis carcasse. Le serveur envoie `tireTemps` dans l'ordre
// avant gauche, avant droit, arrière gauche, arrière droit.
const nomsPneus = ["Front Left", "Front Right", "Rear Left", "Rear Right"];

function updateTempTire(data) {
    const tbody = document.getElementById("tireTempBody");
    if (!tbody || !Array.isArray(data.tireTemps)) return;

    const cellule = (x) => `<td>${typeof x === "number" ? x.toFixed(1) : "-"}</td>`;
    tbody.innerHTML = data.tireTemps.map((pneu, i) => `
        <tr>
            <td>${nomsPneus[i]}</td>
            ${pneu.surface.map(cellule).join("")}
            ${pneu.inner.map(cellule).join("")}
            ${cellule(pneu.carcass).replace("<td>", '<td class="temp-watch">')}
        </tr>`).join("");
}

// Vie, pression et crevaison des 4 pneus : un tableau, une ligne par pneu.
// rF2 donne la gomme *restante* (1 = pneu neuf) : vie = valeur × 100.
const CLES_PNEUS = ["front_Left", "front_Right", "rear_Left", "rear_Right"];

function updateEtatPneus(data) {
    const tbody = document.getElementById("tireStatusBody");
    if (!tbody) return;
    const vies = CLES_PNEUS.map(c => typeof data[`${c}_Wear`] === "number" ? data[`${c}_Wear`] * 100 : null);
    // Barre : ce qui reste du pneu (pleine = neuf)
    const cellulesVie = (v) => v === null ? `<td>-</td><td></td>` : `
        <td class="tire-status-num ${classeVie(v)}">${v.toFixed(1)} %</td>
        <td><div class="tire-status-bar"><div class="${classeVie(v)}" style="width:${Math.max(0, Math.min(100, v))}%"></div></div></td>`;

    // Perte moyenne par tour sur le relais en cours (serveur), et tours restants
    // jusqu'à 0 % à ce rythme
    const deg = data.tyreDegradation;
    const parTour = Array.isArray(deg?.perLap) ? deg.perLap : null;
    const dernierTour = Array.isArray(deg?.lastLap) ? deg.lastLap : null;
    const cellulesDegradation = (i) => {
        const p = parTour?.[i];
        if (typeof p !== "number") return `<td class="tire-status-num">-</td><td class="tire-status-num">-</td>`;
        const d = dernierTour?.[i];
        const restants = p > 0 && vies[i] !== null ? Math.floor(vies[i] / p) : null;
        return `<td class="tire-status-num" title="Average over the last ${deg.laps} lap${deg.laps > 1 ? "s" : ""} of this stint">
                ${p.toFixed(2)} %${typeof d === "number" ? ` <span class="tire-status-last">(${d.toFixed(2)})</span>` : ""}</td>
            <td class="tire-status-num">${restants === null ? "-" : restants}</td>`;
    };

    const lignes = CLES_PNEUS.map((cle, i) => {
        const pression = data[`${cle}_Pressure`];
        const creve = data[`${cle}_Flat`] && data[`${cle}_Flat`] !== "Ok";
        return `<tr${creve ? ' class="tire-status-flat"' : ""}>
            <td>${nomsPneus[i]}</td>
            ${cellulesVie(vies[i])}
            ${cellulesDegradation(i)}
            <td class="tire-status-num">${typeof pression === "number" ? `${pression.toFixed(2)} psi` : "-"}</td>
            <td>${creve ? "PUNCTURE" : `<span class="tire-status-ok">OK</span>`}</td>
        </tr>`;
    });
    const connues = vies.filter(v => v !== null);
    const moyenne = connues.length ? connues.reduce((a, b) => a + b, 0) / connues.length : null;
    const moyenneParTour = parTour ? parTour.reduce((a, b) => a + b, 0) / parTour.length : null;
    lignes.push(`<tr class="tire-status-average"><td>Average</td>${cellulesVie(moyenne)}
        <td class="tire-status-num">${moyenneParTour === null ? "" : `${moyenneParTour.toFixed(2)} %`}</td><td></td><td></td><td></td></tr>`);
    tbody.innerHTML = lignes.join("");
}

/* To add : switch of background image */
