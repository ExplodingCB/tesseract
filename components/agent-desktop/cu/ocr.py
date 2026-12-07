"""Find text in a screenshot with tesseract (for apps with no accessibility)."""
import csv
import io
import subprocess


def find(png, query):
    """Center (x, y) of the best on-screen match for query, or None."""
    p = subprocess.run(["tesseract", "stdin", "stdout", "--psm", "11", "tsv"],
                       input=png, capture_output=True, timeout=30)
    if p.returncode != 0:
        return None
    rows = [r for r in csv.DictReader(io.StringIO(p.stdout.decode(errors="replace")), delimiter="\t")
            if r.get("text", "").strip() and float(r.get("conf", -1)) > 30]
    words = query.lower().split()
    if not words:
        return None
    best = None
    for i in range(len(rows)):
        seq = rows[i:i + len(words)]
        if len(seq) < len(words):
            break
        got = [r["text"].lower().strip(".,:;!?()[]") for r in seq]
        if got == words or (len(words) == 1 and words[0] in got[0]):
            x0 = min(int(r["left"]) for r in seq)
            y0 = min(int(r["top"]) for r in seq)
            x1 = max(int(r["left"]) + int(r["width"]) for r in seq)
            y1 = max(int(r["top"]) + int(r["height"]) for r in seq)
            exact = got == words
            if best is None or (exact and not best[0]):
                best = (exact, ((x0 + x1) / 2, (y0 + y1) / 2))
    return best[1] if best else None


def lines(png, min_conf=30):
    """Text lines in a screenshot with their centers, in the screenshot's pixels:
    [(text, x, y)], top to bottom. Auto page segmentation on a smooth 2x upscale
    reads small UI text (chart axes, canvas tooltips) far better than sparse mode."""
    import io as _io
    from PIL import Image
    im = Image.open(_io.BytesIO(png)).convert("L")
    big = im.resize((im.width * 2, im.height * 2), Image.LANCZOS)
    buf = _io.BytesIO(); big.save(buf, "PNG")
    p = subprocess.run(["tesseract", "stdin", "stdout", "--psm", "3", "tsv"],
                       input=buf.getvalue(), capture_output=True, timeout=90)
    if p.returncode != 0:
        return []
    groups = {}
    for r in csv.DictReader(io.StringIO(p.stdout.decode(errors="replace")), delimiter="\t", quoting=csv.QUOTE_NONE):
        t = (r.get("text") or "").strip()
        try:
            conf = float(r.get("conf", -1))
        except ValueError:
            continue
        if not t or conf < min_conf:
            continue
        x, y, w, h = (int(r[k]) for k in ("left", "top", "width", "height"))
        key = (r["block_num"], r["par_num"], r["line_num"])
        groups.setdefault(key, []).append((t, x, y, w, h))
    out = []
    for words in groups.values():
        words.sort(key=lambda v: v[1])
        # Split where words sit far apart (axis labels, table cells): each keeps its own position.
        runs, cur = [], [words[0]]
        for prev, wd in zip(words, words[1:]):
            gap = wd[1] - (prev[1] + prev[3])
            if gap > 1.2 * max(prev[4], wd[4]):
                runs.append(cur); cur = []
            cur.append(wd)
        runs.append(cur)
        for run in runs:
            x0, x1 = min(v[1] for v in run), max(v[1] + v[3] for v in run)
            y0, y1 = min(v[2] for v in run), max(v[2] + v[4] for v in run)
            out.append((" ".join(v[0] for v in run), round((x0 + x1) / 4), round((y0 + y1) / 4)))
    return sorted(out, key=lambda t: (t[2] // 10, t[1]))
