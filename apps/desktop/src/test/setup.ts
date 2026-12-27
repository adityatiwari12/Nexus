import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";

afterEach(() => {
  cleanup();
  localStorage.clear();
});

// jsdom performs no layout; the virtualizer needs a viewport to fill.
Object.defineProperties(Element.prototype, {
  clientHeight: { configurable: true, value: 600 },
  clientWidth: { configurable: true, value: 900 },
});
Element.prototype.scrollTo = () => undefined;
Element.prototype.scrollIntoView = () => undefined;

// jsdom has no modal dialogs.
HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
  this.open = true;
};
HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
  this.open = false;
};

vi.stubGlobal(
  "ResizeObserver",
  class {
    observe = () => undefined;
    unobserve = () => undefined;
    disconnect = () => undefined;
  },
);

// Everything is visible, as far as jsdom knows.
vi.stubGlobal(
  "IntersectionObserver",
  class {
    private tell: (changes: { isIntersecting: boolean }[]) => void;
    constructor(tell: (changes: { isIntersecting: boolean }[]) => void) {
      this.tell = tell;
    }
    observe = () => {
      this.tell([{ isIntersecting: true }]);
    };
    disconnect = () => undefined;
  },
);

vi.stubGlobal("matchMedia", () => ({
  matches: false,
  addEventListener: () => undefined,
  removeEventListener: () => undefined,
}));
