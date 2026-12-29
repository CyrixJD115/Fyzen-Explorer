#!/usr/bin/env python3
"""Build the bsdtar that comes with Fyzen, linked with all it needs.

    packaging/build-tar.py OUT

OUT is the folder for the program and its licence. On Linux it needs the
static libraries zlib, bzip2, lzma and zstd. On Windows vcpkg provides them.
"""
import hashlib
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import urllib.request

VERSION = "3.8.12"
SHA256 = "eee4c0cd98fd69ca77fa1d8aaca8fc5ecbb93551f3f577ab4fa81cee86faa950"
URL = f"https://github.com/libarchive/libarchive/releases/download/v{VERSION}/libarchive-{VERSION}.tar.xz"
UTF8 = '<activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>'


def run(*command, **more):
    print("+", *command, flush=True)
    subprocess.run([str(c) for c in command], check=True, **more)


def replace(path, old, new):
    text = path.read_text(encoding="utf-8")
    if text.count(old) != 1:
        sys.exit(f"{path} has changed")
    path.write_text(text.replace(old, new), encoding="utf-8")


def main():
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    out = pathlib.Path(sys.argv[1]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    windows = os.name == "nt"
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as tmp:
        tmp = pathlib.Path(tmp)
        with urllib.request.urlopen(URL, timeout=120) as answer:
            data = answer.read()
        if hashlib.sha256(data).hexdigest() != SHA256:
            sys.exit("libarchive does not match its checksum")
        (tmp / "source.tar.xz").write_bytes(data)
        import tarfile
        with tarfile.open(tmp / "source.tar.xz") as tar:
            tar.extractall(tmp, filter="data")
        source, build = tmp / f"libarchive-{VERSION}", tmp / "build"
        off = ["TEST", "CPIO", "CAT", "UNZIP", "INSTALL", "OPENSSL", "LIBB2", "LZ4", "LIBXML2", "EXPAT", "BSDXML",
               "PCREPOSIX", "PCRE2POSIX", "WERROR", "WIN32_XMLLITE", "ACL", "ICONV" if windows else "CNG"]
        options = [f"-DENABLE_{name}=OFF" for name in off] + ["-DBUILD_SHARED_LIBS=OFF", "-DCMAKE_BUILD_TYPE=Release",
                                                             "-DCMAKE_POLICY_VERSION_MINIMUM=3.5"]
        if windows:
            # Names of files in every language, whatever language Windows has.
            replace(source / "tar/bsdtar.c", 'setlocale(LC_ALL, "")', 'setlocale(LC_ALL, ".UTF-8")')
            replace(source / "tar/bsdtar.exe.manifest", "    </windowsSettings>", f"      {UTF8}\n    </windowsSettings>")
            vcpkg = pathlib.Path(os.environ.get("VCPKG_INSTALLATION_ROOT", "C:/vcpkg"))
            run(vcpkg / "vcpkg.exe", "install", *(f"{name}:x64-windows-static" for name in ("zlib", "bzip2", "liblzma", "zstd")))
            options += ["-A", "x64", f"-DCMAKE_TOOLCHAIN_FILE={vcpkg}/scripts/buildsystems/vcpkg.cmake",
                        "-DVCPKG_TARGET_TRIPLET=x64-windows-static", "-DMSVC_USE_STATIC_CRT=ON",
                        "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded", "-DCMAKE_POLICY_DEFAULT_CMP0091=NEW"]
        else:
            folder = pathlib.Path("/usr/lib") / subprocess.run(["gcc", "-print-multiarch"], capture_output=True, text=True).stdout.strip()
            for option, name in (("ZLIB_LIBRARY", "z"), ("BZIP2_LIBRARIES", "bz2"), ("BZIP2_LIBRARY_RELEASE", "bz2"),
                                 ("LIBLZMA_LIBRARY", "lzma"), ("ZSTD_LIBRARY", "zstd")):
                options.append(f"-D{option}={folder}/lib{name}.a")
        run("cmake", "-S", source, "-B", build, *options)
        run("cmake", "--build", build, "--config", "Release", "--target", "bsdtar", "--parallel")
        name = "bsdtar.exe" if windows else "bsdtar"
        found = next(p for p in build.rglob(name) if p.is_file())
        shutil.copy(found, out / name)
        if not windows:
            run("strip", out / name)
        shutil.copy(source / "COPYING", out / "libarchive.txt")
        run(out / name, "--version")
        text = subprocess.run([out / name, "--version"], capture_output=True, text=True, check=True).stdout
        for library in ("zlib", "bz2lib", "liblzma", "libzstd"):
            if library not in text:
                sys.exit(f"{library} is missing")


if __name__ == "__main__":
    main()
