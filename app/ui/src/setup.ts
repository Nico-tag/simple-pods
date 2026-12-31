/** The installer's window: what it is, one choice, one button. */
import { createArt } from "./art";
import { h, icons, say } from "./dom";
import type { Look, Pair } from "./state";
import { places } from "./places";

export interface Before {
  app: string;
  version: string;
  installed: string | null;
  /** What it is called, if that is a name from before. */
  former: string | null;
  start_with_windows: boolean;
  /** As chosen in an earlier version, or light. */
  look: Look;
}

export interface Installer {
  state(): Promise<Before>;
  /** Rejects with a sentence for the user. */
  install(startWithWindows: boolean): Promise<void>;
  /** Opens the app's window. */
  open(): Promise<void>;
  quit(): void;
}

async function connect(): Promise<Installer> {
  if ("__TAURI_INTERNALS__" in window) {
    const { invoke } = await import("@tauri-apps/api/core");
    return {
      state: () => invoke<Before>("setup_state"),
      install: (startWithWindows) => invoke("setup_install", { startWithWindows }),
      open: () => invoke("setup_open"),
      quit: () => void invoke("quit"),
    };
  }
  if (import.meta.env.DEV) return (await import("./mock")).mockSetup();
  throw new Error("This page only works inside the app.");
}

/** The case opens when it is done, like the real one. */
const opened: Pair = {
  left: { battery: 100, charging: false, in_ear: false },
  right: { battery: 100, charging: false, in_ear: false },
  case: { battery: 100, charging: false },
  lid: "open",
  any_in_case: true,
  both_in_case: true,
  link: "disconnected",
};

export async function setup(card: HTMLElement) {
  const app = await connect();
  const before = await app.state();
  document.documentElement.dataset.look = before.look;
  const update = before.installed !== null && before.installed !== before.version;
  const first = before.installed === null;
  const verb = update ? "Update" : before.installed ? "Install Again" : "Install";

  const title = h("h1", { id: "title" }, icons.logo(), before.app);
  const line = h("p", { class: "status", role: "status" }, before.former ? `Replaces ${before.former} ${before.installed}` : update ? `From version ${before.installed} to ${before.version}` : `Version ${before.version}`);
  const close = h("button", { type: "button", class: "round", "aria-label": "Close", click: () => app.quit() }, icons.close());
  const stage = h("div", { class: "stage" });
  const text = h("p", { class: "empty" }, before.former ? "The same app with a new name. Your settings stay." : "Battery, connect and hand back for your AirPods.");
  const start = h("input", { type: "checkbox", role: "switch", checked: before.start_with_windows });
  const choice = h("div", { class: "group" }, h("label", { class: "row" }, h("span", {}, "Start with Windows"), start));
  const face = h("span", {}, verb);
  const button = h("button", { type: "button", class: "main", "data-look": "strong" }, face);
  const header = h("header", { "data-tauri-drag-region": "" }, title, line, close);
  for (const part of [title, line]) part.setAttribute("data-tauri-drag-region", "");
  card.append(h("div", { class: "page" }, header, h("div", { class: "hero bare" }, stage, text), h("div", { class: "choice" }, choice), h("div", { class: "actions" }, button)));

  const art = await createArt(stage, { turns: 1, opens: false }, console.info);
  art.place(places(null));
  art.update(null);

  let step: "ask" | "busy" | "done" = "ask";
  async function next() {
    if (step === "busy") return;
    if (step === "done") {
      // New here: its window comes next, and says how to pair them if nothing is paired.
      if (first) await app.open().catch(console.error);
      return app.quit();
    }
    step = "busy";
    button.dataset.look = "busy";
    button.setAttribute("aria-disabled", "true");
    face.replaceChildren(icons.spinner(), h("span", { class: "spoken" }, "Installing"));
    say(line, "Installing…", true);
    try {
      await app.install(start.checked);
      step = "done";
      say(line, "Installed and running", true);
      say(text, "Its icon is by the clock, maybe behind the ^ arrow.", true);
      choice.parentElement!.classList.add("over");
      art.place(places(null));
      art.update(opened);
      face.replaceChildren(first ? "Continue" : "Done");
    } catch (e) {
      step = "ask";
      say(line, "That didn’t work", true);
      say(text, `${e}`, true);
      face.replaceChildren("Try Again");
    }
    button.dataset.look = "strong";
    button.setAttribute("aria-disabled", "false");
  }
  button.addEventListener("click", () => void next());
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && step !== "busy") app.quit();
    // Enter works from the start, without a ring around the button before any key was used.
    if (e.key === "Enter" && e.target === card) void next();
  });
  document.addEventListener("contextmenu", (e) => e.preventDefault());

  await document.fonts.ready;
  document.body.classList.add("shown");
  art.start();
  card.focus({ preventScroll: true });
}
