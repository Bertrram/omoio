/// Omoio's backend as the pages reach it, with answers a test writes. Taken in
/// before any page, since some of them listen as they are loaded.

type Answer = (args: any) => unknown;

const answers = new Map<string, Answer>();
const callbacks = new Map<number, (event: unknown) => void>();
const listeners = new Map<string, Set<number>>();
let ids = 0;

/// The commands called since the last `begin`, in order.
export let called: string[] = [];

export function answer(command: string, how: Answer): void {
  answers.set(command, how);
}

/// Sends an event as the backend does.
export function send(event: string, payload: unknown): void {
  for (const id of listeners.get(event) ?? []) callbacks.get(id)?.({ event, id, payload });
}

/// Nothing answered from the test before.
export function begin(): void {
  answers.clear();
  called = [];
}

Object.assign(window, {
  __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: (event: string, id: number) => listeners.get(event)?.delete(id) },
  __TAURI_INTERNALS__: {
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
    convertFileSrc: (path: string) => path,
    transformCallback(callback: (event: unknown) => void) {
      callbacks.set(++ids, callback);
      return ids;
    },
    unregisterCallback: (id: number) => callbacks.delete(id),
    async invoke(command: string, args: any) {
      if (command === "plugin:event|listen") {
        const heard = listeners.get(args.event) ?? new Set();
        listeners.set(args.event, heard.add(args.handler));
        return args.handler;
      }
      if (command === "plugin:event|unlisten") return;
      called.push(command);
      const how = answers.get(command);
      if (!how) throw `No test answers ${command}`;
      return how(args);
    },
  },
});
