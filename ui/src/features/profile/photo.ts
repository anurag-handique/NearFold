const SIDE = 256;

/**
 * Cuts the middle square out of a picture and makes it small. Only dots are left: where and with what a photo was
 * taken is gone. Throws when it is no picture that the window can read.
 */
export async function shrink(bytes: ArrayBuffer): Promise<string> {
  const picture = await createImageBitmap(new Blob([bytes]));
  const side = Math.min(picture.width, picture.height);
  const canvas = document.createElement("canvas");
  canvas.width = SIDE;
  canvas.height = SIDE;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("No canvas");
  // A JPEG cannot be see-through.
  context.fillStyle = "#fff";
  context.fillRect(0, 0, SIDE, SIDE);
  context.imageSmoothingQuality = "high";
  context.drawImage(picture, (picture.width - side) / 2, (picture.height - side) / 2, side, side, 0, 0, SIDE, SIDE);
  picture.close();
  return canvas.toDataURL("image/jpeg", 0.88).replace(/^.*,/, "");
}

export function dotsOf(jpeg: string): Promise<ImageBitmap> {
  const bytes = Uint8Array.from(atob(jpeg), (letter) => letter.charCodeAt(0));
  return createImageBitmap(new Blob([bytes], { type: "image/jpeg" }));
}
