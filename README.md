# Schennky Atlas

![Logo Schennky Atlas](assets/atlas-256.png)

> **Le bilan complet de ton PC Windows, et les corrections en un clic, toujours réversibles.**

*English — Schennky Atlas is a free and open-source Windows 10/11 toolkit. It audits your PC across seven areas (gaming performance, security, privacy, crashes, hardware, storage, network), explains every finding with its risk and expected impact, and applies only the fixes you choose. Every reversible change is logged and can be undone, even after closing the app. It also includes a multi-server speed test and a DNS benchmark that always picks primary and secondary resolvers from two different providers.*

Schennky Atlas fait le bilan de ton PC Windows 10/11 en sept domaines et t'aide à corriger ce qui doit l'être :

1. **Bilan.** Au démarrage, Atlas analyse ton PC sans rien modifier.
2. **Explications.** Chaque point est classé (*Problème*, *Recommandé*, *Optionnel*, *Action manuelle*, *Information* ou *Déjà optimal*), avec son **risque** et son **impact estimé**. Chaque domaine reçoit une note sur 100.
3. **Corrections.** Tu choisis ce que tu veux corriger et tu confirmes. Tout changement réversible peut être annulé plus tard.

La **Vue d'ensemble** regroupe les problèmes détectés et les notes de chaque domaine.

## Ce qu'Atlas vérifie

| Domaine | Ce qui est vérifié | Ce qu'Atlas peut corriger |
|---|---|---|
| 🎮 **Performances en jeu** | Mode Jeu, enregistrement Game Bar, planification GPU accélérée, jeux fenêtrés, mode d'alimentation, services, accélération de la souris, intégrité mémoire | Réglages Windows et mode d'alimentation |
| 🛡 **Bilan de sécurité** | Antivirus et protection en temps réel, pare-feu, mises à jour, version de Windows, Secure Boot, TPM, BitLocker, UAC, Bureau à distance, compte Invité, SMBv1, extensions de fichiers, exécution automatique, SmartScreen | UAC, Bureau à distance, extensions, exécution automatique. Pour le reste, Atlas ouvre le bon écran de Windows. |
| 🔒 **Confidentialité** | Publicité ciblée, suggestions et applis sponsorisées, recherche web dans Démarrer, télémétrie, reconnaissance vocale en ligne, applications ayant accès à la **caméra**, au **micro** et à la **position** (avec leur dernière utilisation) | Réglages de confidentialité |
| 🩺 **Lenteurs et plantages** | Écrans bleus des 30 derniers jours (avec leur explication), arrêts brutaux, applications qui plantent, erreurs matérielles, plantages du pilote graphique, santé des disques, redémarrage en attente, démarrage rapide, mémoire, programmes au démarrage | Démarrage rapide, programmes au démarrage |
| 🔧 **Vérification matérielle** | RAM à sa vitesse nominale (XMP/EXPO) et en double canal, écran à sa fréquence maximale, **écran branché sur la carte mère au lieu de la carte graphique**, pilotes, âge du BIOS, périphériques en erreur, type de disque, TRIM | TRIM. Le reste se corrige à la main (BIOS, câble, pilote), avec la marche à suivre. |
| 🧹 **Nettoyage du stockage** | Espace libre, fichiers temporaires, caches, Corbeille, gros fichiers dans Téléchargements, `Windows.old`, Assistant de stockage | Nettoyage des dossiers et de la Corbeille, Assistant de stockage |
| 🌐 **Diagnostic réseau** | Type de connexion, signal Wi-Fi, VPN, latence et pertes, DNS, proxy. **Speedtest** sur 5 serveurs avec la moyenne des résultats. **Benchmark DNS** sur 14 serveurs de 7 fournisseurs | Passage aux 2 DNS les plus rapides, toujours de 2 fournisseurs différents |

L'onglet **Inventaire** résume ta configuration : Windows, processeur, mémoire, cartes graphiques et disques.

## Installation

Télécharge `SchennkyAtlas-Setup-<version>.exe` depuis la [dernière version](https://github.com/Schennky/Schennky-Atlas/releases/latest) et lance-le.

- L'installation demande les droits administrateur.
- Windows peut afficher « Windows a protégé votre ordinateur », car l'installeur n'est pas encore signé. Clique sur **Informations complémentaires**, puis **Exécuter quand même**.
- Pour désinstaller : **Paramètres > Applications > Applications installées**.

## Mises à jour

Atlas vérifie au démarrage si une nouvelle version existe. Si c'est le cas, un bandeau la propose avec ses nouveautés : **Installer la mise à jour** la télécharge, vérifie qu'elle est authentique, l'installe et relance l'application.

Tu peux aussi cliquer sur **Rechercher les mises à jour** en bas de la barre latérale.

Les versions 0.x sont des **bêtas**.

## Tes changements sont sous contrôle

- **Rien sans ton accord.** Le bilan ne modifie rien. Aucun changement n'est appliqué sans ta confirmation.
- **Tout est annulable.** Chaque réglage modifié est enregistré avec sa valeur d'origine. L'onglet **Journal** permet de l'annuler, un par un ou tous ensemble, même après avoir fermé l'application.
- **Les nettoyages sont définitifs.** Les fichiers supprimés ne passent pas par la Corbeille. Ces éléments sont marqués **Irréversible** et listés à part avant confirmation. Seuls les fichiers de plus de 24 h et non utilisés sont supprimés.
- **Droits administrateur.** Certains réglages en ont besoin : utilise le bouton **Relancer en administrateur**.
- **Point de restauration.** Le bouton **Point de restauration** en crée un avant tes changements. C'est conseillé.
- **Un réglage à la fois.** Les impacts sont des estimations : teste les changements un par un.
- **Internet.** Atlas n'envoie aucune donnée personnelle. Il se connecte seulement pour les tests réseau et la recherche de mises à jour. Le speedtest, lancé uniquement à ta demande, dure environ 1 minute et télécharge quelques centaines de Mo.

## Un problème, une idée ?

- **Bug ou suggestion :** ouvre une [issue](https://github.com/Schennky/Schennky-Atlas/issues/new/choose).
- **Faille de sécurité :** suis la [politique de sécurité](SECURITY.md).
- **Contribuer au code :** voir [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Copyright (C) 2026 Schennky

Schennky Atlas est un logiciel libre et gratuit, sous licence [GPL-3.0-or-later](LICENSE). Tu peux l'utiliser, le modifier et le redistribuer. Une version modifiée doit rester sous la même licence, avec son code source.

Le logiciel est fourni **sans aucune garantie**.
