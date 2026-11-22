"""The poster artboards as plain pages a browser draws, and their pictures'
resolution.

  python3 render.py html PROJECT FONTS OUT BOARD... [--image ID=PATH]...
      Writes OUT/BOARD.html for each board (`Voyage-01-Selva`,
      `Main-en`…): its markup with the canvas's holes filled from the
      defaults of its tweaks, its fonts from FONTS (Archivo's variable
      `Archivo.ttf`, `Ubuntu-Regular.ttf`, `-Medium` and `-Bold`), its
      pictures copied into OUT/img (images.json beside PROJECT says which
      file each `/_blob/<id>` is; --image puts another file in its place,
      a finer relief for print). render.mjs then draws them.
  python3 render.py dpi DPI PNG...
      Says in each PNG how many pixels make an inch (its pHYs), so that
      it prints at its size.
"""
import html
import json
import os
import re
import shutil
import struct
import sys
import zlib

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))

FONTS_CSS = """
@font-face { font-family: Archivo; src: url("fonts/Archivo.ttf") format("truetype");
  font-weight: 100 900; font-stretch: 62% 125%; font-style: normal; }
@font-face { font-family: Ubuntu; src: url("fonts/Ubuntu-Regular.ttf") format("truetype"); font-weight: 400; }
@font-face { font-family: Ubuntu; src: url("fonts/Ubuntu-Medium.ttf") format("truetype"); font-weight: 500; }
@font-face { font-family: Ubuntu; src: url("fonts/Ubuntu-Bold.ttf") format("truetype"); font-weight: 700; }
"""

PAGE = """<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<title>{title}</title>
<style>{fonts}</style>
{helmet}
</head>
<body>
<div id="root"></div>
<script>
class DCLogic {{ constructor(props) {{ this.props = props; }} }}
{component}
const vals = new Component({props}).renderVals();
const lookup = (path) => path.split(".").reduce((o, k) => (o == null ? o : o[k]), vals);
const escape = (v) => String(v).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/"/g, "&quot;");
const markup = {markup};
document.getElementById("root").outerHTML = markup.replace(/\\{{\\{{\\s*([\\w.$]+)\\s*\\}}\\}}/g, (_, k) => escape(lookup(k) ?? ""));
document.body.dataset.size = JSON.stringify({size});
</script>
</body>
</html>
"""


def board_page(text, images):
    def blob(m):
        name = images[m.group(1)]
        return "img/" + os.path.basename(name)

    text = re.sub(r"/_blob/([0-9a-f]{32})", blob, text)
    lang = re.search(r'<html lang="(\w+)">', text).group(1)
    title = re.search(r"<title>(.*?)</title>", text, re.S).group(1)
    helmet = re.search(r"<helmet>(.*?)</helmet>", text, re.S).group(1)
    helmet = re.sub(r'<link rel="stylesheet" href="https://fonts\.googleapis\.com[^>]*>\s*', "", helmet)
    markup = re.search(r"</helmet>(.*?)</x-dc>", text, re.S).group(1).strip()
    m = re.search(r"<script type=\"text/x-dc\" data-dc-script data-props='(.*?)'>(.*?)</script>", text, re.S)
    declared = json.loads(m.group(1))
    props = {k: v["default"] for k, v in declared.items() if not k.startswith("$") and "default" in v}
    size = declared.get("$preview", {"width": 794, "height": 1123})
    return PAGE.format(
        lang=lang,
        title=title,
        fonts=FONTS_CSS,
        helmet=helmet.strip(),
        component=m.group(2).strip(),
        props=json.dumps(props, ensure_ascii=False),
        markup=json.dumps(markup, ensure_ascii=False).replace("</", "<\\/"),
        size=json.dumps(size),
    )


def write_html(project, fonts, out, boards, overrides):
    images = json.load(open(os.path.join(project, "..", "images.json")))
    images = {k: os.path.join(REPO, v) for k, v in images.items()}
    images.update(overrides)
    os.makedirs(os.path.join(out, "img"), exist_ok=True)
    os.makedirs(os.path.join(out, "fonts"), exist_ok=True)
    for name in ("Archivo.ttf", "Ubuntu-Regular.ttf", "Ubuntu-Medium.ttf", "Ubuntu-Bold.ttf"):
        shutil.copy(os.path.join(fonts, name), os.path.join(out, "fonts", name))
    for board in boards:
        text = open(os.path.join(project, board + ".dc.html")).read()
        for key in set(re.findall(r"/_blob/([0-9a-f]{32})", text)):
            shutil.copy(images[key], os.path.join(out, "img", os.path.basename(images[key])))
        with open(os.path.join(out, board + ".html"), "w") as f:
            f.write(board_page(text, images))
        print("page", board)


def set_dpi(path, dpi):
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    per_metre = round(dpi / 0.0254)
    body = b"pHYs" + struct.pack(">IIB", per_metre, per_metre, 1)
    chunk = struct.pack(">I", 9) + body + struct.pack(">I", zlib.crc32(body))
    out, pos = [data[:8]], 8
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        kind = data[pos + 4 : pos + 8]
        end = pos + 12 + length
        if kind != b"pHYs":
            out.append(data[pos:end])
        if kind == b"IHDR":
            out.append(chunk)
        pos = end
    # A new file in its place: the browser's may belong to another user.
    with open(path + ".tmp", "wb") as f:
        f.write(b"".join(out))
    os.replace(path + ".tmp", path)


if __name__ == "__main__":
    if sys.argv[1] == "html":
        args, overrides = [], {}
        rest = iter(sys.argv[2:])
        for a in rest:
            if a == "--image":
                key, path = next(rest).split("=", 1)
                overrides[key] = path
            else:
                args.append(a)
        project, fonts, out, *boards = args
        write_html(project, fonts, out, boards, overrides)
    elif sys.argv[1] == "dpi":
        for p in sys.argv[3:]:
            set_dpi(p, int(sys.argv[2]))
    else:
        sys.exit(__doc__)
