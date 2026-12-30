# Contribuer à Schennky Atlas

Merci de ton intérêt pour le projet ! *English speakers are welcome too: issues and pull requests can be written in English.*

## Signaler un bug ou proposer une idée

Ouvre une [issue](https://github.com/Schennky/Schennky-Atlas/issues/new/choose) avec le modèle adapté. Indique toujours la version d'Atlas et la version de Windows.

**Faille de sécurité :** ne crée pas d'issue publique. Suis plutôt la [politique de sécurité](SECURITY.md).

## Proposer du code

1. Pour un changement important, ouvre d'abord une issue pour en discuter.
2. Crée un fork, puis une branche à partir de `main`.
3. Vérifie que `cargo test` réussit et que `cargo build --release` ne produit aucun avertissement. La compilation demande Rust stable et les outils de build C++ de Visual Studio (voir le [README](README.md#compilation-et-lancement)).
4. Ouvre une pull request vers `main` et remplis la liste de vérifications.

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
