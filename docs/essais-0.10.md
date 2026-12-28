# RustSynapse 0.10.0 · Chroma Studio et Affectations

## Visuels des périphériques

RustPilot a identifié le Huntsman V3 Pro 02A6 et la DeathAdder V2 Pro 007D. La [vue de dessus du Huntsman](https://medias-p1.phoenix.razer.com/sys-master-phoenix-images-container/h93/h45/9662065344542/230921-huntsman-v3-pro-1500x1000-3.jpg) provient de la [fiche française de Razer](https://www.razer.com/fr-fr/gaming-keyboards/razer-huntsman-v3-pro/RZ03-04970500-R3F1). Sur la photo d’origine, les lettres suivent la disposition américaine. Le Studio et les deux vues d’affectation superposent la disposition ISO française. L’icône d’appareil photo affiche le visuel d’origine, repose-poignets compris. La DeathAdder et le DeathStalker V2 Pro utilisent leurs images déjà fournies dans le projet.

## Contrôles automatisés

- Les 105 zones du clavier restent séparées et dans les limites des deux visuels pour cinq largeurs. Les repères des boutons latéraux et de la molette restent distincts pour quatre largeurs.
- Dans les essais egui isolés, les photos et les commandes principales tiennent dans les zones visibles à 960 × 635, 1070 × 710, 1240 × 800 et 1600 × 950. Les tests inspectent les coordonnées et les textures envoyées au moteur graphique. Le canal matériel est remplacé par une file locale.
- Les effets Spectre, Cascade, Radar et Comète respectent le sens de lecture et les touches éteintes. Le mode Par calque conserve la transparence et les durées indépendantes. Les tests vérifient l’application unique de l’opacité, l’arrêt sur image, la reprise et la séparation entre aperçu et diffusion.
- Une scène sans mouvement par calque conserve son encodage précédent. L’export de scène transporte les calques, y compris leurs mouvements. Les fichiers mal formés, trop lourds ou incompatibles sont refusés.

La bibliothèque a passé 102 tests et l’application 179. Trois tests interactifs Windows sont restés désactivés. Le formatage et Clippy ont réussi. Les nouveaux effets n’ont pas été envoyés à un périphérique physique pendant ces contrôles. Leur rendu lumineux réel et l’aspect des menus sur l’écran de l’utilisateur restent à apprécier.
