# Contribuer à Schennky Atlas

Merci de ton intérêt pour le projet ! *English speakers are welcome too: issues and pull requests can be written in English.*

## Signaler un bug ou proposer une idée

Ouvre une [issue](https://github.com/Schennky/Schennky-Atlas/issues/new/choose) avec le modèle adapté. Indique toujours la version d'Atlas et la version de Windows.

**Faille de sécurité :** ne crée pas d'issue publique. Suis plutôt la [politique de sécurité](SECURITY.md).

## Proposer du code

1. Pour un changement important, ouvre d'abord une issue pour en discuter.
2. Crée un fork, puis une branche à partir de `main`.
3. Vérifie que `cargo test` réussit et que `cargo build --release` ne produit aucun avertissement.
4. Ouvre une pull request vers `main` et remplis la liste de vérifications.

## Compilation

1. Installe Rust stable (`rustup`) ainsi que les outils de build C++ de Visual Studio avec le SDK Windows.
2. Lance `cargo build --release`. L'exécutable est créé dans `target\release\schennky-atlas.exe`. Ferme l'application avant de recompiler.

## Fonctionnement

1. **Scan en lecture seule.** L'application lit le registre, interroge WMI/CIM et les journaux d'événements avec PowerShell (`src\*.ps1`) et mesure la taille des dossiers à nettoyer. Seul le module réseau envoie du trafic : quelques pings et requêtes DNS. Le speedtest (5 serveurs : Cloudflare, Scaleway, OVHcloud, Hetzner Nuremberg et Helsinki ; débit montant mesuré sur Cloudflare et Scaleway) et le benchmark DNS ne se lancent qu'à la demande.
2. **Application.** Avant d'écrire, l'application relit chaque valeur. Si elle a changé depuis le scan, rien n'est écrit et un nouveau scan est demandé. Un changement qui touche plusieurs valeurs est annulé entièrement si une écriture échoue, puis le résultat est relu.
3. **Journal.** Les changements de registre, d'alimentation et de DNS sont enregistrés avec leur valeur d'origine dans `%LOCALAPPDATA%\SchennkyAtlas\journal.json` (un journal créé sous l'ancien nom `SchennkyAuditor` est repris). L'annulation est refusée si un autre programme a modifié le réglage entre-temps. Le journal est conservé à la désinstallation.
4. **Point de restauration.** Le bouton appelle `Checkpoint-Computer`.

L'interface utilise un thème sombre inspiré d'uiverse.io (`src\theme.rs`).

## Tests

- `cargo test` : tests unitaires sur un registre simulé. Ils ne modifient pas le PC.
- `cargo test -- --ignored --nocapture` : exécute le scan réel en lecture seule et affiche les résultats de tous les modules. Ce mode teste aussi l'écriture puis l'annulation dans une clé jetable `HKCU\Software\SchennkyAtlasTest`, supprimée à la fin. Il lance aussi un vrai speedtest et un vrai benchmark DNS (environ 1 minute).

## Mises à jour

Au démarrage, l'application interroge la dernière release GitHub (`src\update.rs`). Les brouillons et les préversions (*pre-release*) sont ignorés : les versions 0.x sont donc publiées comme des releases normales, avec « (bêta) » dans leur titre.

Pour installer une mise à jour, l'application :

1. télécharge l'installeur `SchennkyAtlas-Setup-*.exe` joint à la release ;
2. vérifie sa taille et son empreinte SHA-256, publiée par GitHub ;
3. attend la fin d'un scan ou d'un changement en cours ;
4. se ferme, lance l'installeur en mode silencieux avec `/UPDATE`, puis l'installeur relance l'application sans droits administrateur.

L'installeur Inno Setup (`installer\atlas.iss`) installe l'application pour tous les utilisateurs dans `C:\Program Files\Schennky\Atlas`. Ne change jamais son `AppId`.

## Publier une nouvelle version

1. Change `version` dans `Cargo.toml` (par exemple `0.2.0`), puis lance `cargo build` pour mettre à jour `Cargo.lock`.
2. Committe, puis crée et pousse le tag correspondant :

   ```powershell
   git tag v0.2.0
   git push origin main v0.2.0
   ```

3. Le workflow [`.github/workflows/release.yml`](.github/workflows/release.yml) vérifie que le tag correspond à `Cargo.toml`, lance les tests, compile l'application et l'installeur, puis publie la release avec `SchennkyAtlas-Setup-0.2.0.exe`. Les notes de version sont générées automatiquement et modifiables ensuite sur GitHub.

Les tags `v*` sont protégés : un tag publié ne peut plus être supprimé ni déplacé. Si le workflow échoue pour une raison extérieure au code du tag, corrige le workflow sur `main`, puis relance la publication depuis **Actions > Release > Run workflow** en indiquant le tag. Si le code du tag est en cause, publie une nouvelle version.

Le dépôt est au format SHA-256 : `actions/checkout` ne fonctionne pas, le workflow récupère le code avec `git clone`.

Pour créer l'installeur en local, installe [Inno Setup 6](https://jrsoftware.org/isinfo.php) (`winget install JRSoftware.InnoSetup`), puis lance, après `cargo build --release` :

```powershell
ISCC.exe /DAppVersion=0.2.0 installer\atlas.iss
```

L'installeur est créé dans `target\installer\`.

## Logo

Le dossier `assets\` contient l'icône de l'application :

- `atlas-logo.png` : version haute définition (1024 px, fond transparent) ;
- `atlas-256.png` : version intégrée à l'exécutable pour la fenêtre et la barre latérale ;
- `atlas.ico` : icône Windows multi-tailles (16 à 256 px), intégrée à l'exécutable par `build.rs` via `winresource`.

La base carrée anthracite avec le S métallique est commune à la gamme Schennky. Seul le médaillon rond central change d'une application à l'autre.

## Règles du projet

- **Tout changement est réversible.** Une modification du PC doit :
  - relire la valeur avant d'écrire ;
  - être appliquée entièrement ou pas du tout ;
  - être enregistrée dans le journal avec sa valeur d'origine.
  Si ce n'est pas possible (suppression de fichiers…), elle est marquée **Irréversible** et listée à part dans l'écran de confirmation.
- **Rien sans confirmation.** Le scan est en lecture seule. Aucun changement n'est appliqué sans action explicite de l'utilisateur.
- **Pas de télémétrie.** L'application n'envoie aucune donnée. Seuls les tests réseau (latence, speedtest, benchmark DNS) et la recherche de mises à jour accèdent à Internet.
- **DNS.** Le DNS primaire et le secondaire ne doivent jamais venir du même fournisseur.
- **Tests.** Les tests unitaires utilisent un registre simulé et ne modifient pas le PC. Les tests en conditions réelles sont marqués `#[ignore]`.
- **Textes.** L'interface est en français : phrases courtes, sans jargon inutile.

## Licence

En proposant une contribution, tu acceptes qu'elle soit distribuée sous la licence du projet, [GPL-3.0-or-later](LICENSE).

## Code de conduite

Ce projet applique un [code de conduite](CODE_OF_CONDUCT.md). En participant, tu t'engages à le respecter.
