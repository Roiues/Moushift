#!/usr/bin/env python3
"""Runtime smoke test for the bundled PDFium library.

Loads the given PDFium shared library, initializes it, parses a minimal
in-memory one-page PDF, and asserts the page count. Exits non-zero on any
failure. Used by the cross-platform CI workflow on Windows and macOS.
"""

import ctypes
import sys


def build_minimal_pdf() -> bytes:
    parts = [b"%PDF-1.4\n"]
    offsets = [0]

    def add_obj(text: bytes) -> int:
        num = len(offsets)
        offsets.append(sum(len(p) for p in parts))
        parts.append(b"%d 0 obj\n" % num + text + b"\nendobj\n")
        return num

    add_obj(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>")
    add_obj(b"<< /Type /Pages /Kids [1 0 R] /Count 1 >>")
    root_id = add_obj(b"<< /Type /Catalog /Pages 2 0 R >>")
    xref_offset = sum(len(p) for p in parts)
    total = len(offsets)
    xref = [b"xref\n", b"0 %d\n" % total, b"0000000000 65535 f \n"]
    for num in range(1, total):
        xref.append(b"%010d 00000 n \n" % offsets[num])
    parts.append(b"".join(xref))
    parts.append(
        b"trailer\n<< /Size %d /Root %d 0 R >>\nstartxref\n%d\n%%%%EOF\n"
        % (total, root_id, xref_offset)
    )
    return b"".join(parts)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: pdfium_smoke.py <path-to-pdfium-library>")
        return 2
    lib_path = sys.argv[1]
    lib = ctypes.CDLL(lib_path)
    lib.FPDF_InitLibrary()
    lib.FPDF_GetLastError.restype = ctypes.c_ulong

    lib.FPDF_LoadMemDocument.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_char_p]
    lib.FPDF_LoadMemDocument.restype = ctypes.c_void_p
    lib.FPDF_GetPageCount.argtypes = [ctypes.c_void_p]
    lib.FPDF_GetPageCount.restype = ctypes.c_int
    lib.FPDF_CloseDocument.argtypes = [ctypes.c_void_p]

    pdf = build_minimal_pdf()
    buf = ctypes.create_string_buffer(pdf, len(pdf))
    doc = lib.FPDF_LoadMemDocument(buf, len(pdf), None)
    if not doc:
        print(f"FPDF_LoadMemDocument failed (error={lib.FPDF_GetLastError()})")
        lib.FPDF_DestroyLibrary()
        return 1
    pages = lib.FPDF_GetPageCount(doc)
    lib.FPDF_CloseDocument(doc)
    lib.FPDF_DestroyLibrary()
    print(f"PDFium runtime smoke test OK: loaded {lib_path}, parsed {pages} page(s)")
    return 0 if pages == 1 else 1


if __name__ == "__main__":
    sys.exit(main())