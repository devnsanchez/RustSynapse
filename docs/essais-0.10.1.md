# RustSynapse 0.10.1 · Photos des modèles

| Appareil | Identifiants USB pris en charge | Représentation |
| --- | --- | --- |
| DeathAdder V2 Pro | 007C, 007D | Vue de dessus avec logo éclairé |
| Huntsman V3 Pro | 02A6 | Vue de dessus, touches françaises et commandes multimédias |
| DeathStalker V2 Pro | 0290, 0292 | Vue de dessus adaptée à sa propre géométrie |
| Mouse Dock Chroma | 007E | Vue de trois quarts avec liseré lumineux |

Les photos du produit sont fournies avec l’exécutable. Les images du Huntsman sont celles du modèle en disposition américaine. Le repérage des touches, les sélections et les légendes suivent la disposition française. Le mode Matrice de Chroma Studio affiche les coordonnées brutes des LED. Il est indépendant de la géométrie du clavier.

La couleur de la zone lumineuse est un aperçu du profil. La surimpression s’applique au rétroéclairage du clavier, au logo de la souris ou à la base du dock. Les vues de sélection conservent les zones interactives sur la photo. Une vignette s’agrandit au survol dans les profils, les diagnostics et les essais.

Les écrans de détection utilisent en priorité le modèle relu sur le périphérique. Lorsque le récepteur est en veille, le modèle identifié dans l’inventaire USB reste utilisable. Un appareil inconnu ne reçoit aucune photo arbitraire dans l’inventaire. Les éditeurs hors ligne conservent leur support de travail par défaut.

Les contrôles de rendu utilisent des composants isolés avec une file de commandes de test. Ils n’accèdent ni à la fenêtre de travail ni aux périphériques.

## Vérification de la version

Les 102 tests de la bibliothèque et les 185 tests de l’application ont réussi. Les trois essais Windows interactifs sont restés désactivés. Le formatage et Clippy ont réussi.

Les tests isolés contrôlent les proportions, le cadrage et la présence des textures sur les fiches à 960 × 635, 1070 × 710, 1240 × 800 et 1600 × 950 pixels. Ils contrôlent également les repères de Rapid Trigger et de Snap Tap sur trois largeurs, les trois vignettes dans les profils et le diagnostic, ainsi que l’identification en veille et la gestion des modèles inconnus.
