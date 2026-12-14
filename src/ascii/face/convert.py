"""Run python3 convert.py lbpcascade_frontalface.xml to regenerate model.rs."""
import hashlib
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

url = "https://raw.githubusercontent.com/opencv/opencv/4.10.0/data/lbpcascades/lbpcascade_frontalface.xml"
xml = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(xml).hexdigest() != "6f5f20091b0d20311c929bcd8c927074e50bd0ac6424321016c679f43cf5ebcf":
    sys.exit(f"Expected {url}")

cascade = ET.fromstring(xml).find("cascade")
rects = [list(map(int, r.text.split())) for r in cascade.findall("features/_/rect")]
lines = [f"// Converted by convert.py from {url}", "// OpenCV, Apache-2.0. See studio/opencv-license.txt.", "&["]
for stage in cascade.find("stages"):
    threshold = float(stage.findtext("stageThreshold"))
    lines.append(f"    ({threshold:.8e}, &[")
    for tree in stage.find("weakClassifiers"):
        left, right, index, *mask = map(int, tree.findtext("internalNodes").split())
        assert (left, right, len(mask)) == (0, -1, 8)
        a, b = map(float, tree.findtext("leafValues").split())
        bits = ", ".join(f"0x{x & 0xffffffff:08x}" for x in mask)
        lines.append(f"        Stump {{ rect: {rects[index]}, mask: [{bits}], scores: [{a:.8e}, {b:.8e}] }},")
    lines.append("    ]),")
lines.append("]")
Path(__file__).with_name("model.rs").write_text("\n".join(lines) + "\n")
