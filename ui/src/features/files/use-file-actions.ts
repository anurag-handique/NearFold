import { toAppError } from "../../bridge/core";
import type { FileRow } from "../../bridge/types";
import { useApp } from "../../app/context";
import { joinPath } from "../../shared/paths";

export function useFileActions() {
  const { store } = useApp();
  const reveal = (file: FileRow) => store.attempt(() => store.core.revealFile(file.id));
  return {
    reveal,
    /** The core decides what may be opened. Programs, scripts and unclear types are shown in their folder instead. */
    open: (file: FileRow) =>
      store.attempt(async () => {
        try {
          await store.core.openFile(file.id);
        } catch (problem) {
          if (toAppError(problem).code !== "NOT_OPENABLE") throw problem;
          await store.core.revealFile(file.id);
          store.notify("info", "This type of file is shown in its folder, not opened.");
        }
      }),
    copyPath: (file: FileRow) =>
      navigator.clipboard.writeText(joinPath(file.displayFolder, file.name)).then(
        () => store.notify("info", "Path copied."),
        () => store.notify("error", "The path could not be copied."),
      ),
  };
}
