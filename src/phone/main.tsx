/** The phone page's entry point. Nothing it loads may reach for the host's IPC. */
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { PhoneApp } from "./PhoneApp";
import workerUrl from "./sw?worker&url";
import "../shared/ui/tokens.css";
import "../shared/ui/components.css";
import "../shared/ui/overview.css";
import "../shared/ui/token-counts.css";
import "./phone.css";

// The page follows the phone: the computer's own theme is a choice about the
// computer's windows.
const dark = window.matchMedia("(prefers-color-scheme: dark)");
const followPhone = (): void => {
  document.documentElement.dataset["theme"] = dark.matches ? "dark" : "light";
};
followPhone();
dark.addEventListener("change", followPhone);

if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register(workerUrl).catch((error: unknown) => {
    console.warn("the phone page works only while the computer answers", error);
  });
}

const container = document.getElementById("root");
if (container === null) {
  throw new Error("the phone page's root element is missing");
}
createRoot(container).render(
  <StrictMode>
    <PhoneApp />
  </StrictMode>,
);
