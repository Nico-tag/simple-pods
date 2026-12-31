import "./theme/theme.css";
import "./layout.css";

/** Which window this is. Each loads only what it needs. */
const kind = new URLSearchParams(location.search).get("view");
const card = document.getElementById("card")!;
document.body.classList.add(kind === "popup" || kind === "setup" || kind === "report" ? kind : "flyout");
card.setAttribute("role", "dialog");
card.setAttribute("aria-labelledby", "title");
if (kind === "setup") await (await import("./setup")).setup(card);
else if (kind === "report") await (await import("./report")).report(card);
else await (await import("./pane")).pane(card, kind === "popup");
