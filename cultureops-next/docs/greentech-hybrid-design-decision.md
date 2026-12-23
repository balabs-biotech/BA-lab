# GreenTech — décision de direction visuelle hybride

Date : 2026-12-23
Branche : `cultureops-next/rust-first`
Périmètre : GreenTech uniquement

## Décision

La direction hybride est retenue comme base de conception. Elle associe :
- la crédibilité visuelle d'un instrument scientifique de terrain ;
- la simplicité opérationnelle d'une application agricole destinée aussi aux débutants ;
- une identité botanique/environnementale discrète, sans décor qui gêne la lecture ou les tâches.

Cette décision autorise la conception et l'implémentation progressive de l'interface GreenTech. Elle n'autorise ni la modification du moteur Rust, ni les changements dans Mycology ou Laboratory, ni la fusion de PR #438, ni le déploiement.

## Principes visuels

### Identité
- Fonds : encre profonde et graphite, avec surfaces légèrement différenciées.
- Texte : ivoire chaud, contrastes lisibles.
- Accent principal : vert botanique utilisé pour les actions positives et les états confirmés.
- Accent secondaire : cuivre / or patiné réservé aux repères, métadonnées et alertes non critiques.
- Visuels : cartes de parcelles, textures topographiques et motifs botaniques très subtils ; aucune illustration décorative ne doit concurrencer les données.
- Éviter les gradients SaaS génériques, le glassmorphism, les halos, les effets lumineux permanents et les cartes surchargées.

### Hiérarchie d'information
1. Action courante et site sélectionné.
2. Résumé compréhensible en langage courant.
3. État des données : disponible, actualisation, ancien, indisponible ou hors ligne.
4. Détails scientifiques et provenance dans une zone secondaire dépliable.

### Typographie et contrôles
- Texte courant : cible initiale 14–16 CSS px sur Web, à valider en conditions réelles.
- Libellés et métadonnées : éviter les tailles inférieures à 12 CSS px pour les éléments utiles à une tâche.
- Contrôles tactiles : zones généreuses, libellés explicites, focus visible et états désactivés compréhensibles.
- Les nombres, unités, coordonnées et identifiants scientifiques doivent rester lisibles et correctement isolés dans les textes RTL.

## Structure des écrans

### Accueil
- En-tête sobre : GreenTech, langue, compte/connexion.
- Bloc principal : site actif ou invitation à ajouter une exploitation.
- Trois actions principales : Exploitations, Climat, Végétation.
- Résumé des informations disponibles et de leur fraîcheur.
- Ne pas afficher de compteurs fictifs ni de métriques sans données réelles.

### Exploitations
- Liste claire des fermes, serres et parcelles.
- Action « Ajouter une exploitation » toujours visible.
- Formulaire progressif : nom et type d'abord ; coordonnées facultatives, ajoutables ensuite.
- Pour chaque site : nom, type, état de géolocalisation et action principale.
- Modification et confirmation explicite des coordonnées.
- Les sites sans coordonnées restent enregistrables et consultables ; les fonctions qui en dépendent expliquent ce qui manque.

### Climat
- Commencer par le site choisi, la période et un résumé lisible.
- Graphique accompagné d'un tableau accessible.
- NASA POWER doit être identifié comme estimation issue d'une grille, distincte des mesures de capteurs locaux.
- Source, résolution, unités, qualité et date de récupération disponibles dans les détails.

### Végétation
- Liste des acquisitions Sentinel-2 avec date et couverture nuageuse.
- Aperçu NDVI déclenché explicitement.
- Expliquer que l'indice est un contexte satellitaire régional et non une délimitation de parcelle, une estimation de rendement ou un diagnostic causal.

## Navigation multi-plateforme

### Web
- Bureau : navigation latérale persistante avec libellés et état actif ; barre supérieure pour langue et compte.
- Mobile : navigation compacte toujours découvrable, de préférence barre inférieure à quatre destinations ; abandonner la navigation principale reposant sur un ruban horizontal défilant.
- Conserver l'architecture HTML/CSS/JavaScript existante.

### Android
- Navigation native à quatre destinations : Accueil, Exploitations, Climat, Végétation.
- Utiliser les composants natifs existants ; ne pas introduire de WebView ni de framework UI supplémentaire.
- Prioriser l'action du jour, le site actif, l'état réseau/données et la navigation.

Les deux plateformes partagent vocabulaire, hiérarchie, tokens, règles de validation et états métier, sans imposer des layouts identiques.

## Langues et RTL

Langues de lancement : français, anglais et arabe standard.
- Traduire tous les textes statiques et dynamiques, y compris validation, erreurs, aides, tableaux et états vides.
- Appliquer `lang` et `dir` au document/conteneur concerné.
- Utiliser des propriétés CSS logiques (`margin-inline`, `padding-inline`, `inset-inline`, etc.) plutôt que des directions physiques.
- Vérifier l'ordre de navigation, les icônes directionnelles, les formulaires, les tableaux, les dates, les nombres, les coordonnées, les URL et les identifiants.
- Ne pas mélanger arbitrairement les segments arabes et latins : isoler les coordonnées et identifiants avec les mécanismes bidi adaptés.
- Prévoir l'expansion des libellés anglais et arabes ; aucun texte ne doit être tronqué pour conserver une composition graphique.

## États obligatoires

Chaque parcours doit distinguer visuellement et textuellement :
- chargement ;
- données disponibles ;
- liste vide avec une action utile ;
- erreur récupérable avec réessai ;
- données anciennes avec date de dernière récupération ;
- absence de connexion ;
- opération en attente de synchronisation, uniquement lorsque cette capacité existe réellement ;
- accès refusé / session expirée.

Ne jamais afficher « synchronisé », « hors ligne » ou « capteur connecté » sans preuve issue de l'état réel.

## Ordre d'implémentation

1. Corriger et vérifier l'anomalie des séquences littérales `\\n` dans le CSS inline existant ; établir le rendu de référence.
2. Construire le socle visuel hybride : tokens, navigation, barre supérieure, responsive, langue et RTL.
3. Réaliser le parcours Exploitations de bout en bout sur Web et Android : liste, ajout, édition, coordonnées facultatives puis confirmation.
4. Harmoniser les états d'authentification, de chargement, d'erreur et de données anciennes.
5. Reprendre Climat, puis Végétation.
6. Ajouter les contrôles d'accessibilité, captures de référence et vérifications navigateur/appareil.

## Critères d'acceptation du premier lot

- Aucun changement hors GreenTech.
- Aucun changement du moteur Rust, du schéma Supabase ou des contrats de données sans nécessité démontrée.
- Les parcours existants d'authentification, de lecture météo et de recherche satellite restent fonctionnels.
- Un débutant peut ajouter un site sans coordonnées et comprendre l'étape suivante.
- Le parcours est utilisable en français, anglais et arabe RTL.
- Les actions principales sont lisibles et accessibles sur téléphone.
- Les tests structurels existants sont exécutés ; toute limite de test visuel ou appareil réel est déclarée.

## État

Direction hybride sélectionnée. Spécification de conception enregistrée. L'implémentation doit avancer par lots vérifiables et rester limitée à GreenTech.
