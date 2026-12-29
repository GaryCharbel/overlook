import { call } from "./core";

/** Opens a pull request on GitHub in the default browser. Rust opens only
 * exact github.com pull request links. */
export function openPull(url: string) {
  return call<void>("pull_open", { url });
}
