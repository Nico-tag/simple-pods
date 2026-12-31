/** A bug or an idea, with the log. It becomes a file, and a page in the browser with the text filled in. */
import { h, icons, say } from "./dom";
import type { Look } from "./state";
import { kilobytes, reportNote } from "./words";

export interface Before {
  app: string;
  look: Look;
  /** Where the page is that takes it, if there is one. */
  page: "github" | "form" | null;
  /** Typed before, and not on its way yet. */
  text: string;
}

export interface Reporter {
  state(): Promise<Before>;
  /** Everything that would go along. */
  log(): Promise<string>;
  keep(text: string): void;
  /** False: cancelled. Both reject with a sentence for the user. */
  save(text: string): Promise<boolean>;
  /** Opens the page. GitHub's asks for the file, so there it is saved first. */
  page(text: string): Promise<boolean>;
  close(): void;
}

async function connect(): Promise<Reporter> {
  if ("__TAURI_INTERNALS__" in window) {
    const { invoke } = await import("@tauri-apps/api/core");
    return {
      state: () => invoke<Before>("report_state"),
      log: () => invoke<string>("report_log"),
      keep: (text) => void invoke("report_keep", { text }).catch(console.error),
      save: (text) => invoke<boolean>("report_save", { text }),
      page: (text) => invoke<boolean>("report_page", { text }),
      close: () => void invoke("report_close"),
    };
  }
  if (import.meta.env.DEV) return (await import("./mock")).mockReport();
  throw new Error("This page only works inside the app.");
}

export async function report(card: HTMLElement) {
  const app = await connect();
  const before = await app.state();
  document.documentElement.dataset.look = before.look;

  const title = h("h1", { id: "title" }, "Bug or Idea");
  const line = h("p", { class: "status", role: "status" }, reportNote(before));
  const close = h("button", { type: "button", class: "round", "aria-label": "Close", click: () => app.close() }, icons.close());
  const header = h("header", { "data-tauri-drag-region": "" }, title, line, close);
  for (const part of [title, line]) part.setAttribute("data-tauri-drag-region", "");

  const text = h("textarea", { "aria-label": "Your bug or idea", placeholder: "What went wrong, or what would you like?", maxlength: "8000", spellcheck: "true" });
  text.value = before.text;
  const size = h("small", {}, "…");
  const arrow = icons.down();
  const look = h("button", { type: "button", class: "row look", "aria-expanded": "false" }, h("span", {}, before.page === "form" ? "What the app did last goes along" : "The log goes along", size), arrow);
  const log = h("pre", { tabindex: "0", hidden: true, "aria-label": "The log" });
  const face = h("span");
  const button = h("button", { type: "button", class: "main" }, face);
  const fields = h("div", { class: "fields" }, h("div", { class: "group" }, text), h("div", { class: "group" }, look, log));
  card.append(h("div", { class: "page" }, header, fields, h("div", { class: "actions" }, button)));

  let step: "write" | "busy" = "write";
  const label = () => (before.page ? (before.page === "github" ? "Continue on GitHub…" : "Continue in the Browser…") : "Save as a File…");
  function show() {
    const ready = step === "write" && text.value.trim() !== "";
    button.dataset.look = step === "busy" ? "busy" : ready ? "strong" : "quiet";
    button.setAttribute("aria-disabled", String(!ready));
    if (step === "busy") face.replaceChildren(icons.spinner(), h("span", { class: "spoken" }, "Saving"));
    else say(face, label());
  }

  let typed = 0;
  const changed = () => {
    show();
    clearTimeout(typed);
    typed = window.setTimeout(() => app.keep(text.value), 300);
  };
  text.addEventListener("input", changed);

  void app.log().then(
    (all) => {
      say(size, before.page === "form" ? "Filled into the page for you, without your name. Click to read it." : `${kilobytes(all.length)} of what the app did and when, without your name. Click to read it.`);
      look.addEventListener("click", () => {
        log.hidden = !log.hidden;
        look.setAttribute("aria-expanded", String(!log.hidden));
        if (log.hidden || log.textContent) return;
        log.textContent = all;
        // What was last is what it is about.
        log.scrollTop = log.scrollHeight;
      });
    },
    (e) => say(size, `It could not be read: ${e}`),
  );

  async function go() {
    if (step === "busy") return;
    // It says what is missing by going there.
    if (step === "write" && !text.value.trim()) return text.focus();
    step = "busy";
    show();
    try {
      const done = await (before.page ? app.page(text.value) : app.save(text.value));
      if (done) {
        // It goes on in the browser.
        clearTimeout(typed);
        app.keep("");
        return app.close();
      }
      step = "write";
    } catch (e) {
      step = "write";
      say(line, `${e}. Your text is still here.`, true);
    }
    show();
  }
  button.addEventListener("click", () => void go());
  document.addEventListener("keydown", (e) => {
    // Closing by a key is only for an empty one, though the text would be kept.
    if (e.key === "Escape" && !text.value.trim()) app.close();
    if (e.key === "Enter" && e.ctrlKey) void go();
  });
  document.addEventListener("contextmenu", (e) => {
    if (!(e.target instanceof HTMLTextAreaElement)) e.preventDefault();
  });

  show();
  await document.fonts.ready;
  document.body.classList.add("shown");
  text.focus({ preventScroll: true });
}
