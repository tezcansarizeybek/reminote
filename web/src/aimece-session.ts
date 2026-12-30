// Shares the Reminote Firebase account with the bundled AImece sidecar. The web view holds the
// Firebase refresh token; the desktop shell writes it to a file only AImece reads (see
// rust/desktop/src/aimece.rs and rust/aimece/src/cloud.rs). Nothing is sent to AImece on the web.
import { desktop } from './desktop';
import { auth } from './sync';

type SessionBridge = NonNullable<typeof desktop>['aimeceSession'];

let last = '';

/** Pushes the current account to the shell; signing out (or no account) removes the hand-off. */
export async function pushAimeceSession(): Promise<void> {
  const bridge: SessionBridge | undefined = desktop?.aimeceSession;
  if (!bridge) return;
  const user = auth.currentUser;
  if (!user) {
    last = '';
    await bridge(null).catch(() => {});
    return;
  }
  const apiKey = import.meta.env.VITE_FIREBASE_API_KEY as string | undefined;
  const projectId = import.meta.env.VITE_FIREBASE_PROJECT_ID as string | undefined;
  // The local emulator uses demo credentials AImece could not exchange against Google; never let
  // a development build overwrite a real AImece account.
  if (!user.refreshToken || !apiKey || !projectId || projectId.startsWith('demo-')) return;
  const session = {
    v: 1 as const,
    uid: user.uid,
    email: user.email,
    refreshToken: user.refreshToken,
    apiKey,
    projectId,
  };
  const signature = [session.uid, session.refreshToken, session.projectId].join('|');
  if (signature === last) return;
  last = signature;
  await bridge(session).catch((e) => {
    // Try again on the next tick rather than caching a failed hand-off.
    last = '';
    console.warn('AImece session hand-off failed', e);
  });
}

// The refresh token is long-lived, but keep the file present across long sessions and restarts.
if (typeof window !== 'undefined') {
  window.setInterval(() => void pushAimeceSession(), 20 * 60 * 1000);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') void pushAimeceSession();
  });
}
