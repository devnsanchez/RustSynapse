# RustSynapse 0.8.0 · Bilan du 27 décembre 2026

Le profil local Bureau est resté actif pendant les vérifications. Les essais ont utilisé les commandes natives RustPilot, sans lancer Razer Synapse. Le dernier contrôle a été répété après réveil de la souris. Les mesures portent sur les appareils de ce PC et leur micrologiciel actuel.

## Fonctions et écarts

| Appareil | Disponible dans RustSynapse | Ce qui reste limité |
|---|---|---|
| DeathAdder V2 Pro en HyperSpeed, 007D, version 2.04 | DPI X et Y, cinq paliers, fréquence, veille, seuil de batterie, éclairage, affectations et macros Standard et Hypershift, consultation des mémoires | Le mode initial du capteur est protégé. Pas de calibration manuelle de tapis ni d’édition complète des profils internes. La connexion Bluetooth et la copie des macros par câble 007C ne sont pas validées. |
| Huntsman V3 Pro en USB, 02A6 | Affectations et macros embarquées, activation, Rapid Trigger par touche ou groupe, Snap Tap, mode jeu, Chroma Studio et VU-mètre de la sortie Windows | Le mode manette n’a pas répondu à la commande de lecture de cette version du clavier. La réaffectation analogique en manette, la double action selon la profondeur et certaines commandes réservées restent hors du périmètre validé. |
| Mouse Dock Chroma, 007E | Luminosité, effets intégrés, éclairage synchronisé, couleurs et seuils de charge, veille | Les effets audio dynamiques ne pilotent actuellement que le clavier. L’indicateur de batterie demande que RustSynapse reste ouvert. |

Le logiciel gère les profils locaux, les programmes liés, les raccourcis et les affectations Windows. Les intégrations Chroma propres aux jeux, la synchronisation du compte Razer, la migration complète des profils propriétaires, les mises à jour du micrologiciel et le jumelage des récepteurs restent en dehors de cette version. Les commandes Windows et les animations du Studio nécessitent que RustSynapse reste ouvert. Les macros embarquées compatibles sont exécutées par le matériel.

## Vérifications physiques

| Contrôle | Observation | État après le test |
|---|---|---|
| Groupe de touches | F6 et F7 sont passées de 2,0 à 1,9 mm. Les autres paramètres ont été conservés. | Retour à 2,0 mm et comparaison des enregistrements bruts des 104 touches réussie. |
| Mémoire du Huntsman | Réemploi de l’emplacement 1 déjà libéré. Copie d’une séquence F23 de 90 ms sur F7 et vérification des octets. Aucun appui nécessaire pour ce contrôle de stockage. | F7 rétablie, zéro macro et 167 672 octets libres. Le compteur secondaire est passé de 1 003 432 à 1 170 584. Ce compteur ne mesure pas l’espace libre utilisable. |
| Veille lumineuse | Lecture de l’état « allumé » de la session Windows. Extinction temporaire des trois appareils avec relecture à zéro, puis restauration. | Trois luminosités brutes à 255 sur 255. Le passage réel de l’écran en veille n’a pas été provoqué. |
| VU-mètre Chroma Studio | Huit images calculées avec le niveau de la sortie Windows et envoyées au clavier. Ni lecture de musique, ni enregistrement, ni changement de volume. | Effet intégré et luminosité du Huntsman relus à l’identique. La perception visuelle du rythme n’a pas été évaluée. |
| Capteur 007D | Le récepteur a refusé la commande identique au mode de départ. Le test s’est arrêté avant d’essayer un autre seuil. | Deux lectures concordantes du mode initial, registre 0,0. Aucune distance en millimètres ne peut en être déduite. La version installée limite ce mode à la lecture. |
| Mode manette 02A6 | Le clavier a répondu « commande non prise en charge » à la lecture du mode. | Aucune commande d’activation envoyée. |

Les [appuis physiques précédents](essais-0.7.md) ont validé l’exécution des macros Standard et Hypershift sur les deux appareils. Les essais de cette version ont porté sur la réutilisation de la mémoire, les seuils et l’éclairage.

## Restauration

Les empreintes des 166 affectations du clavier avec ses 104 seuils et des 20 affectations de la souris correspondent aux relevés antérieurs. Le récepteur a signalé une mémoire peuplée, la mémoire 1. La souris est à 1 600 × 1 600 DPI et 1 000 Hz. Ses cinq paliers, la veille de 300 secondes et le seuil de batterie de 5 % sont inchangés. Le clavier conserve son mode jeu et Snap Tap désactivés. Les trois éclairages sont fixes, couleur #248E1F à 100 %.

Le fichier du profil Bureau est identique octet par octet. La liste des macros embarquées est vide sur les deux appareils. Aucun journal de restauration actif. Les originaux et preuves de libération des emplacements restent stockés localement. Les options de veille et le VU-mètre ont été arrêtés après les essais.

## Vérifications logicielles

La compilation finale a passé 245 tests de RustSynapse (94 pour la bibliothèque et 151 pour l’application), les 5 tests de RustPilot, le formatage et Clippy. Trois tests Windows interactifs sont restés désactivés. Le contrôle groupé de F6 et F7 a été répété sur la version finale après ajout du journal qui protège l’intervalle entre l’application et le retour aux valeurs initiales.

## Sources de comparaison

La liste des fonctions de référence provient des guides Razer de la [DeathAdder V2 Pro](https://dl.razerzone.com/master-guides/RazerSynapse3/DEATHADDERV2PRO-00000124-en.pdf#page=17), du [Huntsman V3 Pro](https://dl.razerzone.com/master-guides/RazerSynapse3/HUNTSMANV3PRO-00000678-fr.pdf#page=11) et du [Mouse Dock Chroma](https://dl.razerzone.com/master-guides/RazerSynapse3/MOUSEDOCKCHROMA-00000126-en.pdf). Les capacités annoncées ont été distinguées des réponses du matériel. La comparaison porte sur ces modèles et les fonctions identifiées dans ces guides. Elle ne constitue pas une certification de compatibilité Synapse 4.

Le suivi de la veille utilise les [notifications Windows liées à l’écran](https://learn.microsoft.com/en-us/windows/win32/power/power-setting-guids) et [l’inactivité de la session](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo). Pour le capteur, la [procédure de restauration OpenSynapse](https://github.com/A1mAssist/OpenSynapse/blob/52220e76/src/OpenSynapse.Windows/Devices/RazerSurfaceCalibrationClient.cs#L142-L161) a servi de référence. Le refus constaté sur cet appareil empêche de garantir une restauration après changement.
