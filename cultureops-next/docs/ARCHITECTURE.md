# Architecture cible — CultureOps Next

Statut : architecture initiale, à compléter à partir de l'inventaire et des contrats vérifiés.  
Principe : remplacer l'interface, pas le moteur métier ni la base de données.

## 1. Vue d'ensemble

```text
Navigateur
└── CultureOps Next (React / TypeScript)
    ├── Présentation
    │   ├── Navigation et contexte actif
    │   ├── Composants partagés
    │   └── Vues de données / visualisations
    │
    ├── Modules fonctionnels
    │   ├── Mycology
    │   ├── GreenTech
    │   └── Laboratory
    │
    ├── Couche application
    │   ├── Cas d'utilisation
    │   ├── Orchestration et validation d'entrée
    │   └── Ports / interfaces de dépôts
    │
    ├── Domaine
    │   ├── Modèles et invariants
    │   ├── Types métier
    │   └── Calculs purs
    │
    └── Infrastructure
        ├── Adaptateur Supabase
        ├── Edge Functions / RPC
        └── Adaptateurs import/export

Supabase existant
├── Auth
├── PostgreSQL et RLS
├── RPC
└── Edge Functions existantes
```

Les modules ne possèdent pas leur propre client Supabase. Les composants React ne font pas de requêtes directes. Les services applicatifs reçoivent des ports ; l'infrastructure fournit les adaptateurs concrets.

## 2. Responsabilités des couches

### Présentation

Responsable du rendu, de l'accessibilité et des interactions. Elle reçoit un état explicite et déclenche des commandes applicatives. Elle ne décide pas si une opération métier est autorisée.

### Modules

Chaque secteur compose les capacités pertinentes et son vocabulaire. Les règles communes (cultures, lots, observations, mesures, protocoles) vivent dans des capacités partagées ; les secteurs ne copient pas les mêmes fonctions.

### Application

Orchestre les cas d'utilisation : lister les cultures, ouvrir une fiche, enregistrer une observation, ajouter une mesure, créer un lot, importer un enregistrement BAL-JSON. Elle gère les limites de transaction, le contexte et les résultats applicatifs. Elle est testable sans navigateur ni Supabase réel.

### Domaine

Contient les règles pures et invariants métier réellement établis. Ne contient ni DOM, ni React, ni Supabase, ni accès réseau. Une règle non comprise ne sera pas devinée : elle reste dans le registre d'audit jusqu'à preuve.

### Infrastructure

Implémente les ports applicatifs au moyen de Supabase JS, RPC et Edge Functions. Elle normalise les erreurs techniques vers des erreurs applicatives typées. Les autorisations finales restent côté serveur.

## 3. Contrat de dépendances

- Présentation → Application : autorisé.
- Application → Domaine : autorisé.
- Application → ports abstraits : autorisé.
- Infrastructure → ports + client Supabase : autorisé.
- Domaine → autre couche : interdit.
- Présentation → Supabase direct : interdit.
- Présentation → tables/SQL/RPC directs : interdit ; elle utilise les cas d'utilisation.
- Un module métier → DOM de l'ancien `tracker.js` : interdit.
- Une nouvelle fonction métier → copie de logique existante sans caractérisation : interdit.

## 4. Structure cible

```text
src/
  app/
    bootstrap/
    navigation/
    providers/
  modules/
    mycology/
    greentech/
    laboratory/
  capabilities/
    cultures/
    batches/
    observations/
    measurements/
    protocols/
    experiments/
    imports/
  domain/
    shared/
  application/
    ports/
    use-cases/
  infrastructure/
    supabase/
    adapters/
  components/
    primitives/
    feedback/
    records/
  visualizations/
    lineage/
    timeline/
    process/
  core/
    config/
    errors/
    logging/
```

Cette structure est une cible, pas une obligation de créer immédiatement des dizaines de dossiers. Un répertoire n'est ajouté que lorsqu'une capacité réelle y est implémentée.

## 5. Modèle de flux applicatif

Exemple conceptuel : enregistrer une observation.

1. Le composant collecte l'entrée et la transmet au cas d'utilisation.
2. Le cas d'utilisation vérifie le contexte et les invariants connus.
3. Le port `ObservationRepository` est appelé.
4. L'adaptateur Supabase réalise l'opération autorisée par les politiques du serveur.
5. L'erreur est normalisée et propagée sans masquer la cause.
6. Le composant affiche succès ou erreur et rafraîchit les données concernées.

L'exemple ne préjuge pas du schéma final de la table : le contrat sera déduit du schéma réel et des fonctions actuellement utilisées.

## 6. Tenancy et sécurité

- Contexte d'organisation explicite, vérifié au début et à la fin des opérations sensibles lorsque le changement de contexte peut produire une course.
- Ne jamais considérer une organisation, un rôle ou un identifiant transmis par le navigateur comme une preuve d'autorisation.
- RLS, RPC et Edge Functions restent les autorités d'accès.
- Les clés service-role/secret ne sont jamais compilées dans l'application.
- Les opérations d'écriture sont testées contre des comptes et données dédiés.
- Les erreurs affichées à l'utilisateur ne révèlent ni SQL, ni clés, ni données d'autres organisations.
- Les écritures ambiguës (notamment import) exigent un état idempotent et une procédure de reprise vérifiée.



### Cycle de session et événements Auth

Le listener `onAuthStateChange` est un callback synchrone et court. Il ne lance aucune requête Auth, Edge Function ou lecture de données directement pendant le callback. Les événements de connexion sont mis en file via un déclenchement différé après le retour du callback.

Le contrôleur conserve une révision d'opération :
- `SIGNED_OUT` invalide immédiatement les opérations en cours ;
- une nouvelle session ou un nouvel utilisateur invalide les résultats précédents ;
- le même événement `SIGNED_IN` pour un utilisateur déjà en cours de vérification ou déjà prêt est dédupliqué ;
- seules les réponses de la révision courante peuvent publier un contexte organisationnel.

Cette protection est complétée par le contrôle de révision juste avant l'appel `claim-ba-labs`. Cela évite qu'une déconnexion reçue pendant la vérification réseau de l'identité ne déclenche ensuite un appel de rattachement devenu obsolète.

## 7. État, cache et résilience

La stratégie de cache sera décidée après inventaire des données et des usages. Au minimum :

- distinguer état serveur, état local d'interface et brouillons non enregistrés ;
- invalider les listes/fiches après mutation selon une politique explicite ;
- annuler les requêtes obsolètes au changement de culture ou d'organisation ;
- ne jamais afficher un état de succès avant confirmation serveur ;
- prévoir chargement, vide, erreur, déconnexion et reprise réseau ;
- éviter de dupliquer tout l'historique utilisateur dans Notion : Notion reste une destination de documentation/synchronisation ciblée, pas le stockage transactionnel primaire.

## 8. Déploiement

- Le frontend est un build statique.
- Le projet reste dans le dépôt monorepo, dans `cultureops-next/`, au même niveau que `supabase/`.
- Le build sort dans `dist/` et utilise le base path `/BA-lab/cultureops-next/`.
- Le workflow final devra publier le nouvel artefact sous le chemin de l'application sans remplacer le site public BA Labs.
- Aucun changement de configuration Pages n'est effectué tant que le déploiement combiné n'est pas conçu et testé.

## 9. Architecture Rust / WebAssembly

Rust n'est pas une couche obligatoire de l'application. Il sera introduit uniquement pour un noyau de calcul bien isolé et mesuré comme coûteux en TypeScript. Voir [RUST-DECISION.md](./RUST-DECISION.md).
