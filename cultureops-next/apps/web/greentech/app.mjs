import { createClient } from "https://esm.sh/@supabase/supabase-js@2.57.4";
import { createGreenTechAuth } from "./auth.mjs";

const SUPABASE_URL = "https://axcouwiodqsauwnsiotn.supabase.co";
const SUPABASE_PUBLISHABLE_KEY = "sb_publishable_8H4XRh8V07Hlo0WwdfOXwg_2RXRX992";

const message = document.querySelector("#auth-message");
const form = document.querySelector("#auth-form");
const identity = document.querySelector("#auth-identity");
const account = document.querySelector("#auth-account");
const logout = document.querySelector("#auth-logout");
const submit = form?.querySelector('button[type="submit"]');

function render(state) {
  if (!message || !form || !identity) return;
  message.textContent = state.message;
  message.dataset.state = state.status;
  form.hidden = state.status === "authenticated";
  identity.hidden = state.status !== "authenticated";
  account.textContent = state.status === "authenticated"
    ? `${state.email || "Compte vérifié"} · organisation autorisée`
    : "";
  const busy = ["initializing", "checking", "signing_in", "signing_out"].includes(state.status);
  if (submit) submit.disabled = busy;
  if (logout) logout.disabled = busy;
}

if (!window.crypto?.subtle || !form || !message || !window.fetch) {
  if (message) {
    message.textContent = "Ce navigateur ne permet pas d’établir une session sécurisée.";
    message.dataset.state = "error";
  }
} else {
  const client = createClient(SUPABASE_URL, SUPABASE_PUBLISHABLE_KEY, {
    auth: {
      persistSession: false,
      autoRefreshToken: true,
      detectSessionInUrl: false,
    },
  });
  const auth = createGreenTechAuth(client, render);

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const data = new FormData(form);
    await auth.signIn(String(data.get("email") || ""), String(data.get("password") || ""));
    if (auth.getState().status === "authenticated") form.reset();
  });

  logout?.addEventListener("click", async () => {
    await auth.signOut();
  });

  void auth.initialize().catch(() => {
    render({
      status: "error",
      message: "Le service d’identité est momentanément indisponible.",
    });
  });

  window.addEventListener("pagehide", () => {
    void auth.dispose();
  }, { once: true });
}
