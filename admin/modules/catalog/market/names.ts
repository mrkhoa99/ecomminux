/** The browser knows the names of countries and the time zones. */
const shown = new Intl.DisplayNames(document.documentElement.lang || "en", { type: "region", fallback: "none" });

/** The code itself if there is no such country. */
export const countryName = (code: string) => (/^[A-Z]{2}$/.test(code) ? shown.of(code) : undefined) ?? code;

export const ownZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;

/** `also` is there even if this browser does not know it. */
export function zones(also: string) {
  const all = new Set([...(also ? [also] : []), "UTC", ...Intl.supportedValuesOf("timeZone")]);
  return [...all].sort().map((zone) => ({ value: zone, label: zone.replaceAll("_", " ") }));
}
