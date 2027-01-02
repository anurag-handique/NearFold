import { useApp, useAppState } from "./context";

/** The app lock, when there is one. */
export function useLock(): (() => void) | undefined {
  const { store } = useApp();
  const { vault } = useAppState();
  if (!vault?.appLock) return undefined;
  return () =>
    void store.attempt(async () => {
      await store.core.lockApp();
      store.reload();
    });
}
