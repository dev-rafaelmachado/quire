// Tests read the pt-BR catalog: pin the "system" language so the result does not depend on the
// machine running them (LANG on Linux, display language on the Windows runner).
if (typeof navigator !== "undefined") {
  Object.defineProperty(navigator, "languages", { value: ["pt-BR"], configurable: true });
  Object.defineProperty(navigator, "language", { value: "pt-BR", configurable: true });
}

// jsdom has no layout: scrolling into view is a no-op there (navigation and references call it).
if (typeof Element !== "undefined" && typeof Element.prototype.scrollIntoView !== "function") {
  Element.prototype.scrollIntoView = () => undefined;
}

// jsdom's window is 1024 px wide, below L1 (B7): give the tests the desktop width of the design
// (sidebar, center and right column docked). Layout tests set their own width.
if (typeof window !== "undefined") {
  Object.defineProperty(window, "innerWidth", { value: 1440, writable: true, configurable: true });
}
