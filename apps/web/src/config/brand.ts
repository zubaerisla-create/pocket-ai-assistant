import "server-only";

/** Temporary name. Set APP_NAME to change it everywhere. */
export function brandName(): string {
  return process.env.APP_NAME || "Pocket";
}
