import { useApp } from "../app/context";

/** Opens the folder picker, then scans the folder that was chosen. */
export function useAddFolder(): () => void {
  const { store } = useApp();
  return () =>
    void store.attempt(async () => {
      const root = await store.addFolder();
      if (root) await store.scan([root.id]);
    });
}
