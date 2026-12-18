// The welcome page before sign-in (spec 6.5): which version it shows, and which form each of
// its buttons opens.

export type WelcomeChoice = 'join' | 'sign-in' | 'set-up';

/** A server with no accounts yet gets "Set up Salo"; otherwise the invited version. */
export function welcomeVariant(hasUsers: boolean): 'invited' | 'new-server' {
  return hasUsers ? 'invited' : 'new-server';
}

/** Join and Set up register; Sign in signs in, unless the server has no accounts to sign in to. */
export function authModeFor(choice: WelcomeChoice, hasUsers: boolean): 'login' | 'register' {
  return choice === 'sign-in' && hasUsers ? 'login' : 'register';
}
