import { describe, expect, it } from "vitest";
import { checkFile, isUtf8, MAX_UPLOAD_BYTES, readUpload, sniff, UploadError } from "../src/upload";

const file = (parts: BlobPart[], name = "book.txt") => new File(parts, name, { type: "text/plain" });
const bytes = (...b: number[]) => new Uint8Array(b);

/** A file that reports `size` bytes without holding them. */
function sized(size: number, name = "big.txt"): File {
  const f = file(["x"], name);
  Object.defineProperty(f, "size", { value: size });
  return f;
}

describe("checkFile", () => {
  it("accepts a .txt file of any case up to 15 MB", () => {
    expect(checkFile(file(["Call me Ishmael."]))).toBeNull();
    expect(checkFile(sized(MAX_UPLOAD_BYTES, "BIG.TXT"))).toBeNull();
  });

  it("refuses other names, empty files and files over 15 MB, before reading them", () => {
    expect(checkFile(file(["x"], "book.pdf"))).toBe("Only plain text files (.txt) can be opened.");
    expect(checkFile(file(["x"], "book.txt.exe"))).toBe("Only plain text files (.txt) can be opened.");
    expect(checkFile(file([]))).toBe("The file is empty.");
    expect(checkFile(sized(MAX_UPLOAD_BYTES + 1))).toBe("The file is 15.7 MB; the limit is 15 MB.");
    expect(checkFile(sized(40_000_000))).toBe("The file is 40.0 MB; the limit is 15 MB.");
  });
});

describe("sniff", () => {
  it("names formats renamed .txt by their first bytes", () => {
    expect(sniff(bytes(0x50, 0x4b, 0x03, 0x04, 0x14))).toMatch(/^This file is a ZIP archive \(a \.docx/);
    expect(sniff(new TextEncoder().encode("%PDF-1.7\n"))).toMatch(/^This file is a PDF document, not plain text\./);
    expect(sniff(bytes(0x4d, 0x5a, 0x90, 0x00))).toMatch(/a Windows program/);
    expect(sniff(bytes(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a))).toMatch(/a PNG image/);
    expect(sniff(bytes(0xff, 0xfe, 0x68, 0x00))).toMatch(/UTF-16 text/);
    expect(sniff(new TextEncoder().encode("{\\rtf1\\ansi"))).toMatch(/an RTF document/);
  });

  it("finds a NUL byte near the start", () => {
    expect(sniff(new TextEncoder().encode("Chapter 1\n\0\0"))).toBe("This file contains binary data, not plain text.");
  });

  it("lets text through, markup included (it is shown as text)", () => {
    expect(sniff(new TextEncoder().encode("<script>alert(1)</script> Mz is not MZ"))).toBeNull();
    expect(sniff(bytes(0xef, 0xbb, 0xbf, 0x41))).toBeNull();
    expect(sniff(bytes())).toBeNull();
  });
});

describe("isUtf8", () => {
  it("accepts UTF-8, refuses Latin-1 and broken sequences", () => {
    expect(isUtf8(new TextEncoder().encode("Æneas, café, ’tis"))).toBe(true);
    expect(isUtf8(bytes(0x63, 0x61, 0x66, 0xe9))).toBe(false);
    expect(isUtf8(bytes(0xe2, 0x80))).toBe(false);
  });
});

describe("readUpload", () => {
  it("returns the bytes of a good file", async () => {
    await expect(readUpload(file(["CHAPTER I.\n\nIt was a dark night."]))).resolves.toEqual(
      new TextEncoder().encode("CHAPTER I.\n\nIt was a dark night."),
    );
  });

  it("refuses with an UploadError whose message is meant for the user", async () => {
    await expect(readUpload(file(["x"], "a.docx"))).rejects.toThrow(UploadError);
    await expect(readUpload(file([bytes(0x50, 0x4b, 0x03, 0x04)]))).rejects.toThrow(/ZIP archive/);
    await expect(readUpload(file([bytes(0x63, 0x61, 0x66, 0xe9)]))).rejects.toThrow(
      "The file is not UTF-8 text. Save it with UTF-8 encoding and try again.",
    );
  });
});
