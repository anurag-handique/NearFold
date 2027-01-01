import { expect, test } from "vitest";
import type { Root, ScanJob } from "../src/bridge/types";
import { folderStatus } from "../src/features/scan-text";

test("a drive that is away is not called waiting while its scan waits its turn", () => {
  const root = { id: 1, status: "unavailable", lastScanMs: 1 } as Root;
  const job = { rootId: 1, kind: "scan", state: "queued" } as ScanJob;
  expect(folderStatus(root, [job]).text).toBe("Unavailable");
  expect(folderStatus({ ...root, status: "ready" }, [job]).text).toBe("Waiting");
});
