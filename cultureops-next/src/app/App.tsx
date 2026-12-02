import "./app.css";

export function App() {
  return (
    <main className="foundation-screen">
      <div className="foundation-screen__eyebrow">BA LABS / CULTURE OPS</div>
      <section className="foundation-screen__content" aria-labelledby="app-title">
        <p className="foundation-screen__status">Nouveau socle applicatif</p>
        <h1 id="app-title">CultureOps Next</h1>
        <p className="foundation-screen__description">
          L'application indépendante est initialisée. Les fonctions métier et les données
          seront raccordées après la cartographie et la validation de leurs contrats.
        </p>
        <p className="foundation-screen__notice">
          Cette version de chantier n'accède pas encore aux données de production.
        </p>
      </section>
      <footer className="foundation-screen__footer">
        <span>Construction parallèle</span>
        <span>Supabase partagé · connexion non activée</span>
      </footer>
    </main>
  );
}
