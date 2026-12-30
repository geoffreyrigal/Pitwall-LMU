# Pitwall LMU (Rust)

Lit la mémoire partagée de Le Mans Ultimate et pousse la télémétrie aux
navigateurs par WebSocket.

## Installer (PC de jeu, Windows)

Fabriquer l'installateur (une commande, depuis `LMU_Rust`) :

```powershell
powershell -ExecutionPolicy Bypass -File .\build-installer.ps1
```

Il compile `pitwall.exe` (le site `static/` est intégré dedans), télécharge
`cloudflared.exe`, copie le plugin `rFactor2SharedMemoryMapPlugin64.dll` depuis
ton jeu, installe Inno Setup si besoin et produit `dist\PitwallSetup.exe`.

Au démarrage, `pitwall.exe` vérifie que ce plugin est dans `Le Mans Ultimate\Plugins`
et activé dans `UserData\player\CustomPluginVariables.JSON` ; sinon il le copie et
l'active (jeu fermé uniquement ; sauvegarde du fichier d'origine en
`CustomPluginVariables.JSON.pitwall-backup`).

Sur le PC de jeu : lancer `PitwallSetup.exe` (pas de droits administrateur),
puis l'icône **Pitwall LMU** du Bureau. La fenêtre demande le code d'accès
(Entrée garde le précédent), ouvre le tunnel Cloudflare et affiche le lien à
donner aux amis (copié dans le presse-papiers). Ils ouvrent le lien et tapent
le code. Fermer la fenêtre arrête tout.

## Lancer depuis les sources

```powershell
cd LMU_Rust
cargo run --release --bin pitwall
```

En debug (`cargo run --bin pitwall`), le site est lu dans `static/` à chaque
requête : une modification se voit en rechargeant la page, sans recompiler.

Options (`cargo run --release --bin pitwall -- --help`) :

| Option | Défaut | Rôle |
|---|---|---|
| `--adresse` | `127.0.0.1:50000` | Adresse d'écoute |
| `--token` / `PITWALL_TOKEN` | demandé au lancement | Code d'accès au site |
| `--no-tunnel` | tunnel lancé | Pas de tunnel Cloudflare (site local seulement) |
| `--hz` | `20` | Envois par seconde (télémétrie) |

Le classement, la météo et les infos de session partent à ~2 Hz ; le reste à `--hz`.

`cargo run --bin get_data` affiche une lecture brute, pour vérifier la mémoire partagée.

## Accès depuis internet : Cloudflare Tunnel

Rien à ouvrir sur la box : `cloudflared` établit une connexion sortante vers Cloudflare.

**Sans rien configurer**, Pitwall ouvre un tunnel temporaire
`https://xxx.trycloudflare.com` : nouvelle adresse à chaque lancement.

**Adresse fixe sur ton domaine** (une seule fois) :

1. Acheter un domaine chez Cloudflare (Domain Registration).
2. Tableau de bord Cloudflare → **Zero Trust** → **Networks** → **Tunnels** →
   **Create a tunnel** → type **Cloudflared** → nom `pitwall`.
3. Sur l'écran d'installation, copier la commande Windows
   (`cloudflared.exe service install eyJ…`) — **ne pas l'exécuter**.
4. **Public Hostname** : sous-domaine `pitwall`, ton domaine, service
   **HTTP** `127.0.0.1:50000`. Enregistrer.
5. Lancer une fois `pitwall.exe --setup-tunnel` : coller l'adresse
   (`pitwall.mondomaine.com`) puis la commande copiée à l'étape 3.

Ensuite, un double-clic suffit : `Link : https://pitwall.mondomaine.com`, toujours
la même. `--quick-tunnel` force le lien temporaire ; `--setup-tunnel` change le
tunnel enregistré (`%APPDATA%\Pitwall\tunnel.json`, contient le jeton secret du tunnel).
