import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
import { SampleCore, allSettings } from "./sample-core";

const FOLDER = "D:\\Documents";

// The core gives a new folder the next number after the highest one there is, so a removed folder's number comes back.
test("a folder added again after it was removed does not bring the question back", async () => {
  const core = new SampleCore({ folders: [FOLDER], settings: allSettings({ "scan.onOpen": "off" }) });
  const id = core.roots[0]?.id ?? 0;
  const user = userEvent.setup();
  render(<App store={new Store(core)} />);
  await user.click(await screen.findByRole("button", { name: "Remove folder" }));
  await user.click(await screen.findByRole("menuitem", { name: FOLDER }));
  const question = within(await screen.findByRole("dialog"));
  await user.click(question.getByRole("button", { name: "Remove folder" }));
  await screen.findByRole("heading", { name: "Choose the folders to search" });

  core.picks.push(FOLDER);
  const add = core.addRoots;
  core.addRoots = async () => {
    const result = await add();
    core.roots = core.roots.map((root) => ({ ...root, id }));
    return result;
  };
  await user.click(screen.getByRole("button", { name: /Add folders|Choose folders/ }));
  await screen.findByRole("heading", { level: 1, name: "Overview" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
});
