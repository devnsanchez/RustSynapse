# Sécurité de RustSynapse

Cette version en préparation vise Windows x64. Le périmètre actuel est « Bêta ciblée ». Créez une sauvegarde matérielle avant de modifier les touches.

## Signaler un problème confidentiel

Utilisez le [signalement privé GitHub](https://github.com/devnsanchez/RustSynapse/security/advisories/new) si cette fonction est disponible. Sinon, demandez un canal confidentiel au [mainteneur](https://github.com/devnsanchez) sans publier le détail de la faille. Ne joignez aucun profil, jeton, identifiant matériel, journal brut ni donnée personnelle.

Pour une anomalie ordinaire, indiquez la version, la version de Windows, le résultat attendu et le résultat observé avec des données fictives. Consultez la [notice de confidentialité](PRIVACY.md).

## Installation et mises à jour

Cette nouvelle version est en cours de qualification. Le workflow Windows lance les contrôles sur chaque envoi de code. Seule une fabrication manuelle avec un certificat configuré peut préparer un brouillon. La publication nécessite une revue distincte. La signature porte sur l’installateur Windows. Les composants internes doivent aussi être examinés avant diffusion.

Vérifiez la signature de l’éditeur, l’horodatage et l’empreinte SHA-256 de l’installateur. Une empreinte publiée seule ne prouve pas l’identité de l’éditeur. Les versions historiques peuvent être non signées. En cas d’alerte, arrêtez l’installation et laissez le fichier en quarantaine. Ne désactivez aucune protection.

La préparation d’un brouillon signé est distincte de la publication. Si un problème touche une version diffusée, le mainteneur doit suspendre sa diffusion, conserver l’empreinte, évaluer les données touchées, tester la correction et publier une version supérieure après contrôle.
