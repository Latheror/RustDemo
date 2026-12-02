import assert from "node:assert/strict";
import test from "node:test";

import {
  formatDuration,
  formatEventDescription,
  formatTime,
} from "../../assets/format.js";

test("formats uptime as hours, minutes, or seconds", () => {
  assert.equal(formatDuration(3661), "1h 1m");
  assert.equal(formatDuration(61), "1m 1s");
  assert.equal(formatDuration(9), "9s");
  assert.equal(formatDuration(Number.NaN), "—");
});

test("preserves invalid timestamps as readable text", () => {
  assert.equal(formatTime(null), "—");
  assert.equal(formatTime("not-a-date"), "not-a-date");
});

test("event descriptions keep hostile text as inert display content", () => {
  const description = formatEventDescription(
    "message",
    { text: "<script>alert(1)</script>" },
    "not-a-date",
  );
  assert.equal(
    description,
    'not-a-date  message: {"text":"<script>alert(1)</script>"}',
  );
});
