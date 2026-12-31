// ───────────────────────────── Interface téléphone ─────────────────────────────
// Sur un écran étroit, la page PC est cachée (CSS) et remplacée par cette
// interface : une barre du haut (drapeau, séance, temps restant), un onglet
// affiché et une barre d'onglets en bas. Elle lit le même `etat` que la page
// PC (script.js) ; seul l'onglet affiché est reconstruit.

const ecranMobile = window.matchMedia("(max-width: 760px)");
let ongletMobile = localStorage.getItem("mobileTab") || "race";
let maClasseSeule = localStorage.getItem("mobileMyClass") !== "0";

const COULEURS_DRAPEAU = {
    GREEN: ["#1f9d55", "#fff"],
    BLUE: ["#1d5fd6", "#fff"],
    FCY: ["#f2c200", "#000"],
    STOPPED: ["#d62f2f", "#fff"],
    CHEQUERED: ["#000", "#fff"],
    DSQ: ["#fff", "#000"],
};

// ---- Petits outils ----
const mNombre = (x, dec = 0) => (typeof x === "number" && Number.isFinite(x) ? x.toFixed(dec) : "-");
const mSigne = (x, dec = 2) => (typeof x === "number" ? `${x > 0 ? "+" : x < 0 ? "−" : ""}${Math.abs(x).toFixed(dec)}` : "-");
const mClasseDelta = (x) => (typeof x !== "number" ? "" : x < 0 ? "m-good" : x > 0 ? "m-bad" : "");

function mCarte(titre, contenu, classe = "") {
    return `<section class="m-card ${classe}">${titre ? `<h3>${titre}</h3>` : ""}${contenu}</section>`;
}

// Valeur avec libellé, petite ou grande
function mStat(libelle, valeur, options = {}) {
    const { unite = "", detail = "", classe = "" } = options;
    return `<div class="m-stat ${classe}">
        <span class="m-label">${libelle}</span>
        <span class="m-value">${valeur}${unite ? `<small>${unite}</small>` : ""}</span>
        ${detail ? `<span class="m-detail">${detail}</span>` : ""}
    </div>`;
}

// Jauge 0..1, rouge sous `alerte`
function mJauge(part, alerte = 0.15) {
    if (typeof part !== "number" || !Number.isFinite(part)) return "";
    const p = Math.max(0, Math.min(1, part));
    const couleur = p < alerte ? "#e74c3c" : p < alerte * 2 ? "#f5a623" : "#3ba3ff";
    return `<div class="m-gauge"><div style="width:${p * 100}%;background:${couleur}"></div></div>`;
}

function mVide(message) {
    return `<div class="m-empty">${message}</div>`;
}

const mEnPiste = (d) => d.RF2_running === "True" && d.pluginInjected === "True" && d.inCar === true;

// Catégorie du joueur, d'après le classement
function mMaCategorie(d) {
    return (d.leaderboard ?? []).find(l => l.name === d.driverName)?.category;
}

// ---- Barre du haut ----
function mBarreHaut(d) {
    const drapeau = document.getElementById("m_flag");
    const seance = document.getElementById("m_session");
    if (d.RF2_running !== "True") {
        drapeau.textContent = "LMU NOT RUNNING";
        drapeau.style.background = "#555";
        drapeau.style.color = "#fff";
        seance.innerHTML = "";
        return;
    }
    if (d.pluginInjected !== "True") {
        drapeau.textContent = "PLUGIN NOT LOADED";
        drapeau.style.background = "#555";
        drapeau.style.color = "#fff";
    } else {
        const flag = d.currentFlag ?? "-";
        const [fond, texte] = COULEURS_DRAPEAU[flag] ?? ["#444", "#fff"];
        drapeau.textContent = flag === "NOTHING" ? "NO FLAG" : flag;
        drapeau.style.background = fond;
        drapeau.style.color = texte;
    }
    const restant = d.lmu?.sessionTimeRemaining;
    seance.innerHTML = `
        <span class="m-session-name">${esc(d.sessionType ?? "-")}</span>
        <span class="m-session-track">${esc(d.trackName ?? "")}</span>
        <span class="m-session-time">${typeof restant === "number" ? duree(restant) : "-"}</span>`;
}

function mobileDeconnecte() {
    const drapeau = document.getElementById("m_flag");
    if (!drapeau) return;
    drapeau.textContent = "CONNECTION LOST · RECONNECTING…";
    drapeau.style.background = "#7a1f1f";
    drapeau.style.color = "#fff";
}

// ---- Onglet Course ----
function mOngletCourse(d) {
    if (!mEnPiste(d)) return mVide("Not in the car.<br>Race data will appear once you are on track.");
    const lmu = d.lmu ?? {}, g = d.garage ?? {};

    // Position
    let classe = "";
    if (typeof g.placeInClass === "number") {
        const ecart = g.placeInClass === 1 ? "class leader"
            : g.lapsToClassLeader > 0 ? `+${g.lapsToClassLeader} lap${g.lapsToClassLeader > 1 ? "s" : ""}`
            : `+${mNombre(g.gapToClassLeader, 1)} s`;
        classe = `Class P${g.placeInClass} · ${ecart}`;
    }
    const tours = `${esc(d.lap ?? "-")}${d.total_laps && d.total_laps !== "-" ? ` / ${esc(d.total_laps)}` : ""}`;
    const position = mCarte("", `
        <div class="m-hero">
            <div>
                <div class="m-pos">P${esc(d.position ?? "-")}</div>
                <div class="m-detail">${classe}</div>
            </div>
            <div class="m-hero-right">
                ${mStat("Lap", tours)}
            </div>
        </div>`);

    // Delta
    const delta = lmu.deltaBest;
    const invalide = lmu.lapInvalidated ? `<div class="m-banner m-banner-bad">LAP INVALIDATED</div>` : "";
    const deltaDernier = typeof d.delta_last_lap === "number" ? d.delta_last_lap : null;
    const chrono = mCarte("Live delta", `
        ${invalide}
        <div class="m-delta ${mClasseDelta(delta)}">${mSigne(delta, 3)}</div>
        <div class="m-row">
            ${mStat("Last lap", tempsTour(d.last_lap), {
                detail: deltaDernier === null ? "" : `<span class="${mClasseDelta(deltaDernier)}">${mSigne(deltaDernier, 3)} s</span>`,
            })}
            ${mStat("Best lap", tempsTour(d.best_lap))}
        </div>`);

    // Écarts
    const ecart = (x, signe) => (typeof x === "number" && x > 0 ? `${signe}${x.toFixed(2)}` : "-");
    const ecarts = mCarte("Gaps", `
        <div class="m-row">
            ${mStat("Position ahead", ecart(lmu.gapPlaceAhead, "−"), { unite: typeof lmu.gapPlaceAhead === "number" && lmu.gapPlaceAhead > 0 ? "s" : "", detail: `on track ${ecart(lmu.gapCarAhead, "−")}` })}
            ${mStat("Position behind", ecart(lmu.gapPlaceBehind, "+"), { unite: typeof lmu.gapPlaceBehind === "number" && lmu.gapPlaceBehind > 0 ? "s" : "", detail: `on track ${ecart(lmu.gapCarBehind, "+")}` })}
        </div>`);

    // Trafic proche
    const trafic = [];
    if (d.warn_infront === "True") {
        trafic.push(`<div class="m-banner m-banner-ahead">▲ ${esc(messageTrafic(
            positionDansCategorie(d, d.veih_clother_infront, d.class_pos_infront), d.cat_clother_infront, d.max_dist_infront, d.nbr_veih_infront, d.catch_infront))}</div>`);
    }
    if (d.warn_behind === "True") {
        trafic.push(`<div class="m-banner m-banner-behind">▼ ${esc(messageTrafic(
            positionDansCategorie(d, d.veih_clother_behind, d.class_pos_behind), d.cat_clother_behind, d.max_dist_behind, d.nbr_veih_behind, d.catch_behind))}</div>`);
    }

    return [position, trafic.join(""), chrono, ecarts, mEnergie(d), mCourseInfos(d)].join("");
}

// Carburant et énergie virtuelle
function mEnergie(d) {
    const capacite = typeof d.capacityTank === "number" && d.capacityTank > 0 ? d.capacityTank : null;
    const ve = d.garage?.virtualEnergy;
    const carburant = `
        <div class="m-gauge-line">
            <span class="m-label">Fuel</span>
            <span class="m-value-sm">${mNombre(d.fuel, 1)}<small>${capacite ? ` / ${mNombre(capacite)} L` : " L"}</small></span>
        </div>
        ${capacite ? mJauge(d.fuel / capacite) : ""}`;
    const virtuelle = typeof ve === "number" ? `
        <div class="m-gauge-line">
            <span class="m-label">Virtual energy</span>
            <span class="m-value-sm">${mNombre(ve, 1)}<small> %</small></span>
        </div>
        ${mJauge(ve / 100)}` : "";
    return mCarte("Energy", `
        ${virtuelle}${carburant}
        <div class="m-row">
            ${mStat("Laps left", esc(d.fuelEstimation ?? "-"))}
            ${mStat("Fuel / lap", esc(d.fuelUsedAverage ?? "-"))}
        </div>`);
}

function mCourseInfos(d) {
    const lmu = d.lmu ?? {};
    let limites = "-";
    if (typeof lmu.trackLimitPoints === "number") {
        limites = typeof lmu.trackLimitPointsPerPenalty === "number"
            ? `${lmu.trackLimitPoints}<small> / ${lmu.trackLimitPointsPerPenalty}</small>` : `${lmu.trackLimitPoints}`;
    }
    const penalites = typeof d.penalties === "number" ? d.penalties : "-";
    const arret = d.garage?.pitStopTime;
    return mCarte("", `<div class="m-row m-row-3">
        ${mStat("Track limits", limites, { classe: lmu.trackLimitPoints > 0 ? "m-warn" : "" })}
        ${mStat("Penalties", penalites, { classe: penalites > 0 ? "m-alert" : "" })}
        ${mStat("Pit stop", mNombre(arret, 1), { unite: typeof arret === "number" ? "s" : "" })}
    </div>`);
}

// ---- Onglet Classement ----
function mOngletClassement(d) {
    const tous = d.leaderboard ?? [];
    if (tous.length === 0) return mVide("No leaderboard yet.");
    const maCategorie = mMaCategorie(d);
    const filtre = maClasseSeule && maCategorie;
    const lignes = filtre ? tous.filter(l => l.category === maCategorie) : tous;

    const meilleurs = {};
    for (const l of tous) {
        if (typeof l.bestLap === "number" && l.bestLap > 0 && !(meilleurs[l.category] <= l.bestLap)) meilleurs[l.category] = l.bestLap;
    }
    const placesClasse = {};

    const html = lignes.map(l => {
        placesClasse[l.category] = (placesClasse[l.category] ?? 0) + 1;
        const moi = l.name === d.driverName;
        // Place dans la classe (le classement est trié par place générale)
        const pc = filtre ? placesClasse[l.category] : tous.filter(x => x.category === l.category && x.place <= l.place).length;
        let droite;
        if (moi) droite = `<span class="m-you">YOU</span>`;
        else if (typeof l.gapToPlayer === "number") droite = `<span class="${l.gapToPlayer > 0 ? "m-good" : "m-bad"}">${mSigne(l.gapToPlayer, 1)}</span>`;
        else droite = l.interval === "-" ? "-" : `+${esc(l.interval)}`;
        const veHtml = typeof l.virtualEnergy === "number"
            ? `<span class="m-lb-ve">${mJauge(l.virtualEnergy / 100, 0.1)}<span>${l.virtualEnergy}%</span></span>` : "";
        const dernier = typeof l.lastLap === "number"
            ? `<span class="${Math.abs(l.lastLap - meilleurs[l.category]) < 0.0005 ? "lap-class-best" : Math.abs(l.lastLap - l.bestLap) < 0.0005 ? "lap-personal-best" : ""}">${tempsTour(l.lastLap)}</span>` : "-";
        return `<div class="m-lb-row ${classeCategorie(l.category)} ${moi ? "m-lb-me" : ""}">
            <div class="m-lb-pos"><span>${pc}</span><small>${esc(l.place)}</small></div>
            <div class="m-lb-main">
                <div class="m-lb-name">${esc(l.name)}</div>
                <div class="m-lb-sub">${esc(l.model || l.category)} · ${dernier}</div>
            </div>
            ${Array.isArray(l.tyres) ? pneusRoues(l.tyres, l.tyreLife) : ""}
            <div class="m-lb-side">
                <div class="m-lb-gap">${droite}</div>
                ${veHtml}
            </div>
        </div>`;
    }).join("");

    const bascule = maCategorie ? `
        <div class="m-toggle">
            <button data-myclass="1" class="${maClasseSeule ? "active" : ""}">${esc(maCategorie)}</button>
            <button data-myclass="0" class="${maClasseSeule ? "" : "active"}">All classes</button>
        </div>` : "";
    return `${bascule}<div class="m-lb-head"><span>Class / overall</span><span>${d.sessionType === "Race" ? "Gap to you" : "Interval"}</span></div>
        <div class="m-lb">${html}</div>`;
}

// ---- Onglet Voiture ----
function mOngletVoiture(d) {
    if (!mEnPiste(d)) return mVide("Not in the car.");
    const e = d.electronics;
    let electronique;
    if (!e) {
        electronique = mVide(`Unavailable: ${esc(d.electronicsInfo ?? "unknown reason")}`);
    } else {
        const tuiles = REGLAGES_VOITURE
            .filter(([cle]) => Array.isArray(e[cle]))
            .map(([cle, nom, actif]) => {
                const [valeur, max] = e[cle];
                return `<div class="m-tile ${actif && e[actif] ? "m-tile-active" : ""}">
                    <span class="m-label">${nom}</span>
                    <span class="m-value-sm">${valeur}<small> / ${max}</small></span>
                    ${max > 0 ? mJauge(valeur / max, 0) : ""}
                </div>`;
            });
        electronique = tuiles.length ? `<div class="m-grid">${tuiles.join("")}</div>` : mVide("No adjustable electronics");
    }

    const surchauffe = d.isOverheating === "True";
    const arriere = d.rearBreakBias;
    const rapport = d.gear === -1 ? "R" : d.gear === 0 ? "N" : d.gear;
    const mecanique = `<div class="m-grid">
        ${mStat("Oil", mNombre(d.oilTemp, 1), { unite: "°C", classe: surchauffe ? "m-alert" : "" })}
        ${mStat("Water", mNombre(d.waterTemp, 1), { unite: "°C", classe: surchauffe ? "m-alert" : "" })}
        ${mStat("Brake bias", mNombre(100 - arriere, 1), { unite: "%", detail: "front" })}
        ${mStat("Gear", esc(rapport ?? "-"), { detail: `${mNombre(d.speed)} km/h` })}
        ${mStat("Pit limiter", esc(d.speedLimiter ?? "-"), { classe: d.speedLimiter === "On" ? "m-on" : "" })}
        ${mStat("Headlights", esc(d.headlights ?? "-"), { classe: d.headlights === "On" ? "m-on" : "" })}
    </div>`;
    return mCarte("Electronics", electronique) + mCarte("Car", mecanique) + mEnergie(d);
}

// ---- Onglet Pneus ----
function mOngletPneus(d) {
    if (!mEnPiste(d)) return mVide("Not in the car.");
    const roues = [
        ["FL", "front_Left"], ["FR", "front_Right"], ["RL", "rear_Left"], ["RR", "rear_Right"],
    ];
    const temps = Array.isArray(d.tireTemps) ? d.tireTemps : [];
    const cartes = roues.map(([court, cle], i) => {
        const restant = d[`${cle}_Wear`];          // 1 = neuf
        const pression = d[`${cle}_Pressure`];
        const crevaison = d[`${cle}_Flat`];
        const t = temps[i];
        const surface = Array.isArray(t?.surface) && t.surface.every(x => typeof x === "number")
            ? t.surface.reduce((a, b) => a + b, 0) / t.surface.length : null;
        const vie = typeof restant === "number" ? restant * 100 : null; // 100 = neuf
        const creve = crevaison && crevaison !== "Ok";
        return `<div class="m-tyre ${creve ? "m-tyre-flat" : ""}">
            <div class="m-tyre-head"><strong>${court}</strong>${creve ? `<span class="m-bad">FLAT</span>` : ""}</div>
            <div class="m-tyre-wear ${vie === null ? "" : classeVie(vie)}">${mNombre(vie, 1)}<small>% life</small></div>
            ${vie === null ? "" : `<div class="m-gauge"><div class="${classeVie(vie)}" style="width:${Math.max(0, Math.min(100, vie))}%;background:currentColor"></div></div>`}
            <div class="m-tyre-line"><span>Pressure</span><strong>${mNombre(pression, 2)} <small>psi</small></strong></div>
            <div class="m-tyre-line"><span>Surface</span><strong>${mNombre(surface, 0)} <small>°C</small></strong></div>
            <div class="m-tyre-line"><span>Carcass</span><strong>${mNombre(t?.carcass, 0)} <small>°C</small></strong></div>
            ${Array.isArray(t?.surface) ? `<div class="m-tyre-band">${t.surface.map(x => `<span>${mNombre(x, 0)}</span>`).join("")}</div>` : ""}
        </div>`;
    }).join("");
    return mCarte("Tyres", `<div class="m-tyres">${cartes}</div>
        <p class="m-note">Surface temperatures: inside · middle · outside</p>`);
}

// ---- Onglet Météo ----
function mOngletMeteo(d) {
    const f = d.forecast;
    const maintenant = f?.now;
    const ciel = maintenant
        ? `<div class="m-sky">${iconeCiel(maintenant, d.garage?.timeOfDay)}<span>${esc(maintenant.sky ?? "-")}</span></div>` : "";
    const pluie = maintenant && typeof maintenant.rainChance === "number" ? maintenant.rainChance : d.raining;
    const actuel = mCarte("Now", `${ciel}
        <div class="m-grid">
            ${mStat("Air", mNombre(d.ambiantTemp, 1), { unite: "°C" })}
            ${mStat("Track", mNombre(d.trackTemp, 1), { unite: "°C" })}
            ${mStat(maintenant ? "Rain chance" : "Rain", mNombre(pluie), { unite: "%" })}
            ${mStat("Track wetness", mNombre(d.avgPathWetness), { unite: "%", detail: `min ${mNombre(d.minPathWetness)} · max ${mNombre(d.maxPathWetness)}` })}
        </div>`);

    let previsions;
    if (f && Array.isArray(f.points)) {
        const heureMaintenant = d.garage?.timeOfDay;
        const heure = (at) => (typeof heureMaintenant === "number" ? heureMaintenant + (at - f.elapsed) : undefined);
        previsions = mCarte(`Forecast · ${NOMS_SEANCES[f.session] ?? esc(f.session)}`, `<div class="m-forecast">${
            f.points.map((p, i) => `<div class="m-fc ${p.past ? "m-fc-past" : ""}">
                <span class="m-label">${NOMS_POINTS[i]}</span>
                <small>${duree(p.at)}</small>
                ${iconeCiel(p, heure(p.at))}
                <strong>${mNombre(p.temperature)}°</strong>
                <span class="m-fc-rain">${mNombre(p.rainChance)}%</span>
            </div>`).join("")
        }</div>`);
    } else {
        previsions = mCarte("Forecast", mVide(`Unavailable: ${esc(d.forecastInfo ?? "no data yet")}`));
    }
    return actuel + previsions;
}

const ONGLETS_MOBILE = {
    race: mOngletCourse,
    board: mOngletClassement,
    car: mOngletVoiture,
    tyres: mOngletPneus,
    weather: mOngletMeteo,
};

function majMobile(d) {
    if (!ecranMobile.matches) return;
    mBarreHaut(d);
    const contenu = document.getElementById("m_content");
    const rendu = (ONGLETS_MOBILE[ongletMobile] ?? mOngletCourse)(d);
    // Ne touche au DOM que si ça a changé (garde le défilement et évite le clignotement)
    if (contenu.dataset.rendu !== rendu) {
        contenu.innerHTML = rendu;
        contenu.dataset.rendu = rendu;
    }
}

function choisirOngletMobile(nom) {
    if (!ONGLETS_MOBILE[nom]) nom = "race";
    ongletMobile = nom;
    localStorage.setItem("mobileTab", nom);
    document.querySelectorAll(".m-nav button").forEach(b => b.classList.toggle("active", b.dataset.tab === nom));
    window.scrollTo(0, 0);
    majMobile(etat);
}

(function initMobile() {
    document.querySelectorAll(".m-nav button").forEach(b =>
        b.addEventListener("click", () => choisirOngletMobile(b.dataset.tab)));
    document.getElementById("m_content").addEventListener("click", (e) => {
        const bouton = e.target.closest("[data-myclass]");
        if (!bouton) return;
        maClasseSeule = bouton.dataset.myclass === "1";
        localStorage.setItem("mobileMyClass", maClasseSeule ? "1" : "0");
        majMobile(etat);
    });
    // Passage PC ↔ téléphone (rotation, fenêtre redimensionnée)
    ecranMobile.addEventListener("change", () => majMobile(etat));
    choisirOngletMobile(ongletMobile);
})();
