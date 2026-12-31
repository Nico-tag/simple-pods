import type { Bridge, State } from "./state";

async function tauri(): Promise<Bridge> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const send = (cmd: string, args?: Record<string, unknown>) => void invoke(cmd, args).catch(console.error);
  return {
    state: () => invoke<State>("state"),
    listen: async (to) => {
      await Promise.all([
        listen<State>("state", (e) => to.state(e.payload)),
        listen("enter", () => to.enter()),
        listen("leave", () => to.leave()),
      ]);
    },
    ready: (height) => send("ready", { height }),
    drawn: () => send("drawn"),
    connect: (at) => send("connect", { at }),
    disconnect: (at) => send("disconnect", { at }),
    close: () => send("close"),
    quit: () => send("quit"),
    openBluetoothSettings: () => send("bluetooth_settings"),
    report: () => send("report_open"),
    saveLog: () => invoke<boolean>("report_save", { text: null }),
    set: (key, value) => send("set", { key, value }),
    note: (text) => send("note", { text }),
  };
}

export async function connectBridge(): Promise<Bridge> {
  if ("__TAURI_INTERNALS__" in window) return tauri();
  if (import.meta.env.DEV) return (await import("./mock")).mock();
  throw new Error("This page only works inside the app.");
}
