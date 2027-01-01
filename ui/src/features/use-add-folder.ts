import { useApp } from "../app/context";

/** Opens the folder picker, then scans the folders that were chosen. */
export function useAddFolder(): () => void {
  const { store } = useApp();
  return () =>
    void store.attempt(async () => {
      const { added, problem } = await store.addFolders();
      if (problem) store.notify("error", problem);
      await store.scan(added.map(({ id }) => id));
    });
}
