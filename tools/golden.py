"""Make the test fixtures by running the original Python programs.

    python tools/golden.py ORIGINALS > crates/core/tests/fixtures/golden.txt

ORIGINALS holds a folder for each: ie (Image Encryptor), ie6 (its 6.0.0), st (Steganos),
pi (PicIt) and pi1 (its 1.2.3). Steganos runs with the stand-in signature below, never
the real one, because its pictures give the signature away.
"""

import hashlib
import subprocess
import sys
import types
from pathlib import Path

SIGNATURE, PREFIX = "Stand-In-Signature-For-Tests", "StandInPrefix"

TYPED = ["k", "hunter2", "correct horse battery staple", "clé ключ 鍵", "~!@#$%^&*()_+" * 25]
LISTED = ["[7]", "[1, 2, 3]", "[0,0,5]", "[255, 254, 1, 128, 77]", "[ 300,65535, 9 ]"]
KEYS = TYPED + LISTED
TEXTS = ["Hello, world!", "Two  spaces,\nnew lines\tand tabs ", "café à la crème", "The quick brown fox. " * 60]


def pattern(length):
    return bytes((i * 7 + (i >> 8) * 13) & 255 for i in range(length))


def emit(*fields):
    print("\t".join(f.encode().hex() if isinstance(f, str) and i in (1, 2) else str(f) for i, f in enumerate(fields)))


def sha(data):
    return hashlib.sha256(data).hexdigest()


def scramble(kind):
    import imgxor
    from PIL import Image

    for key in KEYS:
        for w, h in [(1, 1), (2, 3), (16, 9), (100, 75), (257, 131), (400, 300)]:
            source = Image.frombytes("RGB", (w, h), pattern(w * h * 3))
            result = imgxor.encrypt_image(source, key)
            assert imgxor.decrypt_image(result, key).tobytes() == source.tobytes()
            emit(kind, key, "", w, h, sha(result.tobytes()))


def steganos():
    sys.modules["steg_secret"] = types.SimpleNamespace(SIGNATURE_TEXT=SIGNATURE, PREFIX_TEXT=PREFIX)
    import img_utils
    from PIL import Image

    for key in KEYS:
        for text in TEXTS:
            for level, flags in enumerate([(0, 0), (1, 0), (1, 1)]):
                for orientation in (0, 1):
                    img_utils.utils.randint = lambda a, b: orientation
                    w, h = 97, 83
                    source = Image.frombytes("RGB", (w, h), pattern(w * h * 3))
                    try:
                        result = sha(img_utils.hide_data(source, text, key, flags).tobytes())
                    except OverflowError:
                        result = "too-long"
                    emit("steganos", key, text, w, h, level, orientation, result)


def picit(kind):
    import img_utils
    import utils

    for key in KEYS:
        if kind == "picit-old" and key not in ("hunter2", "clé ключ 鍵", "[255, 254, 1, 128, 77]"):
            continue
        for text in TEXTS:
            levels = [(1, 1, 0)] if kind == "picit" else [(0, 0, 0), (1, 0, 0), (1, 1, 0)]
            for level in levels:
                values = utils.get_key(key)
                if level[0] == 0 and max(values) > 255:
                    continue
                for orientation in (0, 1):
                    utils.randint = lambda a, b: orientation if b == 1 else 99
                    data = img_utils.hide_data(text, values, level)
                    raw = data.tobytes()
                    if kind == "picit":
                        emit(kind, key, text, orientation, data.width, sha(raw))
                    elif len(text) < 100:
                        emit(kind, key, text, sum(level), orientation, data.width, raw.hex())


if __name__ == "__main__":
    if len(sys.argv) == 3:
        sys.path.insert(0, sys.argv[1])
        kind = sys.argv[2]
        {"scramble": scramble, "scramble-6": scramble, "picit": picit, "picit-old": picit}.get(
            kind, lambda _: steganos()
        )(kind)
    else:
        print("# Made by tools/golden.py from the original Python programs.", flush=True)
        kinds = {"ie": "scramble", "ie6": "scramble-6", "st": "steganos", "pi": "picit", "pi1": "picit-old"}
        for folder, kind in kinds.items():
            subprocess.run([sys.executable, "-B", "-W", "ignore", __file__, str(Path(sys.argv[1], folder)), kind], check=True)
