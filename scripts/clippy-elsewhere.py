import os
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = {
    "x86_64-pc-windows-msvc": struct.pack("<HHIIIHH", 0x8664, 0, 0, 0, 0, 0, 0),
    "aarch64-apple-darwin": struct.pack("<8I", 0xFEEDFACF, 0x100000C, 0, 1, 0, 0, 0, 0),
}
VENDORED = "rasp-oxc-*", "rasp-oxlint"


def output_of(arguments):
    for before, argument in zip(["", *arguments], arguments, strict=False):
        if argument[:1] in "-/" and argument[1:3].lower() == "fo" and argument[3:]:
            return argument[3:]
        if argument[:1] in "-/" and argument[1:5].lower() == "out:":
            return argument[5:]
        if before in ("-o", "-Fo", "/Fo") or argument.endswith((".a", ".lib")):
            return argument
    return None


def compile_nothing(target, arguments):
    output = output_of(arguments)
    if output:
        path = Path(output)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(
            b"!<arch>\n" if path.suffix in (".a", ".lib") else TARGETS[target]
        )


def tools(folder, target):
    compiler = folder / ("cl" if "msvc" in target else "clang")
    compiler.write_text(
        f'#!/bin/sh\nexec "{sys.executable}" "{Path(__file__).resolve()}" --compile {target} "$@"\n',
        encoding="utf-8",
    )
    compiler.chmod(0o755)
    name = target.replace("-", "_")
    return {f"{tool}_{name}": str(compiler) for tool in ("CC", "CXX", "AR", "RANLIB")}


def lint(target):
    every = ["--workspace", "--all-targets"]
    every += [word for name in VENDORED for word in ("--exclude", name)]
    vendored = [word for name in VENDORED for word in ("-p", name)]
    folder = ROOT / "target" / "elsewhere" / target
    folder.mkdir(parents=True, exist_ok=True)
    environment = {**os.environ, "SDKROOT": str(folder), **tools(folder, target)}
    codes = [
        subprocess.run(
            ["cargo", "clippy", "--locked", "--keep-going", "--target", target]
            + [*packages, "--", "-D", "warnings"],
            env=environment,
            cwd=ROOT,
            check=False,
        ).returncode
        for packages in (every, vendored)
    ]
    if any(codes):
        print(f"clippy found something for {target}", file=sys.stderr)
    return any(codes)


def main():
    if sys.argv[1:2] == ["--compile"]:
        compile_nothing(sys.argv[2], sys.argv[3:])
        return 0
    refused = [target for target in sys.argv[1:] or TARGETS if lint(target)]
    return int(bool(refused))


if __name__ == "__main__":
    sys.exit(main())
