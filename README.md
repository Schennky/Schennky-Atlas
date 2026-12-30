# Schennky Atlas

![Logo Schennky Atlas](assets/atlas-256.png)

> **Le bilan complet de ton PC Windows, et les corrections en un clic, toujours réversibles.**

*English — Schennky Atlas is a free and open-source Windows 10/11 toolkit. It audits your PC across seven areas (gaming performance, security, privacy, crashes, hardware, storage, network), explains every finding with its risk and expected impact, and applies only the fixes you choose. Every reversible change is logged and can be undone, even after closing the app. It also includes a multi-server speed test and a DNS benchmark that always picks primary and secondary resolvers from two different providers.*

Application graphique Rust pour Windows 10/11. C'est une **boîte à outils** qui fait le bilan du PC en sept modules et aide à corriger ce qui doit l'être, en trois étapes :

1. **Scan en lecture seule.** Au démarrage, l'application :
   - lit le registre ;
   - interroge WMI/CIM et les journaux d'événements avec PowerShell (`src\*.ps1`) ;
   - mesure la taille des dossiers à nettoyer.

   Le scan ne modifie rien. Seul le module réseau envoie du trafic : quelques pings et quelques requêtes DNS de test. Le speedtest et le benchmark DNS se lancent seulement à la demande. Le speedtest dure environ 1 minute et transfère quelques centaines de Mo.
2. **Classement.** Chaque point reçoit :
   - un statut : *Problème*, *Recommandé*, *Optionnel*, *Action manuelle*, *Information* ou *Déjà optimal* ;
   - un **risque** et un **impact estimé**, chacun expliqué.

   Chaque module reçoit aussi un **score sur 100**.
3. **Choix et application.** Tu actives les interrupteurs voulus, dans un ou plusieurs modules, puis tu confirmes. Chaque changement est appliqué, vérifié et, s'il est réversible, enregistré dans un journal pour pouvoir l'annuler.

L'interface a un thème sombre inspiré d'uiverse.io (`src\theme.rs`) :

- une barre latérale avec les modules et des badges ;
- une **Vue d'ensemble** qui regroupe les problèmes détectés et les scores ;
- une page par module.

## Les modules

| Module | Ce qui est vérifié | Ce qui est applicable depuis l'app |
|---|---|---|
| 🎮 **Performances en jeu** | Mode Jeu, enregistrement Game Bar, HAGS, jeux fenêtrés, mode d'alimentation, Power Throttling, MMCSS, services, accélération de la souris, HVCI | Réglages registre et mode d'alimentation |
| 🛡 **Bilan de sécurité** | Antivirus, protection en temps réel, protection contre les falsifications, pare-feu, dernière mise à jour, version de Windows, Secure Boot, TPM, BitLocker, intégrité mémoire, UAC, Bureau à distance, compte admin au quotidien, compte Invité, SMBv1, extensions de fichiers, exécution automatique, SmartScreen | UAC, Bureau à distance, extensions, exécution automatique. Le reste ouvre le bon écran. |
| 🔒 **Confidentialité** | ID publicitaire, expériences personnalisées, suggestions et applis sponsorisées, astuces, recherche web dans Démarrer, niveau de télémétrie, service DiagTrack, reconnaissance vocale en ligne, écriture manuscrite, applications ayant accès à la **caméra**, au **micro** et à la **position** (avec la date de dernière utilisation) | Réglages registre et service |
| 🩺 **Lenteurs et plantages** | Écrans bleus des 30 derniers jours, avec le code et son explication ; arrêts brutaux ; applications qui plantent ; erreurs matérielles WHEA ; resets du pilote graphique ; erreurs disque ; santé SMART ; temps depuis le démarrage ; redémarrage en attente ; démarrage rapide ; mémoire et CPU ; fichier d'échange ; programmes au démarrage | Démarrage rapide, programmes au démarrage |
| 🔧 **Vérification matérielle** | RAM à sa vitesse nominale (XMP/EXPO), double canal, barrettes mélangées, quantité ; écran à sa fréquence maximale ; **écran branché sur la carte mère au lieu de la carte graphique** ; lien PCIe du GPU ; pilote générique ou ancien ; âge du BIOS ; périphériques en erreur ; type de disque système ; TRIM | TRIM. Le reste est manuel (BIOS, câble, pilote). |
| 🧹 **Nettoyage du stockage** | Espace libre par lecteur, fichiers temporaires, caches (miniatures, DirectX, pilotes GPU, rapports d'erreurs, Windows Update…), Corbeille, Téléchargements volumineux, `Windows.old`, Assistant de stockage | Nettoyage des dossiers et de la Corbeille, Assistant de stockage |
| 🌐 **Diagnostic réseau** | Type de connexion, signal et bande Wi-Fi, VPN, latence et pertes vers la box et vers Internet, comparaison des serveurs DNS avec le DNS actuel, proxy. **Speedtest** sur 5 serveurs (Cloudflare, Scaleway, OVHcloud, Hetzner Nuremberg et Helsinki) avec la moyenne de latence, de débit descendant et de débit montant. Le débit montant est mesuré seulement sur Cloudflare et Scaleway. **Benchmark DNS** sur 14 résolveurs de 7 fournisseurs | Application des 2 DNS les plus rapides. Le DNS primaire et le secondaire viennent toujours de 2 fournisseurs différents. Administrateur requis, changement enregistré dans le journal |

L'onglet **Inventaire** résume :

- Windows, le CPU et la RAM ;
- les GPU, les disques et les volumes ;
- les informations qui n'ont pas pu être lues.

## Sécurité des changements

- **Relecture avant écriture.** Avant d'écrire, l'application relit chaque valeur. Si elle a changé depuis le scan, rien n'est écrit et un nouveau scan est demandé.
- **Tout ou rien.** Un changement qui touche plusieurs valeurs est annulé entièrement si une écriture échoue. Le résultat est ensuite relu pour être confirmé.
- **Journal.** Les changements de registre, d'alimentation et de DNS sont enregistrés avec leur valeur d'origine dans `%LOCALAPPDATA%\SchennkyAtlas\journal.json`. Un journal créé sous l'ancien nom (`SchennkyAuditor`) est repris automatiquement.
  - L'onglet **Journal** permet de les annuler un par un ou tous ensemble, même après fermeture de l'application.
  - L'annulation est refusée si un autre programme a modifié le réglage entre-temps.
- **Nettoyages irréversibles.** Les nettoyages sont marqués **Irréversible**. Ils ne passent pas par la Corbeille et ne sont pas journalisés.
  - Seuls les fichiers de plus de 24 h sont supprimés.
  - Les fichiers en cours d'utilisation sont ignorés.
  - L'écran de confirmation liste ces éléments à part.
- **Droits administrateur.** Les réglages machine (HKLM, services, DNS, dossiers système) demandent les droits administrateur. Utilise le bouton **Relancer en administrateur**.
- **Point de restauration.** Le bouton **Point de restauration** (administrateur) appelle `Checkpoint-Computer`.
- **Estimations.** Les impacts sont des estimations. Teste un réglage à la fois.

## Installation

Télécharge `SchennkyAtlas-Setup-<version>.exe` depuis la [dernière release](https://github.com/Schennky/Schennky-Atlas/releases/latest) et lance-le.

- L'application s'installe pour tous les utilisateurs dans `C:\Program Files\Schennky\Atlas` : l'installeur demande donc les droits administrateur.
- Elle se désinstalle depuis **Paramètres > Applications > Applications installées**. Le journal d'annulation (`%LOCALAPPDATA%\SchennkyAtlas`) est conservé.
- L'installeur n'est pas signé : Windows SmartScreen peut afficher « Windows a protégé votre ordinateur ». Clique sur **Informations complémentaires**, puis **Exécuter quand même**.

## Mises à jour

Au démarrage, l'application interroge la dernière release publiée sur GitHub. Le bas de la barre latérale indique la version installée et le résultat, et le lien **Rechercher les mises à jour** relance la vérification.

Quand une version plus récente existe, un bandeau la propose, avec ses nouveautés. **Installer la mise à jour** :

1. télécharge l'installeur joint à la release ;
2. vérifie sa taille et son empreinte SHA-256, publiée par GitHub ;
3. attend la fin d'un scan ou d'un changement en cours ;
4. ferme l'application, installe la mise à jour en mode silencieux (Windows demande les droits administrateur), puis relance l'application.

Les brouillons et les préversions (*pre-release*) ne sont jamais proposés. Les versions 0.x sont des **bêtas** : elles sont publiées comme des releases normales, avec « (bêta) » dans leur titre et dans l'application, pour être proposées en mise à jour.

## Publier une nouvelle version

1. Change `version` dans `Cargo.toml` (par exemple `0.2.0`), puis lance `cargo build` pour mettre à jour `Cargo.lock`.
2. Committe, puis crée et pousse le tag correspondant :

   ```powershell
   git tag v0.2.0
   git push origin main v0.2.0
   ```

3. Le workflow [`.github/workflows/release.yml`](.github/workflows/release.yml) vérifie que le tag correspond à `Cargo.toml`, lance les tests, compile l'application et l'installeur, puis publie la release avec `SchennkyAtlas-Setup-0.2.0.exe`. Les notes de version sont générées automatiquement et modifiables ensuite sur GitHub.

Pour créer l'installeur en local, installe [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`winget install JRSoftware.InnoSetup`), puis lance, après `cargo build --release` :

```powershell
ISCC.exe /DAppVersion=0.2.0 installer\atlas.iss
```

L'installeur est créé dans `target\installer\`.

## Compilation et lancement

1. Installe Rust stable (`rustup`) ainsi que les outils de build C++ de Visual Studio avec le SDK Windows.
2. Lance `cargo build --release`. L'exécutable est créé dans `target\release\schennky-atlas.exe`. Ferme l'application avant de recompiler.

## Logo

Le dossier `assets\` contient l'icône de l'application :

- `atlas-logo.png` : version haute définition (1024 px, fond transparent) ;
- `atlas-256.png` : version intégrée à l'exécutable pour la fenêtre et la barre latérale ;
- `atlas.ico` : icône Windows multi-tailles (16 à 256 px), intégrée à l'exécutable par `build.rs` via `winresource`.

La base carrée anthracite avec le S métallique est commune à la gamme Schennky. Seul le médaillon rond central change d'une application à l'autre.

## Tests

- `cargo test` : tests unitaires sur un registre simulé. Ils ne modifient pas le PC.
- `cargo test -- --ignored --nocapture` : exécute le scan réel en lecture seule et affiche les résultats de tous les modules. Ce mode teste aussi l'écriture puis l'annulation dans une clé jetable `HKCU\Software\SchennkyAtlasTest`, supprimée à la fin. Il lance aussi un vrai speedtest et un vrai benchmark DNS (environ 1 minute).

## Contribuer

Les rapports de bug, les idées et les pull requests sont les bienvenus : voir [CONTRIBUTING.md](CONTRIBUTING.md). Pour une faille de sécurité, suis la [politique de sécurité](SECURITY.md).

## Licence

Copyright (C) 2026 Schennky

Schennky Atlas est un logiciel libre, distribué sous la **licence publique générale GNU, version 3 ou ultérieure** (GPL-3.0-or-later). Le texte complet se trouve dans le fichier [LICENSE](LICENSE).

- Tu peux utiliser, étudier, modifier et redistribuer ce logiciel, y compris à des fins commerciales.
- Toute version modifiée qui est redistribuée doit l'être sous la même licence, avec son code source et en conservant les mentions de copyright.
- Le logiciel est fourni **sans aucune garantie**. Crée un point de restauration avant d'appliquer des changements.

Les bibliothèques utilisées (eframe, serde, ureq, winreg, winresource…) sont sous licence MIT ou Apache-2.0, compatibles avec la GPL-3.0.
