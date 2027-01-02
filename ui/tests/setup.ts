import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";

// The test page has no layout. The list needs some height before it draws any rows.
Object.defineProperty(HTMLElement.prototype, "clientHeight", { configurable: true, get: () => 640 });
Object.defineProperty(HTMLElement.prototype, "clientWidth", { configurable: true, get: () => 900 });

afterEach(cleanup);

// Newer browsers give a promise back here. An effect that returned it would crash the page.
Element.prototype.scrollIntoView = (() => Promise.resolve()) as unknown as Element["scrollIntoView"];
