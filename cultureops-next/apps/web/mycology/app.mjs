import { createMycologyBrowserSession } from "./session.mjs";

// Supabase publishable keys are designed for browser use. Authorization is enforced
// by Supabase RLS/RPC; never place a service-role or secret key in this file.
const SUPABASE_URL = "https://axcouwiodqsauwnsiotn.supabase.co";
const SUPABASE_PUBLISHABLE_KEY = "sb_publishable_8H4XRh8V07Hlo0WwdfOXwg_2RXRX992";

const form = document.querySelector("#myco-auth-form");
const emailInput = document.querySelector("#myco-email");
const passwordInput = document.querySelector("#myco-password");
const message = document.querySelector("#myco-auth-message");
const identity = document.querySelector("#myco-auth-identity");
const account = document.querySelector("#myco-auth-account");
const logout = document.querySelector("#myco-auth-logout");

const session = createMycologyBrowserSession({
  projectUrl: SUPABASE_URL,
  publishableKey: SUPABASE_PUBLISHABLE_KEY,
});

function render(state) {
  message.textContent = state.message;
  message.dataset.state = state.status;
  const authenticated = state.status === "authenticated";
  form.hidden = authenticated;
  identity.hidden = !authenticated;
  account.textContent = authenticated
    ? `Connecté : ${state.email || "compte vérifié"} · organisation ${state.organizationId}`
    : "";
}

form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const email = emailInput.value;
  const password = passwordInput.value;
  passwordInput.value = "";
  form.querySelector("button[type=submit]").disabled = true;
  render({ status: "signing_in", message: "Connexion et vérification des droits…" });
  try {
    render(await session.signIn(email, password));
  } finally {
    form.querySelector("button[type=submit]").disabled = false;
  }
});

logout.addEventListener("click", async () => {
  render(await session.signOut());
});

// Keep the credential form inert if the module fails before event handlers are attached.
form.querySelector("fieldset").disabled = false;

window.addEventListener("pagehide", () => session.dispose(), { once: true });
render(session.getState());
