import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";
import { errorOf } from "../src/bridge/api";
import type { FileRow, ScanJob } from "../src/bridge/types";
import { filterQuery, NO_FILTERS } from "../src/features/files/filters";
import { Results } from "../src/features/files/Results";
import { ScanBar } from "../src/features/files/ScanBar";
import { formatSize, reasonText, shortenPath } from "../src/shared/format";

const nothing = () => {};

const job: ScanJob = {
  id: 1,
  rootId: 1,
  state: "running",
  filesSeen: 1,
  bytesSeen: 0,
  errors: 0,
  startedMs: 0,
  finishedMs: null,
  currentFolder: "",
};

function bar(change: Partial<ScanJob>) {
  return renderToStaticMarkup(
    <ScanBar
      job={{ ...job, ...change }}
      roots={[]}
      onPause={nothing}
      onResume={nothing}
      onCancel={nothing}
      onShowSkipped={nothing}
    />,
  );
}

test("filters combine, and no filter sends nothing", () => {
  expect(filterQuery(NO_FILTERS, 0)).toEqual({});
  const query = filterQuery({ type: "archives", size: "medium", date: "week", rootId: 3 }, 1e12);
  expect(query).toMatchObject({ rootId: 3, minSize: 1_048_576, maxSize: 104_857_600 });
  expect(query.extensions).toContain("zip");
  expect(query.modifiedAfterMs).toBe(1e12 - 7 * 86_400_000);
  expect(query).not.toHaveProperty("label");
});

test("sizes and paths are easy to read", () => {
  expect([0, 1, 1023].map(formatSize)).toEqual(["0 bytes", "1 byte", "1,023 bytes"]);
  expect(formatSize(1536)).toBe("1.5 KB");
  expect(formatSize(1_048_576)).toBe("1.0 MB");
  const path = "C:\\Users\\someone\\Documents\\Work\\Invoices";
  expect(shortenPath(path, 20)).toHaveLength(20);
  expect(shortenPath(path, 20)).toMatch(/^C:\\Use…/);
  expect(shortenPath(path, 20)).toMatch(/Invoices$/);
  expect(shortenPath("C:\\", 20)).toBe("C:\\");
});

test("a scan offers only what can be done now", () => {
  expect(bar({})).toMatch(/Scanning.*1 file checked.*Pause.*Cancel scan/s);
  expect(bar({ state: "paused" })).toMatch(/Paused.*Resume.*Cancel scan/s);
  const done = bar({ state: "completed", errors: 2 });
  expect(done).toContain("2 items skipped");
  expect(done).not.toMatch(/Pause|Resume|Cancel/);
});

test("a hostile file name is shown as text", () => {
  const row: FileRow = {
    id: 1,
    name: "<img src=x onerror=alert(1)>.txt",
    displayFolder: "C:\\",
    extension: "txt",
    size: 1,
    modifiedMs: null,
    missing: true,
    cloudOnly: false,
  };
  const sorting = { sort: "name", descending: false } as const;
  const html = renderToStaticMarkup(<Results rows={[row]} sorting={sorting} onSort={nothing} />);
  expect(html).toContain("&lt;img src=x");
  expect(html).not.toContain("<img");
  expect(html).toContain("Not connected");
  // The last folder stays whole, and a drive on its own is shown too.
  expect(html).toContain("<span></span><span>C:\\</span>");
});

test("every problem becomes a plain sentence", () => {
  expect(errorOf({ code: "NOT_FOUND", message: "Gone." }).message).toBe("Gone.");
  expect(errorOf(new TypeError("x is undefined")).message).not.toContain("undefined");
  expect(reasonText("something new")).toBe("It could not be read");
});
