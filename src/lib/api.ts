import { invoke } from "@tauri-apps/api/core";

export interface AppError {
  code: string;
  message: string;
}

/** Calls a Rust command. Always rejects with an AppError. */
export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (typeof error === "object" && error !== null && "code" in error) throw error;
    // Tauri itself rejects with a plain string, e.g. for an unknown command.
    throw { code: "INTERNAL", message: String(error) } satisfies AppError;
  }
}
