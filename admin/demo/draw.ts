/** Simple pictures for the products of the demo, so that it needs no photos of others. */
import type { Browser } from "@playwright/test";

const shapes: Record<string, (color: string, dark: string) => string> = {
  mug: (c, d) => `<path d="M560 330h70a85 85 0 0 1 0 210h-80" fill="none" stroke="${d}" stroke-width="38"/><path d="M230 260h350v300a90 90 0 0 1-90 90H320a90 90 0 0 1-90-90z" fill="${c}"/><ellipse cx="405" cy="260" rx="175" ry="34" fill="${d}"/>`,
  plate: (c, d) => `<circle cx="400" cy="420" r="260" fill="${c}"/><circle cx="400" cy="420" r="175" fill="none" stroke="${d}" stroke-width="10"/>`,
  bowl: (c, d) => `<path d="M150 360h500c0 170-110 280-250 280S150 530 150 360z" fill="${c}"/><ellipse cx="400" cy="360" rx="250" ry="52" fill="${d}"/><rect x="310" y="630" width="180" height="30" rx="8" fill="${d}"/>`,
  vase: (c, d) => `<path d="M340 170h120v90c0 60 110 110 110 240 0 110-70 180-170 180s-170-70-170-180c0-130 110-180 110-240z" fill="${c}"/><ellipse cx="400" cy="170" rx="60" ry="14" fill="${d}"/><path d="M240 480q160 60 320 0" stroke="${d}" stroke-width="12" fill="none"/>`,
  lamp: (c, d) => `<path d="M290 170h220l90 230H200z" fill="${c}"/><rect x="385" y="400" width="30" height="210" fill="${d}"/><rect x="280" y="610" width="240" height="36" rx="18" fill="${d}"/>`,
  candle: (c, d) => `<path d="M400 170q50 70 0 120q-50-50 0-120z" fill="#e8a13a"/><rect x="394" y="285" width="12" height="45" fill="${d}"/><rect x="290" y="330" width="220" height="310" rx="18" fill="${c}"/><rect x="290" y="440" width="220" height="90" fill="${d}"/>`,
  blanket: (c, d) => `<rect x="170" y="250" width="460" height="110" rx="50" fill="${c}"/><rect x="170" y="370" width="460" height="110" rx="50" fill="${d}"/><rect x="170" y="490" width="460" height="110" rx="50" fill="${c}"/>`,
  board: (c, d) => `<rect x="200" y="260" width="400" height="390" rx="50" fill="${c}"/><rect x="355" y="130" width="90" height="160" rx="40" fill="${c}"/><circle cx="400" cy="180" r="18" fill="${d}"/><path d="M250 360h300M250 450h300M250 540h300" stroke="${d}" stroke-width="8"/>`,
};

export async function draw(browser: Browser, shape: string, [color, dark, back]: readonly [string, string, string]): Promise<Buffer> {
  const page = await browser.newPage({ viewport: { width: 800, height: 800 } });
  await page.setContent(`<body style="margin:0"><svg width="800" height="800" viewBox="0 0 800 800"><rect width="800" height="800" fill="${back}"/><ellipse cx="400" cy="665" rx="270" ry="24" fill="${dark}" opacity=".18"/>${shapes[shape]?.(color, dark) ?? ""}</svg>`);
  const picture = await page.screenshot({ type: "png" });
  await page.close();
  return picture;
}
