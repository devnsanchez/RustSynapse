# RustSynapse 0.6.0 · Vérifications du 27 décembre 2026

## État du PC

Les tests ont eu lieu sans Razer Synapse en cours d’exécution. Le profil Bureau contient le brouillon Macro 1 et aucune affectation Windows active. Les tests utilisent des commandes temporaires et ne nécessitent aucune modification de cette bibliothèque.

| Appareil | Essai | Résultat |
|---|---|---|
| Huntsman V3 Pro, USB 02A6 | Instantané de l’éclairage, diffusion de cinq images de six lignes, arrêt puis deux relectures | Effet fixe #248E1F à 100 % rétabli. Aucun changement de luminosité ni de mode jeu |
| Huntsman V3 Pro | Comparaison au relevé antérieur aux essais de la version 0.5 | Les deux couches des 83 affectations, F7 comprise, et les 104 réglages analogiques correspondent à l’original |
| Huntsman V3 Pro | Inventaire des macros embarquées | Aucun emplacement occupé, 167 672 octets libres. Le compteur secondaire de recyclage est toujours à 501 976, comme après les essais 0.5 |
| Mouse Dock Chroma 007E | Relecture uniquement | Effet fixe #248E1F à 100 %, identique au relevé antérieur |
| DeathAdder V2 Pro, récepteur 007D | Détection USB et demande de relevé des dix boutons | Récepteur présent, souris en veille. Relevé refusé faute d’identification. Aucun réglage envoyé à la souris |

Les écritures de F7 et de la macro embarquée ont été effectuées puis annulées lors des [essais 0.5](essais-0.5.md). Cette version les a vérifiées par relecture. Le détail des essais antérieurs d’éclairage des trois appareils est disponible dans les [essais 0.4](essais-0.4.md).

## Windows et application

- 189 tests automatisés réussis, répartis entre 57 tests de bibliothèque et 132 tests d’application. Le relevé de souris est testé sur des réponses simulées, y compris les couches ambiguës, le changement de mémoire et la comparaison avec une référence locale.
- Trois essais interactifs Windows réussis. Deux réservent et libèrent les raccourcis et les affectations de souris. Le troisième lie F24 à une macro temporaire qui produit F23 après 35 ms. Windows reçoit une frappe F24 synthétique. Le lecteur de RustSynapse traite le raccourci et la fenêtre dédiée vérifie les événements F23 enfoncé et relâché, puis la libération de F24. La fenêtre doit avoir le focus avant tout envoi.
- L’interface de détection a reconnu Maj + F7 par entrée synthétique et sélectionné la couche Hypershift du clavier. Le raccourci « Configurer sous Windows » a ouvert le bouton 4 depuis le mode mémoire embarquée. Aucune action permanente n’a été affectée.
- La reprise des affectations liées aux programmes a été testée hors matériel. Les réglages USB sont retirés de la copie transmise au moteur de profils. L’option d’ouverture avec Windows est vérifiée sans inscrire l’application sur le compte de l’utilisateur. Aucun redémarrage du PC.
- Les appuis physiques et la lecture réelle du nouveau relevé des dix boutons restent à vérifier quand la souris sera éveillée. Le câble 007C n’est pas branché. Le récepteur 007D ayant précédemment renvoyé un sélecteur ambigu, une affectation en mémoire ne peut pas être écrite et restaurée de façon vérifiable sur ce récepteur. Les affectations Windows restent disponibles avec RustSynapse ouvert ou réduit.

Les cinq cartes de la zone de test séparent la simulation du déclencheur et la réception d’une entrée. La réception des marqueurs automatiques contrôle le lecteur de macro. Elle ne prouve pas l’origine physique de l’appui. Les affectations Windows concernent les périphériques de la session, y compris lorsque le dernier signal de la zone de test peut être attribué à un modèle précis.
