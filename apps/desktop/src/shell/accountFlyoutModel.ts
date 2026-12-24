import type { AccountView } from "../account/accountView";

export type AccountFlyoutAction = "account" | "tickets" | "settings" | "signIn" | "signOut";

/**
 * Signed in, whether or not the server is reachable. Not `canSignOut`: a match blocks signing out
 * while the account stays signed in, and the tickets must stay usable (and queue) through it.
 */
export function isSignedIn(account: Pick<AccountView, "state">): boolean {
  return account.state === "online" || account.state === "offline";
}

/** Only account actions backed by the current account port are offered. */
export function accountFlyoutItems(account: Pick<AccountView, "state" | "canSignIn" | "canSignOut">): readonly AccountFlyoutAction[] {
  // "My tickets" needs a signed-in account.
  const items: AccountFlyoutAction[] = isSignedIn(account) ? ["account", "tickets", "settings"] : ["account", "settings"];
  if (account.canSignIn) items.push("signIn");
  if (account.canSignOut) items.push("signOut");
  return items;
}
