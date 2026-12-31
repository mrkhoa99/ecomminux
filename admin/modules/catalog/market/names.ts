/** The browser knows the time zones. */
export const ownZone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;

/** `also` is there even if this browser does not know it. */
export function zones(also: string) {
  const all = new Set([...(also ? [also] : []), "UTC", ...Intl.supportedValuesOf("timeZone")]);
  return [...all].sort().map((zone) => ({ value: zone, label: zone.replaceAll("_", " ") }));
}
