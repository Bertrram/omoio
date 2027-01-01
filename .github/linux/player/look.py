"""Finds words on the screen, as a player does: reads a picture of it and says
where the middle of the words is. Needs Pillow and tesseract.

look.py <picture> <words> [which]: "x y" of the words, the first of them or
number `which`, -1 for the lowest, and an end of 1 without them. Without words it says all it reads."""
import subprocess
import sys

from PIL import Image, ImageOps


def read(picture):
    grey = ImageOps.grayscale(Image.open(picture).convert("RGB"))
    wide, high = grey.size
    found = []
    # Omoio has light words on dark, and an emulator or a file window may not.
    # White words on a button in colour are only told from it as white.
    for way in (ImageOps.invert(grey), grey, grey.point(lambda light: 0 if light > 200 else 255)):
        way.resize((wide * 2, high * 2), Image.LANCZOS).save("/tmp/look.png")
        said = subprocess.run(["tesseract", "/tmp/look.png", "-", "--psm", "11", "tsv"], capture_output=True, text=True).stdout
        for line in said.splitlines()[1:]:
            parts = line.split("\t")
            if len(parts) == 12 and parts[11].strip():
                left, top, width, height = (int(part) // 2 for part in parts[6:10])
                found.append((parts[11].strip(), left, top, width, height))
    return found


words = read(sys.argv[1])
if len(sys.argv) < 3:
    print(" ".join(word for word, *_ in words))
    sys.exit()
wanted = sys.argv[2].split()
places = []
for at in range(len(words) - len(wanted) + 1):
    part = words[at:at + len(wanted)]
    level = all(abs(one[2] - part[0][2]) < 12 for one in part)
    if level and [one[0].strip(".,:|") for one in part] == wanted:
        left, right = part[0][1], part[-1][1] + part[-1][3]
        spot = ((left + right) // 2, part[0][2] + part[0][4] // 2)
        if all(abs(spot[0] - x) + abs(spot[1] - y) > 10 for x, y in places):
            places.append(spot)
places.sort(key=lambda spot: spot[1])
which = int(sys.argv[3]) if len(sys.argv) > 3 else 0
if not places or which >= len(places):
    sys.exit(1)
print(*places[which])
