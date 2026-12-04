# CultureOps Next — exploration des directions d'interface

Statut : directions de prototype, aucune direction sélectionnée.  
Prototype : `prototypes/record-directions.html`  
Données : jeu fictif explicitement marqué ; aucun appel Supabase.

## Brief commun

CultureOps est un outil de travail quotidien pour suivre des cultures, des lots, des observations, des mesures et leur traçabilité. Il doit rester utilisable par des personnes non techniques et ne doit pas imposer une carte mentale ou une navigation radiale pour réaliser les opérations courantes.

La structure commune explorée dans les trois variantes est volontairement stable :

- navigation principale explicite ;
- sélection d'une culture ;
- vues complémentaires Fiche, Journal et Réseau ;
- action d'enregistrement d'une observation accessible ;
- réseau de filiation comme exploration secondaire, jamais comme unique moyen de navigation.

Les mêmes données de démonstration et les mêmes actions sont utilisées pour comparer l'organisation, pas pour simuler trois produits différents.

## Direction 1 — Instrumental Workbench

**Axe :** poste de travail structuré, navigation latérale stable et densité opérationnelle.

Composition : rail permanent, barre de contexte et espace de travail à deux colonnes. La fiche et les états opérationnels occupent la colonne principale ; le journal et le contexte de filiation sont adjacents.

Avantages :
- chemins d'accès visibles et prévisibles ;
- bonne densité d'information sur un écran large ;
- adapté aux tâches répétées et aux utilisateurs experts.

Coûts :
- peut rappeler un tableau de bord SaaS traditionnel ;
- demande un vrai travail de composition, sinon les cartes deviennent une grille générique ;
- la navigation permanente prend une part de la largeur sur mobile.

## Direction 2 — Field Notebook

**Axe :** carnet éditorial, chronologie au centre et contexte latéral.

Composition : index des cultures, fiche principale, chronologie et notes de contexte. Typographie éditoriale plus chaleureuse et priorité donnée à la lecture de l'historique.

Avantages :
- rend les observations et la temporalité immédiatement compréhensibles ;
- rapproche le logiciel du carnet de laboratoire et du cahier de terrain ;
- favorise la documentation et la relecture.

Coûts :
- densité plus faible ;
- certaines opérations de lot peuvent être moins immédiatement visibles ;
- l'index et le journal peuvent prendre beaucoup de place sur téléphone.

## Direction 3 — Biological Atlas

**Axe :** contexte biologique spatial et identité visuelle plus marquée, tout en gardant les opérations explicites.

Composition : rail d'outils compact, index des organismes, espace de travail sombre et visualisation relationnelle comme panneau complémentaire. Le réseau ne remplace ni la fiche ni le journal.

Avantages :
- donne une identité forte à CultureOps ;
- rend les liens biologiques plus faciles à explorer ;
- peut différencier clairement la lecture biologique d'un simple registre administratif.

Coûts :
- risque de surcharge perceptive ;
- contraste, densité et lisibilité demandent une attention particulière ;
- coût GPU et accessibilité si la visualisation devient centrale ;
- la représentation des liens doit toujours être fondée sur des relations persistées.

## Principes communs à préserver

1. Les opérations courantes doivent être accessibles par des chemins directs, sans devoir parcourir un réseau.
2. Les faits enregistrés, les interprétations, les recommandations et les illustrations doivent être visuellement distingués.
3. Chaque relation biologique représentée doit être traçable à une donnée persistée ; une illustration ne doit jamais ressembler à une preuve scientifique.
4. Les états de chargement, vide, erreur, réussite et données incomplètes doivent être conçus comme des états de première classe.
5. Le fonctionnement clavier, tactile, RTL et avec mouvement réduit doit être prévu dès la conception.
6. La fiche et le journal doivent rester compréhensibles même si PixiJS, WebGL ou une visualisation avancée est indisponible.

## Limites de cette passe

- La page est un prototype de comparaison, pas une interface production.
- L'ajout d'observation est uniquement local au navigateur et ne persiste pas.
- Les listes, mesures, filiations et statuts affichés sont fictifs.
- Les autres sections de navigation sont volontairement désactivées dans ce prototype de fiche.
- Aucun résultat visuel desktop/mobile n'a encore été vérifié dans un navigateur automatisé ; le code et les points de rupture responsives sont à contrôler avant sélection.

## Étape de décision

La prochaine passe doit confronter les directions à des scénarios réels :
- ouvrir une culture en moins de quelques actions ;
- retrouver la dernière mesure et savoir quand elle a été prise ;
- enregistrer une observation ;
- comprendre l'état d'un lot et sa prochaine étape ;
- remonter à un parent puis revenir à la fiche ;
- basculer entre les espaces Mycology, GreenTech et Laboratory sans perdre le contexte.

Aucune direction ne sera promue dans le frontend de production avant revue du prototype, tests responsives et validation de ses chemins d'interaction.
