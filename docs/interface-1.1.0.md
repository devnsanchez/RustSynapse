# RustSynapse 1.1.0 · Interface et aperçus

![Accueil avec trois périphériques simulés](apercus/accueil.png)

**Accueil** présente d’abord le clavier, puis la souris et le dock. Le clavier dispose de plus de place quand plusieurs appareils sont présents. Les cartes utilisent la dernière lecture disponible. L’aperçu d’un effet fixe ou réactif demande sa couleur et sa luminosité. Une lecture incomplète laisse l’illustration d’origine en place. Le motif d’arrière-plan est décoratif.

**Éclairage synchronisé** conserve un brouillon distinct. La coche indique la couleur choisie et la valeur hexadécimale donne sa référence exacte. Le bouton **Appliquer la sélection** ouvre la confirmation de l’envoi aux appareils cochés. Sans appareil connecté, **Préparer un profil** permet de travailler hors ligne.

**Souris** et **Clavier** présentent les réglages du profil en cours. Les informations de connexion et les mesures à gauche proviennent de la lecture du matériel. Dans **Performances**, le tableau permet de comparer le brouillon, le profil local et la dernière lecture USB.

![Chroma Studio et ses 105 touches AZERTY](apercus/studio.png)

**Chroma Studio** et **Affectations** partagent le même dessin AZERTY. À petite taille, le moteur prépare une version filtrée de l’illustration. Les flèches sont tracées dans la texture du clavier. Les coordonnées des touches restent les mêmes. Les [photos locales facultatives](visuels-0.10.9.md) restent disponibles.

## Reproduire les visuels

Les exemples utilisent le moteur de rendu de l’application avec des données fictives, sans fenêtre et sans communication USB. Ces commandes s’exécutent sous Windows à la racine du dépôt.

```powershell
$env:RUSTSYNAPSE_HOME = Join-Path $PWD 'target/qualif-interface/donnees'
$env:RUSTCONTROL_HOME = Join-Path $PWD 'target/qualif-interface/legacy'
cargo test --release --locked --bin rustsynapse -- --ignored --exact ui_tests::performance::render_interface ui_tests::performance::render_mouse --test-threads=1
```

Les fichiers de 960 × 635 et 1 240 × 800 pixels se trouvent sous `target/qualif-interface` et, pour les performances de la souris, sous `target/validation-v1`. Les couleurs affichées sont des simulations. Le résultat physique dépend du périphérique et du micrologiciel.
