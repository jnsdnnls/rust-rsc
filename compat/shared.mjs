// Helpers shared by the compatibility checks.

import { readdirSync } from 'node:fs';

export const reactDir = new URL('./out/react/', import.meta.url);

/** Names of all reference cases written by reference.mjs. */
export const caseNames = readdirSync(reactDir)
  .filter((f) => f.endsWith('.rsc'))
  .map((f) => f.slice(0, -4))
  .sort();

/** A Flight payload as a stream, fed row by row like a network response. */
export function streamOf(text) {
  return new ReadableStream({
    start(controller) {
      for (const row of text.split(/(?<=\n)/)) controller.enqueue(new TextEncoder().encode(row));
      controller.close();
    },
  });
}
