"""Time the original Python programs against Imagnito's engine, on the same input.

    cargo build --release -p imagnito-core --example bench
    python tools/benchmark.py ORIGINALS

ORIGINALS is laid out as for golden.py. Every operation runs in a process of its own, so
its peak memory can be read from Windows. That's the peak of the whole process: input,
result, and for Python its interpreter and libraries too.
"""

import ctypes
import statistics
import subprocess
import sys
import time
import types
from ctypes import wintypes
from pathlib import Path

KEY = "correct horse battery staple"
RUST = Path(__file__).parent.parent / "target/release/examples/bench.exe"

# What to show, operation, folder, size, Python runs, Rust runs
CASES = [
    ("Encrypt a 2 MP picture", "encrypt-scramble", "ie", 2, 5, 25),
    ("Decrypt a 2 MP picture", "decrypt-scramble", "ie", 2, 5, 25),
    ("Encrypt a 12 MP picture", "encrypt-scramble", "ie", 12, 3, 15),
    ("Decrypt a 12 MP picture", "decrypt-scramble", "ie", 12, 3, 15),
    ("Hide 1,000 characters", "hide-steganos", "st", 1_000, 5, 25),
    ("Reveal 1,000 characters", "reveal-steganos", "st", 1_000, 5, 25),
    ("Hide 100,000 characters", "hide-steganos", "st", 100_000, 3, 25),
    ("Reveal 100,000 characters", "reveal-steganos", "st", 100_000, 3, 25),
    ("Create from 10,000 characters", "create-picit", "pi", 10_000, 5, 25),
    ("Read 10,000 characters", "read-picit", "pi", 10_000, 5, 25),
    ("Create from 1,000,000 characters", "create-picit", "pi", 1_000_000, 3, 15),
    ("Read 1,000,000 characters", "read-picit", "pi", 1_000_000, 3, 15),
]


class Counters(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
        (name, ctypes.c_size_t) for name in ("peak", "now", "a", "b", "c", "d", "pagefile", "peak_pagefile")
    ]


def run(command):
    """Median milliseconds, and peak memory in MB."""
    process = subprocess.Popen(command, stdout=subprocess.PIPE, text=True)
    out = process.communicate()[0]
    if process.returncode:
        raise SystemExit(f"failed: {command}")
    counters = Counters(cb=ctypes.sizeof(Counters))
    query = ctypes.WinDLL("kernel32").K32GetProcessMemoryInfo
    query.argtypes = [wintypes.HANDLE, ctypes.POINTER(Counters), wintypes.DWORD]
    if not query(int(process._handle), ctypes.byref(counters), counters.cb):
        raise ctypes.WinError()
    times = [float(line) for line in out.split()]
    return (statistics.median(times) if times else 0), counters.peak / 1e6


def child(folder, operation, size, runs):
    sys.path.insert(0, folder)
    from PIL import Image

    operation, kind = operation.split("-")
    # Repeats after 65,536 bytes, so preparing it takes no more memory than it holds.
    pattern = lambda n: (bytes((i * 7 + (i >> 8) * 13) & 255 for i in range(65536)) * (n // 65536 + 1))[:n]
    text = ("The quick brown fox jumps over the lazy dog. " * (size // 45 + 1))[:size]

    if kind == "scramble":
        import imgxor

        picture = Image.frombytes("RGB", (2000, size * 500), pattern(size * 3_000_000))
        work = {"encrypt": imgxor.encrypt_image, "decrypt": imgxor.decrypt_image}[operation]
        action = lambda: work(picture, KEY)
    elif kind == "steganos":
        sys.modules["steg_secret"] = types.SimpleNamespace(
            SIGNATURE_TEXT="Stand-In-Signature-For-Tests", PREFIX_TEXT="StandInPrefix"
        )
        import img_utils

        img_utils.utils.randint = lambda a, b: 0
        picture = Image.frombytes("RGB", (1600, 1250), pattern(6_000_000))
        hide = lambda: img_utils.hide_data(picture.copy(), text, KEY, (1, 1))
        if operation == "reveal":
            hidden = hide()

        def reveal():
            # What the Reveal button runs.
            img_utils.get_enc_tup(hidden)
            found = img_utils.utils.deciph(img_utils.extract_data(hidden), img_utils.utils.get_key(KEY))
            assert " ".join(found.split(" ")[1:-1]) == text

        action = hide if operation == "hide" else reveal
    else:
        import img_utils
        import utils

        key = utils.get_key(KEY)
        create = lambda: img_utils.hide_data(text, key, (1, 1, 0))
        if operation == "read":
            picture = create()

        def read():
            # What the Open button runs.
            img_utils.get_enc_tup(picture, KEY)
            found = utils.deciph(img_utils.extract_data(picture, key), key)
            assert " ".join(found.split(" ")[1:-1]) == text

        action = create if operation == "create" else read

    for _ in range(runs):
        started = time.perf_counter()
        action()
        print((time.perf_counter() - started) * 1000)


def show(value, unit):
    if unit == "ms" and value >= 1000:
        return f"{value / 1000:.2f} s"
    return f"{value:.2f} {unit}" if value < 10 else f"{value:,.0f} {unit}"


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    print("| Operation | Python | Imagnito | Faster | Python memory | Imagnito memory |")
    print("| --- | ---: | ---: | ---: | ---: | ---: |", flush=True)
    for name, operation, folder, size, slow, fast in CASES:
        python = [sys.executable, "-B", "-W", "ignore", __file__, "child", str(Path(sys.argv[1], folder))]
        old_time, old_peak = run([*python, operation, str(size), str(slow)])
        new_time, new_peak = run([str(RUST), operation, str(size), str(fast)])
        print(
            f"| {name} | {show(old_time, 'ms')} | {show(new_time, 'ms')} | {old_time / new_time:,.0f}× "
            f"| {show(old_peak, 'MB')} | {show(new_peak, 'MB')} |",
            flush=True,
        )


if __name__ == "__main__":
    if sys.argv[1] == "child":
        child(sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5]))
    else:
        main()
