import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test, vi } from "vitest";
import { App } from "../src/app/App";
import { Store } from "../src/app/store";
import { SampleCore, allSettings } from "./sample-core";

const sample = () => new SampleCore({ folders: ["D:\\Documents"], settings: allSettings({ "scan.onOpen": "off" }) });

// The menus are in the title bar, which only the app's own window has.
test("Developer mode opens the pages that cannot be opened again, and Escape goes back", async () => {
  const core = sample();
  const unlock = vi.spyOn(core, "unlockApp");
  const slot = document.body.appendChild(document.createElement("div"));
  slot.id = "title-bar-slot";
  const user = userEvent.setup();
  render(<App store={new Store(core)} />);
  const open = async (page: string) => {
    await user.click(await screen.findByRole("button", { name: "Actions" }));
    await user.click(screen.getByRole("menuitem", { name: "Developer mode" }));
    await user.click(screen.getByRole("menuitem", { name: page }));
    expect(screen.queryByRole("menu")).toBeNull();
  };
  await open("Start page without folders");
  await screen.findByRole("heading", { name: "Choose the folders to search" });
  await open("Lock screen");
  await user.type(await screen.findByLabelText("Password"), "anything{Enter}");
  await screen.findByRole("button", { name: "Actions" });
  expect(unlock).not.toHaveBeenCalled();
  await open("Welcome");
  await user.keyboard("{Escape}");
  await screen.findByRole("navigation", { name: "Screens" });
  slot.remove();
});
