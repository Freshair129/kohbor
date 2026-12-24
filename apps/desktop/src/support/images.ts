// Re-encodes a picked image on a canvas, which drops its metadata, applies the crop and fits it under the limit.

import { base64Bytes, cropRect, encodeSteps, MAX_IMAGE_BYTES, type Crop, type ImageMime } from "./ticketModel";

export type Encoded = { dataUrl: string; mime: ImageMime; bytes: number; width: number; height: number };

export function readDataUrl(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("read"));
    reader.readAsDataURL(file);
  });
}

function load(source: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("decode"));
    image.src = source;
  });
}

/** `null` when the image cannot be decoded or stays over the limit after downscaling. */
export async function encodeImage(source: string, mime: ImageMime, crop: Crop): Promise<Encoded | null> {
  let image: HTMLImageElement;
  try {
    image = await load(source);
  } catch {
    return null;
  }
  const rect = cropRect(image.naturalWidth, image.naturalHeight, crop);
  for (const step of encodeSteps(mime)) {
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(rect.width * step.scale));
    canvas.height = Math.max(1, Math.round(rect.height * step.scale));
    const context = canvas.getContext("2d");
    if (context === null) return null;
    context.drawImage(image, rect.x, rect.y, rect.width, rect.height, 0, 0, canvas.width, canvas.height);
    const dataUrl = canvas.toDataURL(mime, step.quality);
    if (!dataUrl.startsWith(`data:${mime};base64,`)) return null;
    const bytes = base64Bytes(dataUrl.slice(dataUrl.indexOf(",") + 1));
    if (bytes <= MAX_IMAGE_BYTES) return { dataUrl, mime, bytes, width: canvas.width, height: canvas.height };
  }
  return null;
}
