/** Leave the SPA for another site; a module so tests can replace it. */
export function redirectTo(url: string): void {
  window.location.assign(url);
}
