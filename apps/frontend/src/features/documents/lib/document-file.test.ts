import { expect, it } from "vitest";
import { downloadName, fromBase64, toBase64 } from "./document-file";

it("brings a file back from base64 byte for byte", async () => {
  const bytes = new Uint8Array([0, 255, 37, 80, 68, 70]);
  const content = await toBase64(new Blob([bytes]));
  const blob = fromBase64(content, "application/pdf");
  expect(blob.type).toBe("application/pdf");
  expect(await toBase64(blob)).toBe(content);
  expect(blob.size).toBe(bytes.length);
});

it("names a download after the document and its type", () => {
  expect(downloadName("Lease 2026/2027", "application/pdf")).toBe("Lease 2026-2027.pdf");
  expect(downloadName("Receipt", "image/jpeg")).toBe("Receipt.jpg");
});
