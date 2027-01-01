# <img src="assets/RustSynapse.svg" width="40" height="40" alt="" align="absmiddle"> RustSynapse

<!-- rustapps-community -->
[English](README.en.md) · [Site officiel](https://devnsanchez.github.io/RustApps/#RustSynapse) · [Discussions](https://github.com/devnsanchez/RustApps/discussions) · [Signaler un bug](https://github.com/devnsanchez/RustSynapse/issues/new?template=bug.md) · [Contribuer](CONTRIBUTING.md)
<!-- /rustapps-community -->

RustSynapse permet de **configurer une souris, un clavier ou un dock Razer compatible** sous Windows x64. Ajuste la sensibilité de la souris, réaffecte les touches et prépare tes effets lumineux. Tu peux conserver des réglages différents pour le jeu et le bureau.

[Prise en main](#prise-en-main) · [Matériel compatible](#compatibilité-et-limites) · [Sauvegardes](#sauvegarde-et-restauration-par-appareil) · [Chroma Studio](#chroma-studio)

![Accueil de RustSynapse avec un clavier, une souris et une station de charge simulés](docs/apercus/accueil.png)

L’accueil affiche la connexion, la charge et les réglages lus sur tes appareils. Sélectionne un appareil pour le régler individuellement. Dans **Éclairage synchronisé**, coche ceux qui doivent partager un effet et une couleur. Tu peux aussi préparer un profil sans appareil connecté.

[Découvrir l’interface 1.1.0 et Chroma Studio](docs/interface-1.1.0.md)

## Comparer les réglages de la souris

![Écran Performances de la DeathAdder V2 Pro avec cinq paliers de sensibilité, la fréquence et les valeurs du profil](docs/apercus/performances.png)

*Exemple avec une DeathAdder V2 Pro simulée. Le brouillon est à **800 DPI** et le profil local à **1 600 DPI**. La dernière lecture USB indique les valeurs relevées sur la souris.*

Dans **Souris → Performances**, **Enregistrer le profil** garde les réglages sur le PC. **Appliquer à la souris** les envoie au périphérique. Vérifie le modèle détecté et sauvegarde les réglages d’origine avant tout envoi.

<details>
<summary>Voir la disposition en fenêtre étroite</summary>

![Les réglages de la souris dans une fenêtre de 960 pixels de large](docs/apercus/performances-compact.png)

</details>

> **[Version stable 1.0.0 pour Windows x64](https://github.com/devnsanchez/RustSynapse/releases/tag/windows-9dfce1a06124c5bcbdd619106df6efd39bed3fc7)** · Installateur non signé. Dans RustApps 1.2.15, choisis **Installer** ou **Mettre à jour**. Pour une installation manuelle, vérifie le SHA-256 indiqué sur la page de téléchargement. En cas d’alerte, arrête l’installation et garde les protections Windows actives.
>
> Les [essais sur Windows Server 2025 x64](https://github.com/devnsanchez/RustSynapse/actions/runs/52739284486) ont validé l’installation neuve et la mise à niveau depuis la 0.10.9 avec données fictives. Les déconnexions et la restauration doivent encore être testées sur chaque modèle. [Sécurité](SECURITY.md) · [Données personnelles](PRIVACY.md)

## Nouveautés de la version 1.0.0

La nouvelle icône identifie RustSynapse dans la suite. Sous **Souris → Performances**, compare le brouillon, le profil local et la dernière lecture USB. **Actualiser** relit les appareils sans remplacer le brouillon. Une lecture incomplète empêche la création d’une sauvegarde de la souris. Une erreur de restauration des DPI temporaires interrompt l’envoi suivant au lieu de confirmer les réglages d’une autre souris.

[Essais de la version 1.0.0 et limites](docs/essais-1.0.0.md)

## Prise en main

Les illustrations AZERTY permettent de régler les appareils hors ligne. La fiche de la souris adapte la ligne de connexion à la place disponible pendant la charge. [Mesures et contrôles des visuels](docs/visuels-0.10.9.md)

Version locale indépendante de Razer, développée à partir des [sources de RustSynapse 0.3.0](https://github.com/Drumkill/RustSynapse/tree/v0.3.0). Installe le [MSI Windows x64](https://github.com/devnsanchez/RustSynapse/releases/latest) et ouvre **RustSynapse** depuis Démarrer. Les fonctions clavier et souris ne demandent aucun compte ni pilote supplémentaire. La sortie Xbox facultative nécessite un bus ViGEm déjà opérationnel. RustSynapse ne l’installe pas et ne l’active pas.

Le fond graphite et les commandes bleu clair reprennent les couleurs de la suite. Ils restent indépendants des effets lumineux et des couleurs envoyées à tes appareils.

## Sauvegarde et restauration par appareil

Ouvre **Diagnostic → Sauvegarde et restauration par appareil**. Attends la fin des opérations et suspends les automatismes, raccourcis et affectations pour intervenir sur les copies.

- **Copier** crée un profil inactif avec les derniers réglages lus pour un appareil. Il comprend l’éclairage et, pour la souris, les DPI et la fréquence. Une lecture incomplète bloque la copie. Enregistre la bibliothèque pour conserver le profil. Pour le réappliquer, vérifie le modèle connecté puis sélectionne la copie dans **Profils**. Un profil de ce type cible la catégorie de matériel, sans verrouillage par numéro de série.
- **Rechercher les originaux locaux** regroupe les copies conservées avant modification de la mémoire embarquée. **Exporter…** crée un fichier privé `.rsbackup` pour un seul appareil. Il contient les repères pseudonymes de l’appareil et des mémoires, les seuils analogiques, les réglages Snap Tap et les affectations d’origine disponibles. Les macros embarquées, les journaux de secours et les profils logiciels restent exclus. Ce fichier ne constitue pas une image complète du micrologiciel.
- **Ouvrir une sauvegarde…** vérifie le format et l’empreinte SHA-256. Le fichier reste en clair et sans signature. Conserve-le dans un emplacement privé et importe uniquement tes propres sauvegardes. Vérifie le résumé et confirme **Restaurer les fichiers locaux**. Un original différent déjà présent bloque l’import. Un original identique est conservé. Si le disque interrompt la restauration, corrige le problème et réessaie. Le dossier local doit accepter les liens physiques, comme un volume NTFS.
- Cette opération n’envoie rien sur le port USB. Sur l’appareil d’origine, retourne dans la même mémoire et relis la touche dans l’éditeur analogique, Snap Tap ou **Affectations → Mémoire embarquée**. Vérifie la commande, la couche et les valeurs avant de confirmer **Restaurer l’original…**.

**Portée des commandes Windows.** L’activation des affectations et raccourcis, leur reprise au démarrage et le changement automatique avec affectations actives demandent une confirmation de portée. Les commandes peuvent concerner toutes les applications, tous les claviers et toutes les souris de la session, quelle que soit leur marque. Les commandes de mémoire embarquée ont leurs propres confirmations.

Une présence Bluetooth reste visible séparément si un appareil USB possède le même identifiant produit. La présence Bluetooth n’est jamais utilisée comme cible de commande. Le diagnostic indique les fonctionnalités prises en charge et les limites de validation pour chaque connexion.

## Mises à jour

Au démarrage normal puis toutes les six heures, RustPilot vérifie en arrière-plan la dernière version stable publiée sur GitHub. Seule une version plus récente déclenche une notification. Tu peux alors vérifier le paquet Windows et confirmer la mise à jour. L’aperçu AZERTY ne déclenche aucune vérification.

Choisis **Profils → Mettre à jour** ou **Mises à jour → Mettre à jour** en bas de la fenêtre. RustSynapse utilise en priorité l’assistant installé avec RustApps. Une fois la mise à jour acceptée, il attend la fin des opérations et la sauvegarde des réglages avant de redémarrer. Ferme aussi l’aperçu AZERTY s’il est ouvert. Si l’assistant est absent, le même menu donne accès aux [versions sur GitHub](https://github.com/devnsanchez/RustSynapse/releases).

## Visuels des périphériques

RustSynapse dessine les touches, les boutons et les zones lumineuses à partir des modèles pris en charge. La vue détaillée affiche le clavier complet avec son repose-poignets. Le Studio, les affectations et les réglages analogiques partagent les mêmes repères. Dans **Profils**, **Diagnostic** et la **Zone de test**, survole une vignette pour agrandir le visuel.

Pour voir le Huntsman dans la nouvelle version tout en gardant une session ouverte, utilise `rustpilot rustsynapse preview.open`. La fenêtre **Aperçu AZERTY** affiche le clavier, sa vue détaillée et Chroma Studio. Les essais de couleur restent dans cette fenêtre. Tu peux la fermer avec la croix sans modifier tes profils, ton brouillon ou tes périphériques. La commande `rustpilot rustsynapse preview.status` indique la version et le dernier onglet affiché.

Si tu disposes déjà des photos calibrées des versions précédentes et du droit de les utiliser, tu peux les conserver dans `%LOCALAPPDATA%\RustSynapse\visuels`. Les fichiers sont vérifiés au premier usage. Une absence ou une différence rétablit le dessin intégré de l’appareil concerné. Les photos restent locales, hors des profils, des exports et de la distribution. Les [notes historiques](docs/essais-0.10.2.md) identifient les sources du clavier.

## Premiers réglages

1. **Accueil** détecte les appareils Razer USB et HID présents sur le PC. Les modèles disponibles apparaissent avec leurs valeurs lues. Clique sur le visuel pour accéder aux réglages. L’icône de diagnostic en haut à droite indique les modèles non pris en charge et les difficultés de lecture.
2. **Éclairage synchronisé** applique un effet commun aux appareils cochés. Vérifie la luminosité et confirme l’envoi. La synchronisation porte sur les réglages, chaque appareil conserve sa propre horloge. Les DPI et la fréquence restent inchangés.
3. **Affectations** ouvre les affectations du périphérique. Active les affectations Windows, les raccourcis et les profils automatiques séparément. Réduis RustSynapse pour les garder actifs. L’icône près de l’horloge permet de le rouvrir.
4. **Enregistrer** ou **Ctrl+S** conserve sur ce PC les profils, les scènes fixes, les affectations et les macros. **Appliquer** communique avec le matériel après confirmation. Les changements effectués directement dans la mémoire du matériel peuvent persister après fermeture.
5. Pour reprendre la bibliothèque avant la dernière modification enregistrée, choisis **Profils → … → Version précédente**, vérifie les éléments puis confirme et enregistre. Un import suspend les automatisations. L’enregistrement identique ne remplace pas la sauvegarde précédente.

## Commandes de jeu et mesures du tapis

**Huntsman V3 Pro → Jeu** regroupe les doubles actions et la manette. Choisis **Configurer ce profil**, indique le nom du jeu ou utilise **Parcourir**, puis enregistre avec **Ctrl + S**. La liste de jeux est celle du profil. L’activation est manuelle pour chaque session. Quitter le premier plan du jeu relâche les commandes. Échap dans le jeu arrête la session.

- En mode **Maintien**, la touche d’origine continue de fonctionner. Par exemple, Z fait marcher et Maj s’ajoute après 250 ms pour courir. On peut associer jusqu’à huit touches, conserver la première sortie ajoutée ou la remplacer au deuxième seuil. Windows voit les touches de tous les claviers connectés. Utilise des jeux acceptant les commandes clavier Windows et évite les raccourcis système.
- **Essayer F7** vérifie séparément le maintien et la course physique, sans émettre de touche. La commande par profondeur reste indisponible jusqu’à réception des deux seuils et du relâchement. Le logiciel laisse le clavier dans son mode de saisie.
- La **manette virtuelle** est désactivée par défaut. Si ViGEmBus est déjà actif, elle peut utiliser ZQSD pour le stick gauche ou Q/D pour tourner et Z/S pour les gâchettes. En mode Maintien, la progression est temporelle. La sortie est bloquée si Rocket League est lancé ou associé au profil. Le contrôleur matériel du Huntsman reste géré séparément par Windows.
- **DeathAdder → Performances → Mesurer sur le tapis** ouvre deux contrôles. Compare les DPI sur une distance connue de 50 à 300 mm. La correction proposée pour un axe reste facultative et passe par le brouillon. Pour comparer le suivi à plat et sur deux cales d’épaisseur connue, garde le capteur dégagé. Termine par un retour à plat. Ce contrôle ne programme aucune hauteur de décrochage.

Voir le [bilan des essais de la version 0.9.0](docs/essais-0.9.md).

## Veille et diagnostic

Dans **Accueil → Éclairage synchronisé**, coche les appareils concernés puis ouvre **Veille**. Choisis l’extinction au passage de l’écran en veille, un délai d’inactivité de la session Windows de 1 à 120 minutes, ou les deux. **Activer pour cette session** garde le contrôle tant que RustSynapse reste ouvert. Au réveil, la luminosité d’origine est rétablie si aucune autre modification n’est détectée. Un changement de périphérique ou un nouvel envoi de profil peut interrompre cette veille. En cas de perte de connexion, réveille l’appareil et contrôle son éclairage. La fermeture forcée peut empêcher la restauration.

Ouvre le diagnostic en haut à droite, puis **Mémoire des périphériques → Lire les mémoires**. Ce relevé est en lecture seule. La liste du Huntsman permet de rechercher une touche, de comparer Standard et Hypershift et de consulter son point d’activation. Les profils signalés par le récepteur de la DeathAdder sont consultables sans changer de profil actif. Relance le relevé après une modification.

## Tester sans modifier les profils

**Accueil → Zone de test** propose cinq essais. **Test automatique** déclenche cinq séquences prédéfinies et contrôle les caractères réellement reçus dans la fenêtre. Essaie aussi F7, Maj + F7, les boutons latéraux et le clic molette. Relâche les touches entre les essais. Les indicateurs distinguent simulation et entrée reçue. Le dernier signal Windows de F7, des boutons 4 et 5 ou du clic molette indique le modèle si Windows le communique à la fenêtre au premier plan. Les chemins et numéros de série ne sont pas conservés. Une touche simulée ne valide pas un appui physique. Échap ou un changement de fenêtre arrête les séquences.

**Macros → Tester** affiche le déroulé de la macro sélectionnée. **Affectations → Tester** présente les actions du profil. Les raccourcis utilisateur, clics, commandes USB et lancements sont uniquement prévisualisés. Les entrées non transmises à la fenêtre par Windows peuvent être choisies dans la liste. Suspends les raccourcis et les affectations avant un test.

## Fermeture et démarrage du PC

Dans **Profils**, trois options indépendantes sont désactivées par défaut.

- **Fermer dans la zone de notification** masque la fenêtre avec la croix et conserve les brouillons et les commandes actives. Un clic sur l’icône près de l’horloge rouvre RustSynapse. Pour sortir, choisis **Quitter** dans son menu. Les modifications non enregistrées demandent confirmation. Cette préférence reste sur ce PC dans `fenetre.json` et ne modifie aucun profil. Sans icône disponible, la fermeture habituelle reste accessible.
- **Ouvrir RustSynapse avec Windows** inscrit cette copie de l’application au démarrage du compte Windows courant. Elle s’ouvre normalement, sans service ni élévation de privilèges. Décoche cette case avant de déplacer le fichier. L’option utilise la [clé Run du compte Windows](https://learn.microsoft.com/windows/win32/setupapi/run-and-runonce-registry-keys). Une entrée différente portant le même nom reste protégée.
- **Réactiver les commandes Windows à l’ouverture** mémorise les raccourcis et affectations déjà activés après confirmation. Si des programmes sont liés à tes profils et que les affectations sont actives, coche aussi **Suivre les programmes liés à chaque ouverture** dans la confirmation. Seules les commandes Windows suivent alors le programme au premier plan. La sélection des appareils reste intacte pour les envois manuels.

Toute modification enregistrée ou désactivation des commandes concernées annule la reprise. La préférence locale `session.json` est liée à l’empreinte de la bibliothèque et reste exclue des exports. Les envois automatiques de réglages USB et les animations demandent une nouvelle confirmation par session. Les macros et affectations qui commandent les DPI ou la lumière ne les modifient qu’au déclenchement de la commande.

## Clavier Huntsman V3 Pro

- **Rapid Trigger** permet de cliquer sur une touche pour lire sa mémoire, régler le point d’activation et personnaliser les distances à la descente et à la remontée. La grille française couvre 104 touches, hors Fn. Le menu de sélection propose notamment ZQSD, les flèches, les touches de fonction et le clavier entier. Ctrl + clic ajuste la sélection. Lis les valeurs, modifie uniquement les paramètres voulus et vérifie les différences avant de valider. **Préréglages → Restaurer l’original** reprend les valeurs sauvegardées. Une opération interrompue peut être reprise sur le même clavier et le même profil matériel.
- **Snap Tap → Lire la paire** affiche l’état de la mémoire active. Choisis une paire et vérifie les règles du jeu concerné avant de l’activer. Sur ce modèle, la dernière touche pressée a la priorité.
- **Avancé** propose le mode jeu selon les capacités lues. **Affectations → Mémoire embarquée** permet de lire séparément les couches Standard et Hypershift. Les commandes spéciales ou ambiguës restent protégées.
- Les sauvegardes de première écriture dans `analogique` et `affectations` restent sur ce PC, à côté de la bibliothèque. Conserve ces deux dossiers pour pouvoir restaurer les valeurs d’origine. Un export de bibliothèque ne les inclut pas.

## Chroma Studio

Le Studio affiche les 105 touches du clavier complet en AZERTY français. Sélectionne les touches directement sur le clavier pour modifier leurs couleurs. Le mode **Matrice** affiche les coordonnées des LED sur une grille technique. Les deux vues restent disponibles hors ligne.

1. Ouvre **Scènes** pour commencer avec un modèle, par exemple **Jeu · ZQSD**. Tu peux aussi garder la scène du profil et travailler directement dessus.
2. Choisis **Sélection**, **Pinceau** ou **Gomme**. Glisse pour sélectionner une zone. Ctrl + clic ajuste la sélection, Alt + clic isole une couleur et le clic droit prélève la couleur d’une touche. Ctrl + A sélectionne tout, Ctrl + Z annule et Ctrl + Y rétablit.
3. En mode Sélection, ouvre **Couleur unie** pour choisir un dégradé ou une palette. Chaque palette possède quatre couleurs modifiables. Clique sur **Remplir** pour modifier la sélection sur le calque actif.
4. Le panneau **Calques** permet de masquer, déplacer, dupliquer sur un emplacement vide ou vider un calque, et de régler son opacité. Sur une fenêtre étroite, ouvre le menu **Calque**. Une touche effacée laisse apparaître les couleurs du dessous. Le noir éteint la touche.
5. Pour une scène fixe, clique sur **Appliquer la scène** et confirme. Dans **Options**, **Utiliser dans ce profil** inclut la scène fixe dans les envois du profil si le clavier est coché. Le même menu permet d’afficher les 132 cellules de la matrice 6 × 22.

### Animer le clavier

Le menu **Scène fixe** propose onze effets, dont **Spectre**, **Cascade**, **Comète** et **Radar**. Avec **Par calque**, choisis séparément le mouvement, la durée de cycle et le sens des trois calques. Par exemple, applique une vague au fond et une respiration aux accents, en gardant les détails fixes. Le VU-mètre est réservé au clavier entier.

**Pause**, **Début** et la barre de lecture agissent sur l’aperçu local. **Lancer sur le clavier** demande une confirmation et une durée. Le flux temporaire atteint au maximum six images par seconde.

Dans **Options**, **Mémoriser** associe au profil le mode choisi et sa durée de diffusion. **Enregistrer** conserve le profil sur ce PC. **Rappeler** reprend l’animation mémorisée. **Retirer l’animation** conserve les calques et leurs réglages. Le démarrage de la diffusion reste manuel.

**Scènes → Exporter** enregistre uniquement les trois calques et leurs mouvements dans un fichier JSON. **Importer** remplace les calques du brouillon et laisse les autres réglages du profil en place. Ctrl + Z annule cet import. Pour lire les mouvements par calque sur un autre PC, utilise RustSynapse 0.10.0 ou une version compatible.

Avec **VU-mètre audio**, le clavier suit le niveau de la sortie Windows par défaut au moment du lancement. Les couleurs viennent de ta scène. L’aperçu à l’écran est simulé. La mesure utilise uniquement le niveau de crête de la sortie, sans enregistrement ni accès au microphone. Relance l’animation si tu changes de sortie.

**Arrêter l’animation** ou quitter normalement restaure l’effet intégré précédent lorsqu’il a été reconnu avec tous ses paramètres. L’application relit l’effet et la luminosité. Une scène personnalisée externe ne peut pas être reconstituée, la scène fixe de Studio sert alors de repli. En cas de débranchement ou de conflit avec Synapse, vérifie l’éclairage avant de le réappliquer.

## Essayer les deux couches

1. Dans **Macros**, clique sur **Ajouter une macro**. Nomme-la, par exemple *Copier-coller*. Dans **Séquence → Modifier en texte**, saisis `Ctrl+C, 150 ms, Ctrl+V`. Laisse le raccourci facultatif vide.
2. Ouvre **Affectations → Sous Windows → Souris**. Sélectionne le repère du bouton 5 sur le dessin de la DeathAdder V2 Pro. Sur **Standard**, choisis **Choisir une action → Multimédia → Lecture / pause**.
3. Passe sur **Hypershift** et sélectionne **Bouton 4** comme bouton à maintenir. Sur le bouton 5, choisis **Macro** et sélectionne *Copier-coller*. Le bouton 4 est désormais réservé à la seconde couche.
4. **Enregistrer** ou **Ctrl+S** conserve la bibliothèque. **Activer pour cette session** demande confirmation avant de remplacer les commandes dans Windows. Commence dans un document d’essai. Sélectionne du texte, maintiens le bouton 4, clique sur le 5 et relâche les deux boutons.
5. Pour retrouver les commandes habituelles, clique sur **Désactiver** dans Affectations ou quitte RustSynapse. Réduire la fenêtre garde les commandes actives. Un clic sur l’icône de notification réaffiche la fenêtre.

## Affectations Windows

**Affectations → Sous Windows → Détecter** ouvre une zone active pendant dix secondes. Appuie sur une touche compatible, par exemple Maj + F7, ou sur le bouton de la souris. **Sélectionner** ouvre la bonne commande et la bonne couche. Le choix de l’action reste distinct. La détection s’arrête à la perte de focus, à l’expiration ou avec Échap. Les raccourcis globaux doivent être suspendus. Une commande DPI interne à la souris peut ne produire aucune entrée Windows.

Les affectations s’appliquent à **tous les claviers et toutes les souris de la session**. Les deux boutons latéraux, le clic molette et les défilements verticaux et horizontaux sont disponibles. Le clavier propose les touches de fonction hors F12, la navigation, le pavé et le multimédia. Les touches grisées restent protégées. Maj, Ctrl, Alt, le bouton 4 ou le bouton 5 activent la seconde couche. Ctrl, Alt et les boutons latéraux permettent aussi de choisir des lettres et des chiffres. Avec un bouton latéral, la ponctuation française et Espace sont aussi disponibles. Relâche la combinaison clavier en moins de deux secondes. La couche latérale se désarme après huit secondes de maintien.

- **Raccourci**, **Multimédia**, **Clic / roue** et **Texte** envoient la commande dans la fenêtre active. Les clics incluent le double clic et le défilement horizontal. **Micro** bascule le mode muet de l’entrée Windows par défaut. Cela peut réactiver un microphone coupé.
- **DPI** commande la DeathAdder depuis la souris ou le clavier. Sélectionne un palier, fais défiler les paliers, choisis une valeur fixe ou une variation. Le mode temporaire restaure la valeur précédente au relâchement, au changement de fenêtre ou au bout de dix secondes. Il préserve un changement externe détecté. Les paliers en mémoire ne sont pas réécrits.
- **Profil** change le profil local et les affectations actives. **Éclairage** envoie uniquement l’éclairage du profil et de l’appareil choisis. Sur le clavier, le choix Studio du profil est respecté.
- **Ouvrir** lance un exécutable local sans arguments ou une adresse HTTP(S). Vérifie les chemins, les adresses et le contenu des macros dans une bibliothèque importée avant d’activer les commandes. Par défaut, l’activation est propre à la session.

## Macros

1. Depuis l’accueil, choisis **Créer une macro**. Prends un modèle ou **Ajouter une macro** pour commencer à zéro. **Parcourir les modèles** reste disponible dans la bibliothèque. Chaque modèle ouvre une copie indépendante, sans raccourci actif.
2. Choisis **Touche** pour composer un raccourci sur le clavier AZERTY. **Souris**, **Pause**, **Texte** et **Média** ajoutent des étapes sans syntaxe à apprendre. Pour copier puis coller, choisis successivement **Touche → Copier**, **Pause → 150 ms**, **Touche → Coller**. Tu peux aussi partir du modèle **Copier et coller**.
3. Vérifie la chronologie et son aperçu sans exécution. Clique sur le titre pour renommer la macro. **Enregistrer** conserve les modifications sur ce PC. **Affecter** permet de choisir puis de confirmer une touche ou un bouton dans le profil. L’activation des commandes reste séparée.

Pour modifier les macros en lecture seule, suspends les affectations ou désactive les raccourcis actifs depuis le bandeau. Utilise **+ Étape** pour les autres actions, **Répéter** dans la chronologie pour le nombre de passages et **Séquence** pour la vitesse ou l’édition en texte, et **Options** pour les exports. Le menu **…** d’une étape permet de la dupliquer, de l’entourer d’une boucle ou de la retirer. Un brouillon vide peut être enregistré s’il n’a ni déclencheur ni liaison.

Pour modifier plusieurs étapes, utilise **Maj + clic** pour une plage ou **Ctrl + clic** pour les choisir séparément. La sélection se déplace, se duplique ou se supprime en bloc. Le réglage des délais peut s’appliquer aux étapes choisies. Dans la chronologie, **Ctrl+A** sélectionne tout, **Ctrl+D** duplique, **Suppr** retire, **Ctrl+Z** annule et **Ctrl+Y** rétablit.

Les modèles fournis permettent de démarrer une macro, de la prévisualiser sans exécution et de l’associer à une touche. La barre d’édition propose l’insertion, la duplication, le traitement des délais en lot et 32 niveaux d’annulation. Coche **Maintiens** pour chronométrer les appuis isolés. **Capturer ici** capte les touches, clics et crans dans la zone visible pendant dix secondes au plus. Active **Mouvements** pour les déplacements relatifs. Choisis un compte à rebours de 0 à 5 s et un délai enregistré, fixe ou nul. Échap ou la perte de focus arrête la capture. La capture ignore les contenus du presse-papiers. Réordonne les étapes avec la poignée de gauche ou les flèches. Le champ **Dossier** permet de regrouper les macros. La recherche porte sur le nom et le dossier. **Liaisons et appels** indique où la macro est utilisée.

Exemples dans **Séquence → Modifier en texte** pour construire une séquence.

| Séquence | Résultat |
|---|---|
| `Ctrl+C, 150 ms, Ctrl+V` | Pause explicite entre deux raccourcis |
| `Maintien 250 A, Aléatoire 80 120, B` | Maintien de A puis délai variable avant B |
| `Boucle 2, Macro Accent, Fin boucle` | Deux passages dans la macro existante *Accent* |
| `Texte Bonjour%2C%20Alex` | Saisie Unicode de « Bonjour, Alex » |
| `Déplacer -12 23, Double clic` | Déplacement relatif et double clic dans la fenêtre active |

L’éditeur graphique encode automatiquement les espaces, virgules, signes de multiplication et pourcentages des champs de texte. Les boucles et appels imbriqués sont bornés et les appels circulaires refusés. Une ouverture de site ou de programme doit terminer la macro, sans répétition. Les actions de souris exigent que le pointeur reste dans la fenêtre de départ. Le changement de fenêtre, Échap ou la désactivation interrompt la lecture.

**Lecture** se règle séparément pour chaque affectation. Choisis une exécution, un nombre de passages, le turbo au maintien, la bascule au second appui, le pas à pas ou une file allant jusqu’à quatre appuis supplémentaires sur la même commande. Pour une macro en **Trois phases**, indique combien d’étapes développées réserver au début et à la fin. Les étapes centrales se répètent pendant le maintien. Les modes au maintien exigent une touche ou un bouton, sans Maj, Ctrl ni Alt. Les autres lectures simultanées sont ignorées.

La bibliothèque accepte 256 macros, 512 étapes après développement des boucles et appels, 1 à 99 passages, 4 096 actions et dix minutes par lecture au maximum. Délais et maintiens vont de 1 à 60 000 ms. Les raccourcis globaux indépendants du profil nécessitent Ctrl ou Alt, hors F12, et une activation distincte.

L’import XML gère un sous-ensemble des formats Synapse 3 et 4. L’export XML cible Synapse 4. La version 0.3.0 vérifie sept cas d’aller-retour avec son propre lecteur. Conserve une copie JSON pour les délais aléatoires et les fonctions non représentables. L’export d’une seule macro retire le raccourci et développe les appels imbriqués. L’export de bibliothèque préserve les références et les liaisons.

## Mémoire embarquée

Dans **Affectations → Mémoire embarquée**, choisis l’appareil, la touche et la couche, puis **Lire l’affectation**. Le catalogue comprend 85 entrées du DeathStalker, 83 touches du Huntsman et 8 commandes de la DeathAdder hors clics protégés. Les actions dépendent de la source. Il propose notamment des touches, combinaisons, commandes multimédias, clics, turbo, profils physiques et actions DPI. Hypershift s’affecte sur la couche normale de la commande à maintenir. La touche Fn du clavier relève du micrologiciel.

### DeathAdder V2 Pro

Sur le **récepteur HyperSpeed 007D avec micrologiciel 2.04**, réveille la souris et choisis **Souris → Standard** ou **Hypershift**. Clique sur un repère de la souris, ou choisis la commande dans la liste pour accéder aussi aux deux boutons DPI et au bouton de profil. **Lire l’affectation → Action simple** permet de choisir une commande. **Écrire…** affiche la confirmation. Pour annuler une modification, relis le bouton puis choisis **Restaurer l’original…**. Les clics gauche et droit restent protégés.

**Souris → Relevé des 10 boutons** lit les commandes, clics principaux inclus. Clique sur la valeur d’une couche confirmée pour ouvrir ce bouton et le relire avant modification. Les couches ambiguës sont indiquées explicitement. Dans **Options**, mémorise une référence locale pour comparer un prochain relevé de cette souris et de cette mémoire, ou copie un JSON sans identifiant matériel. Une référence sert à la comparaison uniquement. Elle ne modifie aucun bouton et ne rétablit aucune valeur. Les relevés précédents restent dans le sous-dossier local `affectations/mouse-map-v1` sous la bibliothèque.

Sur le schéma, choisis le clic molette, le bouton 4 ou 5 ou le défilement, puis **Configurer sous Windows**. Cela fonctionne aussi lorsque la souris est en veille. Le choix de l’action et l’activation restent à confirmer. RustSynapse redemande les valeurs au premier mouvement reconnu de la DeathAdder dans sa fenêtre et réalise également des vérifications périodiques.

### Copier une macro dans la DeathAdder ou le Huntsman

1. Dans **Macros**, prépare une séquence de frappes ou de clics. Choisis **Options → Affecter à la DeathAdder…** ou **Affecter au Huntsman…**. Autre accès possible par **Affectations → Mémoire embarquée**.
2. Choisis la touche et la couche, puis **Lire l’affectation → Macro embarquée**. Le stockage utilise les positions physiques du clavier français AZERTY. Touches, combinaisons, clics, molette verticale, délais, maintiens et boucles compatibles sont traduits. Texte Unicode, déplacements, commandes web ou système et délais aléatoires nécessitent le mode Windows.
3. Vérifie le résumé et confirme **Copier dans la souris…** ou **Copier dans le clavier…**. La copie utilise un nouvel emplacement et une lecture par appui. Elle est indépendante des modifications ultérieures de la bibliothèque. N’interromps pas la communication USB.
4. Pour revenir en arrière, relis la même touche sur la même couche et dans la même mémoire puis choisis **Restaurer avant la macro…**. Le journal de l’opération et les originaux sont indispensables. Les macros d’autres logiciels sont protégées. En cas d’interruption, relis la touche avant de réessayer.

Sur le récepteur 007D testé, la souris accepte une séquence de 2 048 octets au maximum dans RustSynapse. La copie nécessite une souris éveillée. Prévois quelques secondes pour la vérification des boutons. Le retrait libère l’identifiant et rend les pages de 256 octets recyclables. Survole le nombre de Ko libres pour voir les compteurs. RustSynapse ne formate jamais la mémoire. L’installation est bloquée si la liste des macros ne tient pas sur une page de 32 identifiants. Une commande dont l’autre couche contient déjà une macro est protégée. La copie embarquée par câble 007C reste indisponible.

Le Huntsman peut renvoyer les anciens octets d’un emplacement libéré. RustSynapse conserve une empreinte du bloc supprimé et contrôle les références des 83 touches de la mémoire active avant réutilisation. Garde les sauvegardes locales. Un bloc inconnu reste protégé.

Une écriture explicite peut persister après fermeture. RustSynapse contrôle l’appareil, la mémoire et les deux couches avant envoi, sauvegarde les deux originaux localement dans `affectations` et relit les deux couches. Garde ce dossier sur ton PC pour la restauration depuis cette page. Les commandes non reconnues ou sans identifiant exploitable restent en lecture seule. Évite de modifier la même commande à la fois dans Windows et en mémoire embarquée.

## Indicateur de batterie du Mouse Dock Chroma

Dans **Accueil → Mouse Dock Chroma**, choisis les quatre couleurs et les trois seuils. **Enregistrer** conserve la palette du profil. **Activer l’indicateur** démarre le suivi pour cette session après confirmation. L’option **Uniquement en charge** reprend l’effet initial sur batterie. Décoche-la pour afficher aussi le niveau hors charge. La couleur respire pendant la charge et reste fixe à 100 %.

RustSynapse lit la batterie environ toutes les 20 secondes et modifie uniquement l’effet du dock lorsque nécessaire. **Arrêter l’indicateur**, changer de profil ou quitter normalement rétablit l’effet initial si aucune autre modification n’est détectée. Un débranchement, une fermeture forcée ou l’ouverture de Synapse peut empêcher cette restauration. L’indicateur s’arrête en cas de perte de communication avec la souris.

## Profils, performances et éclairage

- Crée une sauvegarde avec **Profils → … → Copier les valeurs lues → Enregistrer**, puis **Dupliquer**. Seuls les champs reconnus sont repris. Jusqu’à 128 profils, chacun avec 32 programmes liés par nom de fichier `.exe`. L’import/export JSON de la bibliothèque inclut les scènes, macros et affectations. Un import suspend les automatisations et demande confirmation.
- Pour un profil logiciel, décoche **Souris**, **Clavier** et **Dock** dans **Périphériques**. Vérifie ces cases dans chaque profil lié et dans le profil de retour. Active séparément les affectations et le changement automatique. Deux relevés successifs du premier plan, espacés d’environ une seconde, déclenchent un changement. On peut désigner un profil de retour au bureau. Un profil vide suspend les affectations jusqu’au prochain profil configuré.
- Si les appareils sont cochés, le changement automatique peut envoyer l’éclairage, les DPI et la fréquence de la souris, l’éclairage ou la scène du clavier et, si coché, l’éclairage du dock. **Les options avancées et les affectations embarquées restent manuelles.** Un envoi manuel de réglages suspend le changement automatique. Une erreur peut laisser des réglages partiellement appliqués. Actualise avant de réessayer.
- **DeathAdder** propose des DPI par axe, 125, 500 ou 1 000 Hz et jusqu’à cinq paliers. Les réglages de veille, de batterie ou de distance de détection dépendent des réponses de l’appareil. Le **DeathStalker** propose le mode jeu, l’atténuation et la veille selon les fonctions détectées.
- **RustChroma** propose notamment fixe, respiration, spectre, réactif et extinction. Le clavier dispose aussi de la vague et d’un effet étoilé bicolore. **Chroma Studio** compose une scène fixe ou animée sur trois calques avec opacité, sélections, dégradés, pipette, annulation et rétablissement. La vue AZERTY et la grille de 6 × 22 partagent les mêmes couleurs. L’envoi ponctuel conserve la luminosité existante.

Les données sont dans `%LOCALAPPDATA%\RustSynapse\profils.json`. À défaut, l’application recherche la bibliothèque de RustControl et la copie au premier enregistrement. L’original est conservé. Un fichier invalide bloque l’écrasement. `RUSTSYNAPSE_HOME` permet d’utiliser un autre dossier.

## Compatibilité et limites

| Appareil | Connexions pilotées | Essai sur ce PC |
|---|---|---|
| DeathAdder V2 Pro | Récepteur 007D et câble 007C | 007D, éclairage, affectations sur les deux couches et macro embarquée contrôlés puis restaurés |
| Huntsman V3 Pro | Câble 02A6 | Éclairage, affectation et stockage de macro testés avec restauration |
| Mouse Dock Chroma | USB 007E | Éclairage et indicateur testés avec restauration |
| DeathStalker V2 Pro | Câble 0292 et récepteur 0290 | Support conservé, appareil absent |

La recherche automatique vérifie les branchements toutes les trois secondes. Les valeurs sont relues chaque minute et après un envoi. Un seul appareil est piloté par catégorie, avec priorité au câble pour un même modèle. Plusieurs exemplaires ou claviers incompatibles entre eux bloquent la sélection ambiguë. Quand le récepteur 007D reste connecté sans réponse de la souris, la lecture est relancée toutes les huit secondes hors animation. Bouge la souris pour la réveiller.

Les autres modèles USB portant le code constructeur 1532 apparaissent aussi dans **Diagnostic**. Les interfaces HID Bluetooth qui signalent ce code au format USB-IF sont indiquées en détection seule, sans commande matérielle. Windows peut masquer cette information. La réponse RustPilot à `devices.list` expose aussi cet inventaire et son éventuelle erreur, sans chemin d’instance.

RustSynapse et RustCore Chroma partagent un verrou Windows par type d’appareil Razer dans la même session. Une opération conserve le verrou jusqu’à la fin des échanges USB et de la vérification. Un effet continu peut réserver le périphérique jusqu’à son arrêt. Si la réservation échoue, RustSynapse signale que l’appareil est occupé et n’envoie aucune commande. La détection des appareils présents reste indépendante.

Consulte le [bilan de la version 0.8.0](docs/essais-0.8.md), les [essais de la DeathAdder et du Huntsman de la version 0.7.0](docs/essais-0.7.md), les [vérifications de la version 0.6.0](docs/essais-0.6.md), les [essais de la version 0.5.0](docs/essais-0.5.md) et les [essais RVB de la version 0.4.0](docs/essais-0.4.md). Le périmètre reste partiel face à [Razer Synapse 4](https://www.razer.com/synapse-4). Les autres modèles, le Bluetooth, les fonctions audio Razer, le cloud, les mises à jour de micrologiciel, la migration complète des profils propriétaires, les macros embarquées hors Huntsman 02A6 et DeathAdder 007D en micrologiciel 2.04, les entrées analogiques de type manette et les intégrations Chroma de jeux ne sont pas couverts. Les applications utilisant les entrées brutes ou un niveau de privilèges différent peuvent ignorer les commandes Windows.

## Sources et vérifications

Le dossier source contient un projet Cargo indépendant. Utilise Rust stable pour Windows x64 MSVC avec le SDK Windows et les outils de compilation Visual Studio. Les scripts de vérification et de distribution utilisent PowerShell 7.4 ou ultérieur.

```powershell
cargo run --release --locked
cargo run --release --locked --bin probe
cargo test --release --locked --all-targets
cargo clippy --release --locked --all-targets --all-features -- -D warnings
.\tools\compare.ps1
.\tools\package.ps1
```

Le diagnostic `probe` ne demande que les valeurs des périphériques. Ferme l’interface pendant le diagnostic pour éviter des accès simultanés. La [procédure Rust Anything](docs/verification.md) explique le contrôle face aux méthodes C# d’OpenSynapse.

Le script `python -I -S tools/notices.py` régénère les [mentions des dépendances et polices](docs/THIRD-PARTY-NOTICES.txt) depuis le cache Cargo. L’archive inclut les sources et la licence.

Les macros embarquées adaptent les [protocoles OpenSynapse 52220e76](https://github.com/A1mAssist/OpenSynapse/tree/52220e769e7308009b4e47d9f6af2bf7609b6881/src/OpenSynapse.Windows/Macros). Le protocole de RustChroma adapte des parties d’[OpenSynapse](https://github.com/A1mAssist/OpenSynapse/tree/11bd494e2ae88a85f68acab33d2946f093cef8df), copyright © 2026 A1mAssist. Projet distribué sous [GNU AGPL version 3 uniquement](LICENSE). RustSynapse est indépendant de Razer. Le code est fourni sans garantie.
