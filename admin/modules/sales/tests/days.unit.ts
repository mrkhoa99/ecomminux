import assert from "node:assert/strict";
import { test } from "node:test";
import { daysOf, todayIn } from "../days.ts";

test("a week begins on Monday, and a month on its first day", () => {
  assert.deepEqual(daysOf("today", "2026-12-31"), { from: "2026-12-31", until: "2026-12-31" });
  assert.deepEqual(daysOf("week", "2026-12-31"), { from: "2026-12-28", until: "2026-12-31" });
  assert.deepEqual(daysOf("month", "2026-12-31"), { from: "2026-12-01", until: "2026-12-31" });
  // Sunday is the last day of its week, also over the end of a year.
  assert.deepEqual(daysOf("week", "2027-01-03"), { from: "2026-12-28", until: "2027-01-03" });
  assert.deepEqual(daysOf("week", "2026-12-28"), { from: "2026-12-28", until: "2026-12-28" });
});

test("today is the day in the shop", () => {
  const night = new Date("2026-12-30T23:30:00Z");
  assert.equal(todayIn("Asia/Ho_Chi_Minh", night), "2026-12-31");
  assert.equal(todayIn("America/New_York", night), "2026-12-30");
});
