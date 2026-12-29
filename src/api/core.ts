import { invoke } from "@tauri-apps/api/core";

/** What every failed call shows: what happened, and what to do. */
export class CoreError extends Error {
  readonly action: string;
  constructor(message: string, action: string) {
    super(message);
    this.name = "CoreError";
    this.action = action;
  }
}

function inTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Calls a Rust command. Errors always become a CoreError with an action, so
 * screens never show a bare "something went wrong".
 */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri()) {
    throw new CoreError(
      "Overlook's core isn't running in this window",
      "Start the app with `npm run tauri dev` instead of opening the page in a browser.",
    );
  }
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    // Commands return { title, action } for errors they understand.
    if (e && typeof e === "object" && "title" in e && "action" in e) {
      const { title, action } = e as { title: unknown; action: unknown };
      throw new CoreError(String(title), String(action));
    }
    const message = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
    // Tauri's own refusal (ACL), not a git or file permission error.
    if (
      /not allowed by ACL|Permissions associated with this command|command \S+ not found/i.test(
        message,
      )
    ) {
      throw new CoreError(
        `This window isn't allowed to run "${command}"`,
        "This is a bug in Overlook. Restart the app; if it keeps happening, report it.",
      );
    }
    throw new CoreError(message, "Try again. If it keeps failing, restart Overlook.");
  }
}
