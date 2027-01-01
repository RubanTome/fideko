const MAX_SIDE = 2000;
const KEPT_AS_IS_BYTES = 1024 * 1024;
const PHOTO_QUALITY = 0.8;

export const DOCUMENT_FILE_TYPES = "image/jpeg,image/png,image/webp,application/pdf";
export const PHOTO_FILE_TYPES = "image/jpeg,image/png,image/webp";

const EXTENSIONS: Record<string, string> = {
  "image/jpeg": "jpg",
  "image/png": "png",
  "image/webp": "webp",
  "application/pdf": "pdf",
};

/**
 * Reduces a large photo: still readable on a receipt, several times lighter in the
 * database and its backups. Other files, and photos the browser cannot read, are
 * returned as they are.
 */
export async function reducePhoto(file: File): Promise<Blob> {
  if (!file.type.startsWith("image/")) return file;
  const bitmap = await createImageBitmap(file).catch(() => null);
  if (!bitmap) return file;
  try {
    const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height));
    if (scale === 1 && file.size <= KEPT_AS_IS_BYTES) return file;
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(bitmap.width * scale);
    canvas.height = Math.round(bitmap.height * scale);
    const context = canvas.getContext("2d");
    if (!context) return file;
    // JPEG has no transparency: without this, a transparent background turns black.
    context.fillStyle = "white";
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    const reduced = await new Promise<Blob | null>((resolve) =>
      canvas.toBlob(resolve, "image/jpeg", PHOTO_QUALITY),
    );
    return reduced ?? file;
  } finally {
    bitmap.close();
  }
}

export function toBase64(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const url = reader.result as string;
      resolve(url.slice(url.indexOf(",") + 1));
    };
    reader.onerror = () => reject(reader.error ?? new Error("The file could not be read."));
    reader.readAsDataURL(blob);
  });
}

export function fromBase64(content: string, type: string): Blob {
  return new Blob([Uint8Array.from(atob(content), (char) => char.charCodeAt(0))], { type });
}

/** A file name every system accepts, with the extension of its type. */
export function downloadName(name: string, contentType: string): string {
  return `${name.replace(/[\\/:*?"<>|]/g, "-")}.${EXTENSIONS[contentType] ?? "bin"}`;
}
