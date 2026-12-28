# Vérification de RustChroma avec Rust Anything

**84 cas sur 84 ont concordé** lors du rejeu local sur Windows x64. La comparaison porte sur les octets préparés avant envoi et sur la conversion de la batterie. Elle ne modifie aucun périphérique et ne mesure aucune performance.

La référence est le [code C# d’OpenSynapse, révision 11bd494](https://github.com/A1mAssist/OpenSynapse/tree/11bd494e2ae88a85f68acab33d2946f093cef8df/src/OpenSynapse.Windows/Protocols) d’A1mAssist, sous licence AGPL-3.0-only. Le test ne lance ni Synapse ni OpenSynapse.

| Fonction vérifiée | Cas | Variantes |
|---|---:|---|
| Format HID Windows | 11 | Sélecteurs de lecture, luminosité, remplissage, taille de 0 à 80 octets, dépassements et somme de contrôle |
| Sensibilité | 11 | Les deux axes sont identiques, avec des essais à 255 et 256 pour vérifier l’ordre des octets, et des refus à 99 et 20 001 DPI |
| Fréquence | 5 | 125, 500 et 1 000 Hz acceptés, 250 et 2 000 Hz refusés pour ce modèle |
| Éclairage | 26 | Logo de la souris et rétroéclairage du clavier, effets éteint, fixe, respiration, spectre, réactif, vague et étoilé bicolore, plusieurs couleurs et transactions |
| Batterie | 1 | Les 256 valeurs brutes possibles dans une seule comparaison |
| Affectations | 30 | 8 lectures et 22 écritures simulées, deux couches, souris et clavier, plusieurs mémoires et types d’actions |

## Reproduire le contrôle

Dans l’archive Windows, le projet se trouve dans le dossier `sources`. Pour exécuter le script depuis la racine du projet, utiliser PowerShell 7.4 ou ultérieur, Git, le SDK .NET 9, Cargo pour Windows et Node.js avec npm. Le téléchargement initial des outils, des sources et des dépendances peut nécessiter Internet. Les entrées du test sont synthétiques.

```powershell
.\tools\compare.ps1
```

Le script crée un dossier distinct sous `.local\checks` et en affiche le chemin. Pour ne construire et enregistrer que la référence C#, ajouter `-RecordOnly`.

1. Le script extrait sept fichiers C# de la révision Git fixée. Il réutilise le dépôt local `.local\OpenSynapse` s’il existe. [Rust Anything 6.4.0](https://github.com/erkamyaman/rust-anything) les analyse avec `analyze --lang csharp`. Le fichier `plan.json` de l’essai local classe cinq unités comme prêtes et deux comme nécessitant une vérification, sans erreur d’analyse. L’outil signale notamment que `ReadOnlySpan<byte>` empêche la génération directe d’une interface pour `CreateRequest`.
2. Le script compile le fichier complet `RazerFeatureReport.cs`, les méthodes pertinentes extraites de cette révision et l’adaptateur de test `tools/Reference.cs`. Cet adaptateur fournit une configuration de périphérique déterministe et les identifiants de transaction. Les méthodes originales `SetDpi`, `SetPollingRate`, `CreateExtended`, `ParseBatteryPercent` et celles de `RazerHidMappingProtocol` s’exécutent en mémoire. La commande `app record` enregistre les résultats dans `run\rust\app-cases`.
3. La commande `app replay` soumet les mêmes arguments à `compare.exe` (source `src/bin/compare.rs`), qui appelle les fonctions de RustChroma dans `src/hardware.rs`. Chaque trame de 91 octets est comparée en hexadécimal. Un paramètre refusé des deux côtés donne `REJECT`. Le rapport détaillé se trouve dans `run\rust\app-cases\replay-report.md`.

## Portée

Les valeurs 255 et 256 DPI sont des entrées de test de l’encodeur. L’interface et la commande d’application imposent un pas de 50 DPI. Les identifiants de transaction et les zones testés sont fournis explicitement. La comparaison ne valide pas leur sélection automatique, le transport USB, les réponses du micrologiciel, le rendu des couleurs, les profils ou les raccourcis. Une trame conforme à la référence ne garantit pas que le périphérique acceptera la commande.

## Résultats de la v0.3.0

La grille locale établie sur Synapse 4.0.896 a servi de référence fonctionnelle. Cette version traite les affectations, les secondes couches et la bibliothèque de macros. Les fonctions observées dans les convertisseurs de Razer ne sont pas toutes disponibles sur chaque modèle. Aucune copie de Synapse, de ses données personnelles ou de ses profils n’est distribuée.

Les vérifications Windows x64 totalisent **109 tests automatiques** (29 dans la bibliothèque et 80 dans l’application) et un test interactif de réservation exécuté séparément. Le contrôle de formatage et Clippy avec avertissements bloquants passent également.

### Essais avec les appareils connectés

Razer Synapse était fermé. Les lectures ont visé la mémoire 1. Les changements temporaires ont utilisé la bibliothèque de production de RustSynapse avec un dossier de sauvegarde isolé. Les autres commandes ont seulement été lues.

| Contrôle | Constat |
|---|---|
| DeathAdder V2 Pro, récepteur 007D | 8 sources sur 8 ont répondu aux deux requêtes. Le même indicateur est renvoyé pour les deux couches. Aucune affectation écrite. Le bouton 4 affiche le diagnostic de lecture seule dans la fenêtre. |
| Sensibilité temporaire | Lecture initiale 3 200 × 3 200, envoi 3 250 × 3 250, relecture puis restauration et relecture 3 200 × 3 200. Fréquence 1 000 Hz et cinq paliers inchangés. Réglages avancés et éclairage relus identiques. |
| DeathStalker V2 Pro, câble 0292 | 85 sources sur 85 ont répondu avec deux couches distinctement identifiées. Lecture de A confirmée dans la fenêtre. |
| F8 sur le clavier | Avant, F8 sur les deux couches. Pendant, F8 en standard et F7 sur Hypershift. Après restauration, F8 en standard et sur Hypershift. Pas de test après redémarrage. |

### Vérifications des scénarios de l’audit

| Fonction | Preuve et portée |
|---|---|
| Affectation, seconde couche, boucle et appel de macro | Dans la fenêtre Windows de RustSynapse, avec un profil isolé, F8 a saisi `test` dans le champ de recherche. Maj+F8 a ajouté `éé` via deux appels à une macro comportant une pause et du texte. Les pressions étaient générées par automatisation. La fermeture a libéré les raccourcis. |
| Touches Windows déjà réservées | Test interactif distinct avec Ctrl+Alt+Maj+F24. Inscription, refus de double réservation puis nouvelle inscription après libération. Le conflit d’un modificateur latéral est testé avec un refus simulé. |
| Sept cas XML 4 | Touche simple, deuxième touche avec délai, pause autonome, appui prolongé, clic droit, texte et boucle. Les sept cas synthétiques passent à l’import, puis à l’export et à la relecture RustSynapse. La v0.2.0 en acceptait deux. Aucun import de l’export dans Synapse lui-même n’a été testé. |
| Bibliothèque et cœur de lecture | Tests Rust du glisser-déposer, de la capture locale, des collisions, des délais, de la récursion, de l’annulation, des modes de lecture et du nettoyage après une injection interrompue. |
| Autres actions | Choix du programme, du site, du micro et des commandes interappareils vérifiés par validation ou simulation. Ni lancement réel de programme ou de site, ni changement du micro pendant ces essais. |

La lecture HID constate l’état renvoyé par les appareils. Elle ne démontre ni une pression physique ni l’exécution autonome d’une macro. Le logiciel Windows ne distingue pas deux souris ou deux claviers partageant les mêmes touches. Les événements souris générés par logiciel sont volontairement ignorés comme déclencheurs. Un clic sur chaque bouton physique, les raccourcis dans les jeux et le comportement de la touche Fn avec chaque disposition n’ont pas été validés. Les trois phases sont un mode local dont l’équivalence exacte avec les branches internes de Synapse reste indéterminée.

## Essais complémentaires de RustSynapse 0.2.0

- Sur DeathAdder V2 Pro (007D) et DeathStalker V2 Pro (0292), la lecture des réglages et des affectations standard et Hypershift a été essayée sur les boutons 4 et 5, F1 et F8. Le récepteur 007D renvoie le même indicateur de couche pour les deux requêtes. Le lecteur accepte cette particularité uniquement pour ce récepteur, en contrôlant toujours le bouton et la mémoire. L’indicateur seul ne permet donc pas de certifier la couche effectivement renvoyée.
- Les tests Rust simulent les transactions avancées, la scène et la sauvegarde des affectations, y compris les refus et les interruptions. Les tests egui remplacent le service matériel par une file locale pour vérifier les confirmations et annulations. La capture de F8 a aussi été vérifiée dans la fenêtre Windows avec une bibliothèque isolée.
- Aucun changement physique n’a été envoyé aux appareils pendant ces essais. Les tests de lecture de macros et d’actions souris n’injectent aucune entrée dans les autres applications. Ils vérifient entre autres la construction des événements, la libération des touches et les conflits de raccourcis.


Le test Windows interactif facultatif a aussi été exécuté avec succès. Il réserve brièvement Ctrl+Alt+Maj+F24, sans action associée, vérifie le refus d’une deuxième inscription, puis libère et réserve à nouveau le raccourci. Il est exclu des tests automatiques pour fonctionner aussi sans session graphique. La commande dédiée est `cargo test --release --locked --bin rustsynapse windows_registration_is_exclusive_then_released -- --ignored`.
