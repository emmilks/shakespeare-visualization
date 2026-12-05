// Checks a file the user picked before any of it reaches the worker. The Rust side checks it again, and cleans it
// (`corpus::input`); these checks give a quick, clear answer for the common mistakes: another format renamed .txt,
// a file too large, text that isn't UTF-8.

/** Largest file accepted, as in `corpus::input::MAX_BYTES` (and the worker's request check). */
export const MAX_UPLOAD_BYTES = 15 * 1024 * 1024;

/** A file refused before it was sent; the message is shown to the user as it is. */
export class UploadError extends Error {
  override name = "UploadError";
}

/** File formats recognized by their first bytes, with the name the message uses. */
const SIGNATURES: [number[], string][] = [
  [[0x50, 0x4b, 0x03, 0x04], "a ZIP archive (a .docx, .epub or .zip file)"],
  [[0x25, 0x50, 0x44, 0x46], "a PDF document"],
  [[0x7b, 0x5c, 0x72, 0x74, 0x66], "an RTF document"],
  [[0xd0, 0xcf, 0x11, 0xe0], "an old Microsoft Office document"],
  [[0x89, 0x50, 0x4e, 0x47], "a PNG image"],
  [[0xff, 0xd8, 0xff], "a JPEG image"],
  [[0x47, 0x49, 0x46, 0x38], "a GIF image"],
  [[0x4d, 0x5a], "a Windows program"],
  [[0x7f, 0x45, 0x4c, 0x46], "a Linux program"],
  [[0x1f, 0x8b], "a gzip archive"],
  [[0x52, 0x61, 0x72, 0x21], "a RAR archive"],
  [[0x37, 0x7a, 0xbc, 0xaf], "a 7-Zip archive"],
  [[0xff, 0xfe], "UTF-16 text"],
  [[0xfe, 0xff], "UTF-16 text"],
];

/** How many bytes are searched for a NUL, which never appears in text. */
const SNIFF_BYTES = 8192;

/** "4.2 MB", "312 kB". */
function size(bytes: number): string {
  return bytes >= 1e6 ? `${(bytes / 1e6).toFixed(1)} MB` : `${Math.ceil(bytes / 1e3)} kB`;
}

/** Why `file`'s name and size rule it out, before it is read; null when they are fine. */
export function checkFile(file: File): string | null {
  if (!/\.txt$/i.test(file.name)) return "Only plain text files (.txt) can be opened.";
  if (file.size === 0) return "The file is empty.";
  if (file.size > MAX_UPLOAD_BYTES) return `The file is ${size(file.size)}; the limit is 15 MB.`;
  return null;
}

/** What `bytes` are, if their start shows they are not plain text; null otherwise. */
export function sniff(bytes: Uint8Array): string | null {
  const known = SIGNATURES.find(([magic]) => magic.every((b, i) => bytes[i] === b));
  if (known) return `This file is ${known[1]}, not plain text. Save it as plain text (.txt) and try again.`;
  if (bytes.subarray(0, SNIFF_BYTES).includes(0)) return "This file contains binary data, not plain text.";
  return null;
}

/** Whether `bytes` are valid UTF-8 (a byte order mark is fine). */
export function isUtf8(bytes: Uint8Array): boolean {
  try {
    new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    return true;
  } catch {
    return false;
  }
}

/** The bytes of `file`, once its name, size, first bytes and encoding pass; otherwise an UploadError. */
export async function readUpload(file: File): Promise<Uint8Array<ArrayBuffer>> {
  const refused = checkFile(file);
  if (refused) throw new UploadError(refused);
  const bytes = new Uint8Array(await file.arrayBuffer());
  const binary = sniff(bytes);
  if (binary) throw new UploadError(binary);
  if (!isUtf8(bytes)) throw new UploadError("The file is not UTF-8 text. Save it with UTF-8 encoding and try again.");
  return bytes;
}
