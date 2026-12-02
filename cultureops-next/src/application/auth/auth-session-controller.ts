import type {
  AuthStateChange,
  AuthenticationPort,
  OrganizationBootstrapPort,
} from "../ports/authentication.ts";
import type {
  OrganizationBootstrapError,
  OrganizationMembershipContext,
} from "../../domain/auth/organization.ts";
import type { AuthUser } from "../../domain/auth/user.ts";
import { establishOrganizationContext } from "./establish-organization-context.ts";

export type AuthSessionControllerState =
  | { readonly status: "initializing" }
  | { readonly status: "signed_out" }
  | { readonly status: "establishing_context" }
  | {
      readonly status: "ready";
      readonly user: AuthUser;
      readonly membership: OrganizationMembershipContext;
    }
  | {
      readonly status: "error";
      readonly code:
        | "identity_verification_unavailable"
        | "organization_bootstrap_unavailable"
        | "organization_bootstrap_rejected";
      readonly detail?: OrganizationBootstrapError;
    };

/**
 * Coordinates the auth lifecycle without coupling it to React or the DOM.
 *
 * Every SIGNED_IN / INITIAL_SESSION starts a new revision. Sign-out, stop,
 * or a later sign-in invalidates all previous asynchronous work. Only the
 * latest revision may publish an organization context.
 */
export class AuthSessionController {
  private state: AuthSessionControllerState = { status: "initializing" };
  private readonly listeners = new Set<(state: AuthSessionControllerState) => void>();
  private unsubscribeAuth: (() => void) | null = null;
  private started = false;
  private revision = 0;
  private pendingUserId: string | null = null;
  private readonly authentication: AuthenticationPort;
  private readonly organizationBootstrap: OrganizationBootstrapPort;

  constructor(
    authentication: AuthenticationPort,
    organizationBootstrap: OrganizationBootstrapPort,
  ) {
    this.authentication = authentication;
    this.organizationBootstrap = organizationBootstrap;
  }

  getState(): AuthSessionControllerState {
    return this.state;
  }

  subscribe(listener: (state: AuthSessionControllerState) => void): () => void {
    this.listeners.add(listener);
    listener(this.state);

    return () => {
      this.listeners.delete(listener);
    };
  }

  start(): void {
    if (this.started) return;
    this.started = true;

    try {
      this.unsubscribeAuth = this.authentication.onAuthStateChange((change) => {
        this.receiveAuthStateChange(change);
      });
    } catch {
      this.started = false;
      this.publish({
        status: "error",
        code: "identity_verification_unavailable",
      });
    }
  }

  stop(): void {
    if (!this.started) return;

    this.started = false;
    this.revision += 1;
    this.pendingUserId = null;

    const unsubscribe = this.unsubscribeAuth;
    this.unsubscribeAuth = null;
    unsubscribe?.();

    this.publish({ status: "initializing" });
  }

  /**
   * This listener must remain synchronous and must not call Supabase APIs.
   * Supabase emits events while processing its own auth state changes. Network
   * work is deferred until after that callback has returned.
   */
  private receiveAuthStateChange(change: AuthStateChange): void {
    if (!this.started) return;

    if (change.status === "signed_out") {
      this.revision += 1;
      this.pendingUserId = null;
      this.publish({ status: "signed_out" });
      return;
    }

    // INITIAL_SESSION and SIGNED_IN establish the application context.
    // Token refresh and profile/password events do not create duplicate claims.
    if (change.event !== "INITIAL_SESSION" && change.event !== "SIGNED_IN") return;

    const eventUserId = change.session.user.id;
    if (
      (this.state.status === "establishing_context" && this.pendingUserId === eventUserId) ||
      (this.state.status === "ready" && this.state.user.id === eventUserId)
    ) {
      return;
    }

    this.pendingUserId = eventUserId;
    const operationRevision = ++this.revision;
    this.publish({ status: "establishing_context" });

    setTimeout(() => {
      void this.establishContext(operationRevision);
    }, 0);
  }

  private async establishContext(operationRevision: number): Promise<void> {
    const isCurrent = () => this.started && operationRevision === this.revision;
    if (!isCurrent()) return;

    const result = await establishOrganizationContext(
      this.authentication,
      this.organizationBootstrap,
      isCurrent,
    );

    if (!isCurrent()) return;
    if (!result.ok && result.reason === "operation_superseded") return;

    if (result.ok) {
      this.pendingUserId = null;
      this.publish({
        status: "ready",
        user: result.user,
        membership: result.membership,
      });
      return;
    }

    this.pendingUserId = null;

    if (result.reason === "authentication_required") {
      this.publish({ status: "signed_out" });
      return;
    }

    if (result.reason === "organization_bootstrap_rejected") {
      this.publish({
        status: "error",
        code: "organization_bootstrap_rejected",
        detail: result.error,
      });
      return;
    }

    if (result.reason === "operation_superseded") return;

    this.publish({
      status: "error",
      code: result.reason,
    });
  }

  private publish(nextState: AuthSessionControllerState): void {
    this.state = nextState;
    for (const listener of this.listeners) listener(nextState);
  }
}
