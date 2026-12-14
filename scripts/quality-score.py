"""Compare two quality-bench runs. Requires Pillow and NumPy."""
import csv
import hashlib
import sys
from pathlib import Path

import numpy as np
from PIL import Image


def cosine(a, b):
    denom = np.sqrt((a * a).sum() * (b * b).sum())
    return (a * b).sum() / denom if denom else float(np.array_equal(a, b))


def measure(source, render):
    # Average over character-sized regions before measuring. Raw pixel
    # differences would penalize every gap between the strokes.
    scores = []
    for width in (32, 96):
        size = (width, max(2, round(width * source.height / source.width)))
        a, b = [np.asarray(im.resize(size, Image.Resampling.BOX), dtype=float) / 255
                for im in (source, render)]
        scores.extend((cosine(a-a.mean(), b-b.mean()),
                       cosine(np.stack(np.gradient(a)), np.stack(np.gradient(b)))))
    return scores


def read(path):
    with Image.open(path) as im:
        im.load()
        if im.mode == 'RGBA':
            im = Image.alpha_composite(Image.new('RGBA', im.size, 'black'), im)
        return im.convert('L')


def compare(before, after):
    names = ['tone32','edge32','tone96','edge96']
    writer = csv.writer(sys.stdout)
    writer.writerow(['sample','changed']+[f'{side}_{key}' for side in ('before','after') for key in names])
    hashes = set()
    for i in range(1,101):
        key = f'{i:03}'
        source, other = [read(d/f'source-{key}.png') for d in (before,after)]
        assert source.size == other.size and source.tobytes() == other.tobytes(), key
        hashes.add(hashlib.sha256(source.tobytes()).digest())
        a,b = [read(d/f'render-{key}.png') for d in (before,after)]
        assert a.size == b.size and a.getextrema()[0] != a.getextrema()[1] and b.getextrema()[0] != b.getextrema()[1], key
        writer.writerow([key, int(a.tobytes()!=b.tobytes()),*measure(source,a),*measure(source,b)])
    print(len(hashes),'distinct grayscale inputs',file=sys.stderr)


if __name__ == '__main__':
    compare(*map(Path,sys.argv[1:]))
