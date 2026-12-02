# CultureOps Next

Nouvelle interface de CultureOps, développée indépendamment de `batch-tracker/`.

## Invariants

- L'application historique reste disponible et inchangée pendant la migration.
- Le projet Supabase existant reste la source de vérité : aucun second projet, schéma ou stockage métier parallèle.
- Le dossier `supabase/` reste réservé au backend (migrations, fonctions, configuration et tests SQL).
- Cette application est une sœur de `batch-tracker/` et de `supabase/`, pas un sous-dossier du backend.
- Aucune migration destructive ni écriture sur les données de production pendant les premières étapes.
- Les règles d'accès existantes (authentification, organisation active, RLS) sont conservées.

## Organisation cible

```text
cultureops-next/
├── docs/                 # décisions d'architecture et registre de migration
├── public/               # ressources statiques
└── src/
    ├── app/              # composition et démarrage
    ├── domain/           # modèles, invariants et règles métier pures
    ├── application/      # cas d'utilisation et ports
    ├── infrastructure/   # adaptateurs Supabase, stockage local et API
    ├── modules/          # mycology, green-tech, laboratory
    ├── components/       # composants d'interface partagés
    ├── visualizations/   # graphes et visualisations spécialisées
    └── test/             # tests unitaires et d'intégration
```

Les répertoires seront créés avec leur première implémentation, pas avec des fichiers vides.

## Documentation de référence

- [Architecture cible](docs/architecture.md)
- [Registre de récupération et migration](docs/migration-register.md)
- [Décision sur Rust](docs/rust-policy.md)

## État actuel

Le catalogue de cultures et la fiche détaillée sont raccordés en lecture seule au projet Supabase existant. L'accès passe par l'authentification Supabase et la fonction Edge `claim-ba-labs`, puis par des cas d'utilisation et adaptateurs qui filtrent l'organisation et laissent RLS appliquer les permissions. La fiche présente les informations du matériel, la filiation parent/enfants et l'historique issu des événements, observations et mesures. Aucune mutation de données métier n'est exposée.

## Premier écran exécutable

Le premier parcours autonome comprend le catalogue des cultures et l'ouverture d'une fiche détaillée. Il utilise l'adaptateur Supabase réel en lecture seule. L'écran de connexion et la récupération du contexte BA-LABS réutilisent l'authentification existante. Aucun secret de service n'est présent côté navigateur.

Pour l'ouvrir localement avec Node.js 20 ou supérieur :

```bash
cd cultureops-next
npm test
python -m http.server 4173
```

Puis ouvrir `http://localhost:4173`.

Le domaine, les cas d'utilisation et les adaptateurs sont séparés. Les tests utilisent le runner natif `node:test` ; le SDK Supabase est chargé dans sa version épinglée depuis jsDelivr. Le frontend reste indépendant de l'ancien `batch-tracker/`.
