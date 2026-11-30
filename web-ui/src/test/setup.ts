import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { useAuth } from "../store/auth";

// jsdom lacks these; cmdk (SearchSelect) calls them.
class ResizeObserverStub {
  observe() {}
  unobserve() {}
  disconnect() {}
}
globalThis.ResizeObserver = ResizeObserverStub as typeof ResizeObserver;
window.HTMLElement.prototype.scrollIntoView = () => {};

beforeEach(() => {
  useAuth.setState({ token: "test-token", role: "admin", username: "admin" });
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});
