import { useEffect, useState, type FormEvent } from "react";
import type { AuthSessionControllerState } from "../application/auth/auth-session-controller.ts";
import type { CultureOpsRuntime } from "./bootstrap/create-runtime.ts";
import type { PublicSupabaseConfig } from "../core/supabase-config.ts";
import type { CultureCatalogController, CultureCatalogControllerState } from "../application/cultures/culture-catalog-controller.ts";
import "./app.css";

interface AppProps {
  readonly runtime: CultureOpsRuntime;
}

type AuthMode = "sign_in" | "sign_up";

function configurationMessage(config: Exclude<PublicSupabaseConfig, { status: "ready" }>): string {
  switch (config.status) {
    case "missing":
      return "Ajoutez VITE_SUPABASE_URL et VITE_SUPABASE_PUBLISHABLE_KEY dans l'environnement de build.";
    case "incomplete":
      return `Configuration incomplète : renseignez ${config.missing.join(" et ")}.`;
    case "invalid":
      switch (config.reason) {
        case "invalid_url":
          return "L'URL du projet Supabase n'est pas valide.";
        case "insecure_remote_url":
          return "Une URL distante doit utiliser HTTPS.";
        case "url_path_not_allowed":
          return "L'URL Supabase doit être une origine sans chemin, identifiants ni paramètres.";
        case "privileged_key_not_allowed":
          return "Une clé secrète ou privilégiée a été détectée. Une clé publishable est requise côté navigateur.";
        case "invalid_public_key":
          return "La clé fournie n'est pas une clé publishable ou anon reconnue.";
      }
  }
}

function stateMessage(state: AuthSessionControllerState): string {
  switch (state.status) {
    case "initializing":
      return "Initialisation de la session…";
    case "signed_out":
      return "Connectez-vous pour accéder à votre espace de travail.";
    case "establishing_context":
      return "Identité vérifiée. Vérification de l'accès à l'organisation BA Labs…";
    case "ready":
      return "Votre session et votre appartenance à BA Labs sont établies.";
    case "error":
      switch (state.code) {
        case "identity_verification_unavailable":
          return "La session n'a pas pu être vérifiée. Vérifiez la connexion puis réessayez.";
        case "organization_bootstrap_unavailable":
          return "Le service d'accès à l'organisation est indisponible. Aucune donnée de travail n'a été chargée.";
        case "organization_bootstrap_rejected":
          return state.detail === "bootstrap_rejected"
            ? "La session est valide, mais le service actuel n'a pas accordé l'accès à BA Labs. Le mécanisme de rattachement actuel est limité ; une procédure d'invitation devra être définie."
            : "Le service d'accès à l'organisation a renvoyé une réponse invalide. L'accès reste fermé.";
      }
  }
}

function AuthForm({
  authentication,
}: {
  authentication: Extract<CultureOpsRuntime, { status: "ready" }>["authentication"];
}) {
  const [mode, setMode] = useState<AuthMode>("sign_in");
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState("");

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;

    const formData = new FormData(event.currentTarget);
    const email = String(formData.get("email") ?? "").trim();
    const password = String(formData.get("password") ?? "");

    setBusy(true);
    setFeedback("");

    try {
      const result = mode === "sign_in"
        ? await authentication.signInWithPassword({ email, password })
        : await authentication.signUp({ email, password });

      if (!result.ok) {
        setFeedback(result.error.message);
      } else if (mode === "sign_up" && !result.hasActiveSession) {
        setFeedback("Compte créé. Confirmez votre adresse e-mail, puis revenez vous connecter.");
      } else {
        setFeedback("Authentification acceptée. Vérification de votre session…");
      }
    } catch {
      setFeedback("L'authentification est temporairement indisponible. Réessayez.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="auth-panel" aria-labelledby="auth-title">
      <div className="auth-panel__eyebrow">ACCÈS SÉCURISÉ</div>
      <h1 id="auth-title">{mode === "sign_in" ? "Ouvrir une session" : "Créer un compte"}</h1>
      <p className="auth-panel__description">
        Votre identité est vérifiée par Supabase Auth. L'accès aux données dépend ensuite
        de votre appartenance à l'organisation et des règles serveur.
      </p>
      <form className="auth-form" onSubmit={handleSubmit}>
        <label>
          Adresse e-mail
          <input name="email" type="email" autoComplete="email" required maxLength={254} />
        </label>
        <label>
          Mot de passe
          <input
            name="password"
            type="password"
            autoComplete={mode === "sign_in" ? "current-password" : "new-password"}
            required
            minLength={6}
            maxLength={128}
          />
        </label>
        <button className="primary-action" type="submit" disabled={busy}>
          {busy ? "Vérification…" : mode === "sign_in" ? "Se connecter" : "Créer mon compte"}
        </button>
      </form>
      <p className="auth-feedback" role="status" aria-live="polite">{feedback}</p>
      <div className="auth-switch">
        {mode === "sign_in" ? "Pas encore de compte ?" : "Vous avez déjà un compte ?"}
        <button
          type="button"
          className="text-action"
          onClick={() => {
            setMode(mode === "sign_in" ? "sign_up" : "sign_in");
            setFeedback("");
          }}
          disabled={busy}
        >
          {mode === "sign_in" ? "Créer un compte" : "Se connecter"}
        </button>
      </div>
      <p className="auth-panel__note">
        La création de compte ne confère pas automatiquement un accès à BA Labs.
        Le rattachement organisationnel est contrôlé séparément côté serveur.
      </p>
    </section>
  );
}

function CultureCatalogPanel({
  controller,
  membership,
}: {
  controller: CultureCatalogController;
  membership: Extract<AuthSessionControllerState, { status: "ready" }>["membership"];
}) {
  const [catalogState, setCatalogState] = useState<CultureCatalogControllerState>(
    controller.getState(),
  );
  const [pageNumber, setPageNumber] = useState(1);
  const pageSize = 20;
  const stateMatchesOrganization =
    catalogState.status === "idle" ||
    catalogState.organizationId === membership.organization.id;

  useEffect(() => {
    const unsubscribe = controller.subscribe(setCatalogState);
    void controller.load(membership, pageNumber, pageSize);
    return () => {
      unsubscribe();
      controller.clear();
    };
  }, [controller, membership, pageNumber]);

  function retry() {
    void controller.load(membership, pageNumber, pageSize);
  }

  return (
    <section className="culture-catalog" aria-labelledby="culture-catalog-title">
      <div className="culture-catalog__heading">
        <div>
          <div className="culture-catalog__eyebrow">DONNÉES DE L’ORGANISATION</div>
          <h2 id="culture-catalog-title">Cultures</h2>
        </div>
        {stateMatchesOrganization && catalogState.status === "ready" ? (
          <span className="culture-catalog__count">
            {catalogState.page.items.length}{catalogState.page.hasNextPage ? "+" : ""} dossiers
          </span>
        ) : null}
      </div>

      {!stateMatchesOrganization || catalogState.status === "loading" ? (
        <p className="culture-catalog__message" role="status">Chargement du catalogue…</p>
      ) : stateMatchesOrganization && catalogState.status === "error" ? (
        <div className="culture-catalog__message" role="alert">
          <p>
            {catalogState.error === "invalid_organization_context"
              ? "Le contexte de l’organisation n’est pas valide. Aucun dossier n’a été chargé."
              : catalogState.error === "invalid_pagination"
                ? "La demande de pagination est invalide."
                : "Le catalogue est momentanément indisponible. Aucune donnée partielle n’est affichée."}
          </p>
          <button className="secondary-action" type="button" onClick={retry}>
            Réessayer
          </button>
        </div>
      ) : stateMatchesOrganization && catalogState.status === "ready" ? (
        <>
          {catalogState.page.items.length === 0 ? (
            <p className="culture-catalog__message">Aucune culture enregistrée dans cet espace.</p>
          ) : (
            <ul className="culture-catalog__list">
              {catalogState.page.items.map((culture) => (
                <li className="culture-catalog__item" key={culture.id}>
                  <div className="culture-catalog__item-main">
                    <strong>{culture.code}</strong>
                    <span>{culture.cultureType.replaceAll("_", " ")}</span>
                  </div>
                  <div className="culture-catalog__item-meta">
                    <span>
                      {culture.startedAt
                        ? new Intl.DateTimeFormat("fr-FR", { dateStyle: "medium" }).format(new Date(culture.startedAt))
                        : "Date de démarrage non renseignée"}
                    </span>
                    <span>Créée le {new Intl.DateTimeFormat("fr-FR", { dateStyle: "medium" }).format(new Date(culture.createdAt))}</span>
                  </div>
                </li>
              ))}
            </ul>
          )}
          <div className="culture-catalog__pagination">
            <button
              className="secondary-action"
              type="button"
              onClick={() => setPageNumber((current) => Math.max(1, current - 1))}
              disabled={pageNumber <= 1}
            >
              Précédent
            </button>
            <span>Page {catalogState.page.page}</span>
            <button
              className="secondary-action"
              type="button"
              onClick={() => setPageNumber((current) => current + 1)}
              disabled={!catalogState.page.hasNextPage}
            >
              Suivant
            </button>
          </div>
        </>
      ) : (
        <p className="culture-catalog__message">Initialisation du catalogue…</p>
      )}
    </section>
  );
}

function ReadyWorkspace({
  state,
  onSignOut,
  cultureCatalog,
}: {
  state: Extract<AuthSessionControllerState, { status: "ready" }>;
  onSignOut: () => Promise<void>;
  cultureCatalog: CultureCatalogController;
}) {
  const [busy, setBusy] = useState(false);
  const [feedback, setFeedback] = useState("");

  async function handleSignOut() {
    if (busy) return;
    setBusy(true);
    setFeedback("");
    try {
      await onSignOut();
    } catch {
      setFeedback("La déconnexion n'a pas pu être confirmée. La session peut être encore active.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="workspace-gate" aria-labelledby="workspace-title">
      <div className="workspace-gate__eyebrow">ESPACE AUTHENTIFIÉ · {state.membership.organization.code}</div>
      <h1 id="workspace-title">Contexte établi.</h1>
      <p className="workspace-gate__description">
        L'identité et l'appartenance à l'organisation ont été confirmées.
        Le catalogue des cultures est maintenant lu depuis Supabase, dans le périmètre
        autorisé par les politiques RLS de cette organisation.
      </p>
      <dl className="workspace-facts">
        <div><dt>Organisation</dt><dd>{state.membership.organization.name}</dd></div>
        <div><dt>Rôle</dt><dd>{state.membership.role}</dd></div>
        <div><dt>Compte</dt><dd>{state.user.email ?? state.user.id}</dd></div>
      </dl>
      <CultureCatalogPanel controller={cultureCatalog} membership={state.membership} />
      <div className="workspace-gate__actions">
        <span className="workspace-gate__notice">Lecture seule · accès contrôlé par RLS</span>
        <button type="button" className="secondary-action" onClick={handleSignOut} disabled={busy}>
          {busy ? "Déconnexion…" : "Se déconnecter"}
        </button>
      </div>
      <p className="auth-feedback" role="status" aria-live="polite">{feedback}</p>
    </section>
  );
}

function ConnectedApplication({
  runtime,
}: {
  runtime: Extract<CultureOpsRuntime, { status: "ready" }>;
}) {
  const [state, setState] = useState(runtime.sessionController.getState());
  const [sessionActionBusy, setSessionActionBusy] = useState(false);
  const [sessionActionFeedback, setSessionActionFeedback] = useState("");

  async function handleSessionSignOut() {
    if (sessionActionBusy) return;
    setSessionActionBusy(true);
    setSessionActionFeedback("");
    try {
      await runtime.authentication.signOut();
    } catch {
      setSessionActionFeedback("La déconnexion n'a pas pu être confirmée. Réessayez.");
    } finally {
      setSessionActionBusy(false);
    }
  }

  useEffect(() => {
    const unsubscribe = runtime.sessionController.subscribe(setState);
    runtime.sessionController.start();
    return () => {
      unsubscribe();
      runtime.sessionController.stop();
    };
  }, [runtime.sessionController]);

  return (
    <main className="cultureops-shell">
      <header className="shell-header">
        <a className="shell-brand" href="#home" aria-label="CultureOps, accueil">
          <span className="shell-brand__mark" aria-hidden="true">Y</span>
          <span><strong>CULTURE OPS</strong><small>BA LABS · BIOLOGICAL WORKSPACE</small></span>
        </a>
        <span className="shell-header__environment">CONSTRUCTION PARALLÈLE</span>
      </header>
      <div className="shell-content">
        {state.status === "ready" ? (
          <ReadyWorkspace
            state={state}
            onSignOut={() => runtime.authentication.signOut()}
            cultureCatalog={runtime.cultureCatalog}
          />
        ) : state.status === "signed_out" ? (
          <AuthForm authentication={runtime.authentication} />
        ) : (
          <section className="session-panel" role="status" aria-live="polite">
            <div className="session-panel__symbol" aria-hidden="true">◎</div>
            <h1>{state.status === "error" ? "Accès non établi" : "Vérification en cours"}</h1>
            <p>{stateMessage(state)}</p>
            {state.status === "error" ? (
              <div className="session-panel__actions">
                <button
                  className="secondary-action"
                  type="button"
                  onClick={() => void handleSessionSignOut()}
                  disabled={sessionActionBusy}
                >
                  {sessionActionBusy ? "Déconnexion…" : "Se déconnecter"}
                </button>
                <button
                  className="secondary-action"
                  type="button"
                  onClick={() => window.location.reload()}
                  disabled={sessionActionBusy}
                >
                  Réessayer
                </button>
                <p className="auth-feedback" role="status" aria-live="polite">{sessionActionFeedback}</p>
              </div>
            ) : null}
          </section>
        )}
      </div>
      <footer className="shell-footer">
        <span>SUPABASE · SOURCE DE VÉRITÉ UNIQUE</span>
        <span>INTERFACE DE CHANTIER · NON BASCULÉE</span>
      </footer>
    </main>
  );
}

function ConfigurationScreen({
  configuration,
}: {
  configuration: Exclude<PublicSupabaseConfig, { status: "ready" }>;
}) {
  return (
    <main className="cultureops-shell">
      <header className="shell-header">
        <div className="shell-brand">
          <span className="shell-brand__mark" aria-hidden="true">Y</span>
          <span><strong>CULTURE OPS</strong><small>BA LABS · BIOLOGICAL WORKSPACE</small></span>
        </div>
        <span className="shell-header__environment">CONFIGURATION REQUISE</span>
      </header>
      <div className="shell-content">
        <section className="session-panel" role="alert">
          <div className="session-panel__symbol" aria-hidden="true">!</div>
          <h1>Connexion non configurée</h1>
          <p>{configurationMessage(configuration)}</p>
          <p className="configuration-note">
            N'ajoutez jamais de clé <code>service_role</code> ou <code>sb_secret_*</code> à
            l'application navigateur. Utilisez uniquement une clé publishable.
          </p>
        </section>
      </div>
      <footer className="shell-footer">
        <span>CONFIGURATION LOCALE</span>
        <span>AUCUN ACCÈS AUX DONNÉES</span>
      </footer>
    </main>
  );
}

export function App({ runtime }: AppProps) {
  if (runtime.status === "configuration_required") {
    return <ConfigurationScreen configuration={runtime.configuration} />;
  }

  return <ConnectedApplication runtime={runtime} />;
}
