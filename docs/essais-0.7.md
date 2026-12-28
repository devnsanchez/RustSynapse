# RustSynapse 0.7.0 — essais du 27 décembre 2026

## DeathAdder V2 Pro en HyperSpeed

Le PC a reconnu le récepteur 1532:007D, le micrologiciel 2.04 de la souris en mode normal et la mémoire active 1. Le Huntsman V3 Pro 02A6 et le Mouse Dock Chroma 007E étaient également connectés.

Le champ de couche de la réponse 02:8C reprend la dernière couche écrite sur ce récepteur. Les valeurs d’action, elles, suivent la couche **demandée**. Pour le vérifier, deux essais ont temporairement affecté F23 au bouton 4. Chaque ligne restitue les quatre lectures successives avant la remise à l’état initial.

| Couche modifiée | Standard | Hypershift | Hypershift | Standard | Champ de couche reçu |
|---|---|---|---|---|---|
| Standard | F23 | Précédent | Précédent | F23 | 0 dans les quatre réponses |
| Hypershift | Précédent | F23 | F23 | Précédent | 1 dans les quatre réponses |

Après la seconde remise à l’état initial, la souris a cessé temporairement de répondre. Le relevé complet après réveil est identique à celui pris avant les essais. L’application contrôle le modèle, la version, le mode, la mémoire et le bouton. Elle exige deux lectures concordantes pour chaque couche. Elle refuse les réponses tronquées ou instables. Le relevé complet utilise 40 lectures des affectations, y compris les clics principaux protégés.

## Macro embarquée et récupération

Une macro F23 enfoncée, délai de 30 ms, F23 relâchée a été enregistrée dans l’emplacement libre 1, relue octet par octet et affectée au bouton 4 Hypershift. La lecture a confirmé cette affectation et la conservation de « Précédent » sur Standard. Après retrait, les deux couches valent « Précédent ». La liste des macros est de nouveau vide.

| Étape | Identifiants | Octets libres | Octets recyclables |
|---|---|---:|---:|
| Avant | Aucun | 377 856 | 7 168 |
| Macro installée | 1 | 377 600 | 7 168 |
| Après retrait | Aucun | 377 600 | 7 424 |

Le premier contrôle exigeait le retour à la valeur libre initiale. La souris a transféré une page de 256 octets dans le compteur recyclable. La validation corrigée vérifie le transfert exact, l’absence de l’identifiant et le retour des affectations. Elle a clôturé le journal après relecture seule, sans seconde suppression. La capacité totale reste de 385 024 octets. Il n’y a eu ni formatage ni réinitialisation.

## État final des appareils

- Les dix commandes de la souris sur les deux couches correspondent à celles d’origine. La nouvelle version attribue les valeurs aux deux couches confirmées.
- Souris à 1 600 × 1 600 DPI, 1 000 Hz, palier 3 sur 5, veille de 300 secondes et alerte à 5 %. Les paliers sont 400, 800, 1 600, 3 200 et 6 400 DPI.
- Le dock est passé temporairement de #248E1F à #2DED52 sur batterie, puis est revenu à #248E1F. Luminosité à 100 % pendant tout le contrôle. Le comportement pendant une charge effective reste à vérifier.
- Les trois éclairages ont été relus en mode fixe #248E1F à 100 %. Le mode jeu du Huntsman reste désactivé. Les [essais clavier antérieurs](essais-0.5.md) couvrent la modification et la restauration de F7.
- Le fichier de profils Windows est resté identique. Les essais ont utilisé des sauvegardes séparées de la bibliothèque.

## Contrôles logiciels et limites

215 tests automatisés réussis, dont 74 pour la bibliothèque et 141 pour l’application. Les simulations couvrent les erreurs de lecture, les ruptures de transfert, les autres profils, les références de macros tierces et la reprise après interruption. Trois essais Windows supplémentaires ont confirmé la réservation et la libération des raccourcis et affectations ainsi que l’exécution d’une macro F24 vers F23 par frappe synthétique dans une fenêtre dédiée.

L’application Windows a détecté les trois appareils. Le relevé à l’écran a affiché les dix lignes confirmées. La sélection de la valeur Hypershift du bouton 4 a ouvert la bonne commande et relu les deux couches, avec zéro macro occupée. La zone de test a reçu les cinq séquences attendues par simulation de F7, Maj + F7, bouton 4, bouton 5 et clic molette.

### Cinq appuis physiques vérifiés dans la fenêtre de test

Le testeur a effectué les cinq appuis après restauration des réglages. La version installée a affiché « Entrée reçue » sur les cinq cartes et confirmé chaque séquence. Windows a identifié le Huntsman V3 Pro pour F7 et la DeathAdder V2 Pro en HyperSpeed pour le dernier clic molette.

| Appui | Sortie reçue | Résultat |
|---|---|---|
| F7 | RSRS | Réussi |
| Maj + F7 | HS | Réussi |
| Bouton 4 | S4 | Réussi |
| Bouton 5 | S5 | Réussi |
| Clic molette | CM | Réussi |

Ces essais utilisent les commandes temporaires de la zone de test. Aucune affectation personnelle n’a été activée.

### Périmètre du contrôle

La lecture des affectations et des octets de macro sur la souris valide leur enregistrement. Deux essais physiques ont ensuite vérifié l’exécution sur Standard et sur Hypershift. La liaison filaire 007C, le Bluetooth et les autres versions du micrologiciel ne sont pas validés par cet essai.

## Exécution physique de la macro en HyperSpeed

Le 27 décembre 2026 à 14 h 43, le bouton latéral arrière (4) de la DeathAdder V2 Pro a déclenché une macro directement enregistrée sur la couche Standard de la mémoire 1. Les automatismes Windows et Synapse étaient inactifs. La fenêtre de RustSynapse a identifié le récepteur 1532:007D et reçu F23 enfoncée puis relâchée après **80 ms**, pour une durée programmée de 80 ms. Aucune frappe logicielle n’a été injectée.

RustPilot a piloté la préparation et la vérification avec les actions natives `mouse.test.start` et `mouse.test.status`. À la réception de F23, RustSynapse a automatiquement rétabli le bouton 4 puis retiré la macro. Le contrôle final confirme les 20 affectations d’origine, « Précédent » sur les deux couches du bouton 4, aucun identifiant de macro occupé et aucun journal de restauration en attente. Le fichier du profil Bureau est identique à sa sauvegarde. Les réglages relus de la souris, du clavier et du dock correspondent à ceux d’avant l’essai.

La seconde opération a fait passer le compteur libre de 377 600 à 377 344 octets et le compteur recyclable de 7 424 à 7 680 octets. Aucun formatage de la mémoire.

## Exécution physique sur Hypershift en HyperSpeed

Le 27 décembre 2026 à 14 h 50, sur la mémoire 1 de la DeathAdder V2 Pro, le bouton avant (5) a temporairement servi de modificateur Hypershift. En le maintenant enfoncé, le testeur a pressé puis relâché le bouton arrière (4) avant de relâcher le 5. RustSynapse a reçu du récepteur 1532:007D la touche F23 enfoncée puis relâchée après **83 ms** pour 80 ms programmées. La macro était enregistrée sur la souris. Aucune frappe logicielle n’a été injectée.

RustPilot a lancé l’essai avec `mouse.test.hypershift`. L’action `mouse.test.status` a confirmé sa réussite et la fin de la restauration. Les dix commandes de chaque couche ont retrouvé leur valeur initiale, dont « Précédent » sur le 4 et « Suivant » sur le 5. La liste des macros embarquées est vide et aucune restauration ne reste en attente. Le fichier du profil Bureau est identique à sa sauvegarde. Les réglages relus de la souris, du clavier et du dock correspondent aux relevés initiaux.

La suppression a rendu 256 octets recyclables. Le compteur libre est passé de 377 344 à 377 088 octets et le compteur recyclable de 7 680 à 7 936 octets. La mémoire n’a pas été formatée.

La version avec les menus simplifiés de Chroma Studio a passé 218 tests automatisés (74 de bibliothèque et 144 d’application). Les trois essais Windows interactifs sont restés désactivés lors de cette vérification.

## Huntsman V3 Pro en USB, Standard et Hypershift

Le 27 décembre 2026, RustSynapse a enregistré une impulsion F23 de 80 ms sur la mémoire 1 du Huntsman V3 Pro. Chaque essai a utilisé une seule couche de F7. La touche Fn du clavier a conservé son fonctionnement d’origine. Les raccourcis et les affectations Windows de RustSynapse étaient désactivés et Razer Synapse était fermé.

| Heure de fin | Couche | Appui physique | Retour du clavier 1532:02A6 | Restauration |
|---|---|---|---|---|
| 15 h 05 | Standard | F7 seule | F23 pendant 82 ms | Vérifiée |
| 15 h 06 | Hypershift | Fn maintenue, F7 pressée puis relâchée, Fn relâchée | F23 pendant 81 ms | Vérifiée |

Le chronométrage mesure l’intervalle entre les événements d’appui et de relâchement reçus au premier plan. La validation exige que les deux proviennent du Huntsman. Aucun événement logiciel n’a été injecté.

Après chaque essai, RustSynapse a comparé 166 affectations (83 touches sur deux couches), 104 réglages analogiques et les paramètres du clavier au relevé initial. Aucune différence. Une dernière lecture indépendante a confirmé F7 sur les deux couches, zéro macro occupée, 167 672 octets libres et aucun journal de restauration en attente. L’éclairage reste fixe en #248E1F à 100 %, le mode jeu désactivé. Le fichier du profil Bureau est identique à sa sauvegarde.

### Réutilisation de l’emplacement 1

La première réservation s’est arrêtée avant toute affectation. Trois lectures ont identifié les six octets de l’ancienne impulsion F6 de 30 ms de l’[essai de la version 0.5](essais-0.5.md). Cet emplacement était libre avant réservation. Le clavier peut donc renvoyer des données anciennes après réallocation. Le journal a permis de libérer l’emplacement et de contrôler F7 avant de recommencer.

Le traitement de ces résidus est limité au test F7 du Huntsman, aux séquences F6 de 30 ms et F23 de 80 ms, à un emplacement initialement libre et aux compteurs d’allocation attendus. Un contenu inconnu reste protégé. Le compteur secondaire du clavier est passé de 501 976 à 1 003 432 et peut dépasser la capacité totale. L’espace libre utilisable a retrouvé sa valeur initiale. Aucun formatage.

### Commandes de contrôle

RustPilot lance les essais avec `keyboard.test.start` et `keyboard.test.hypershift` après confirmation. `keyboard.test.status` indique la phase, les mesures et la restauration. `keyboard.test.stop` demande un arrêt avec restauration. Le délai maximal d’attente d’un appui est de 150 secondes. `keyboard.test.inspect` relit les deux couches de F7 et la liste des macros sans écriture. Après interruption, les actions `keyboard.test.recover` et `keyboard.test.recover_shift` reprennent la restauration de la couche correspondante depuis le journal.

La version installée a passé 221 tests automatisés de RustSynapse (75 de bibliothèque et 146 d’application), les cinq tests de RustPilot et Clippy. Les trois tests Windows interactifs n’ont pas été lancés.

## Références techniques

Le développement du protocole s’est appuyé sur les [actions de bouton de DeathAdder Revival](https://github.com/thoikochoidau/macOS-Razer-DeathAdder-Revival/blob/3272a81209b431cfe2a1a5911132a33c5241fe0d/Sources/AdderCore/ButtonAction.swift#L110-L122) et ses [commandes de mémoire](https://github.com/thoikochoidau/macOS-Razer-DeathAdder-Revival/blob/3272a81209b431cfe2a1a5911132a33c5241fe0d/Sources/AdderCore/MouseLink.swift#L116-L158). Les [observations de razerqdhid](https://github.com/geezmolycos/razerqdhid/blob/4363a8836ab970c712fa8f2a9dd530a7e7bc5011/docs/basic-en.md#L91-L97) documentent la distinction entre espace libre et espace recyclable. Le dock utilise la [commande d’effet d’OpenRazer](https://github.com/openrazer/openrazer/blob/master/driver/razeraccessory_driver.c#L658-L661).
