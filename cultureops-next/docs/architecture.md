# Architecture cible — CultureOps Next

Statut : proposition de travail à implémenter par tranches testées.

## 1. Vue en couches

```text
Interface (modules ES natifs — première tranche)
    ↓
Modules de présentation (Mycology / GreenTech / Laboratory)
    ↓
Cas d'utilisation (application)
    ↓
Ports / contrats métier
    ↓
Adaptateurs (Supabase, import/export, stockage local)
    ↓
Projet Supabase existant (Auth, PostgreSQL, RLS, RPC, Edge Functions)
```

Le domaine ne dépend ni du DOM, ni du framework de présentation, ni de Supabase. Les modules d'interface ne construisent pas leurs propres requêtes SQL/PostgREST. Les adaptateurs traduisent les réponses externes en modèles internes.

## 2. Règles de dépendance

1. `domain` ne dépend d'aucune couche externe.
2. `application` dépend du domaine et de ports définis localement.
3. `infrastructure` implémente les ports et dépend des SDK externes.
4. `modules` et `components` consomment les cas d'utilisation, jamais directement les tables.
5. Les visualisations reçoivent des données explicites et des callbacks ; elles ne lisent jamais le DOM pour reconstruire leur modèle.
6. Chaque module sectoriel peut évoluer sans importer les détails internes des deux autres.
7. Les erreurs sont normalisées à la frontière infrastructure/application et présentées avec un contexte utile à l'utilisateur.

## 3. Frontières métier initiales

- Identité : session, utilisateur, organisation active, appartenance et capacités.
- Cultures : catalogue, fiche, statut, souche et traçabilité.
- Production : lots, étapes, unités expérimentales, contrôles qualité.
- Observations : observations, mesures, variables, unités et historique.
- Protocoles : protocoles, versions et exécutions.
- Import/export : contrats BAL-JSON, validation, aperçu, confirmation et journalisation.
- Visualisations : lignée biologique, chronologie, environnement et analyses.

Ces frontières ne préjugent pas de nouvelles tables. Elles organisent l'accès aux données déjà présentes.

## 4. Stratégie de données

- Supabase reste l'autorité pour les données partagées, les comptes, les organisations et les permissions.
- Le cache local peut améliorer la réactivité, mais ne devient jamais une source de vérité concurrente.
- Toute donnée locale doit avoir une politique de durée de vie, de synchronisation et de résolution de conflit documentée.
- Les premières connexions seront en lecture seule.
- Les tests d'écriture utiliseront des enregistrements et une organisation de test dédiés.
- Toute mutation passe par un cas d'utilisation explicite, avec validation, gestion des erreurs et invalidation du cache.

## 5. Authentification et sécurité

- Réutiliser l'authentification et les politiques RLS existantes.
- Ne jamais faire confiance à l'organisation active transmise par l'interface : le backend reste responsable de l'autorisation.
- Aucun secret de service Supabase dans le navigateur.
- Les tests doivent couvrir utilisateur déconnecté, membre autorisé, membre d'une autre organisation et absence de permission.
- Les migrations de schéma ne sont pas incluses dans la première phase de migration frontend.

## 6. Qualité et réparabilité

- La première tranche utilise des modules ES natifs sans framework d'interface, afin de limiter les dépendances avant validation du découpage métier. Les contrats restent explicites et testés. Une décision séparée évaluera si TypeScript strict et un framework UI apportent un bénéfice suffisant au-delà du catalogue.
- Avant l'élargissement fonctionnel, une décision documentée tranchera l'adoption de TypeScript strict pour renforcer les contrats statiques, avec lockfile et CI reproductibles.
- Fonctions métier pures et petites, testées sans réseau.
- Tests d'intégration ciblés aux frontières Supabase.
- Contrats d'API et types partagés documentés.
- Pas de dépendance ajoutée sans justification, coût de maintenance et alternative évalués.
- Les visualisations complexes sont isolées et remplaçables.
- Chaque module possède une responsabilité, des entrées/sorties explicites et des tests.

## 7. Ordre d'implémentation

1. Socle de build, tests, configuration et conventions.
2. Modèles de session/organisation et adaptateur Supabase en lecture seule.
3. Catalogue des cultures (premier vertical slice complet).
4. Fiche culture et historique.
5. Lots et étapes.
6. Observations et mesures.
7. Protocoles et import BAL-JSON.
8. Visualisations, analyses, synchronisation Notion et autres fonctions.

Un vertical slice n'est terminé que lorsque l'interface, le cas d'utilisation, l'adaptateur, les états loading/empty/error et les tests correspondants fonctionnent ensemble.
