"""The velodrome's poster (K): writes its artboard to the path given.

Usage: python3 velodrome-poster.py OUT.dc.html
The English copy is english.py's, like every other poster's.
"""
import importlib.util, os, sys
spec = importlib.util.spec_from_file_location('v', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'velodrome.py')); v = importlib.util.module_from_spec(spec); spec.loader.exec_module(v)
hz, out, riders = v.scene()

sky = '''<polygon points="204,392 176,440.5 120,440.5 92,392 120,343.5 176,343.5" fill="#e9c46a"></polygon>
<polygon points="176,343.5 204,392 148,392" fill="#efd28a"></polygon>
<polygon points="520,372 548,356 590,352 622,362 648,372" fill="#fbf5ea"></polygon>
<polygon points="250,418 268,408 296,406 318,412 334,418" fill="#fbf5ea"></polygon>
<polygon points="0,438 70,408 150,428 250,384 330,410 420,352 500,394 560,376 640,404 720,370 794,392 794,472 0,472" fill="#b4c2b4"></polygon>
<polygon points="420,352 460,398 500,394" fill="#c7d2c4"></polygon>
<polygon points="250,384 280,420 330,410" fill="#c7d2c4"></polygon>
<polygon points="720,370 744,404 794,392" fill="#c7d2c4"></polygon>
<polygon points="360,472 400,440 470,404 520,384 560,398 620,428 690,452 760,472" fill="#93ad8b"></polygon>
<polygon points="470,404 500,430 520,384" fill="#a4bc98"></polygon>
<polyline class="road" points="452,470 548,454 470,446 552,434 486,424 548,412 512,402 528,392"></polyline>
<polygon points="0,472 0,452 60,440 130,452 210,436 300,458 360,450 420,472" fill="#86a678"></polygon>
<g fill="#5f8a5e"><polygon points="40,472 47,448 54,472"></polygon><polygon points="58,472 64,452 70,472"></polygon><polygon points="150,472 158,444 166,472"></polygon><polygon points="170,472 176,452 182,472"></polygon><polygon points="236,472 243,450 250,472"></polygon><polygon points="640,472 647,452 654,472"></polygon><polygon points="700,472 708,446 716,472"></polygon><polygon points="722,472 728,454 734,472"></polygon></g>'''

profile = v.profile_path()
patch = v.patch_path()
svg = '\n'.join([sky] + out + [g for _, g in sorted(riders, key=lambda t: -t[0])])

html = f'''<!doctype html>
<html lang="fr">
<head>
<meta charset="utf-8">
<title>Rustine · Le vélodrome</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Archivo:wdth,wght@62..125,100..900&amp;family=Ubuntu:wght@400;500;700&amp;display=swap">
<style>
body{{margin:0}}
a{{color:#e76f51}}a:hover{{color:#2b2d42}}
.road{{fill:none;stroke:#efe6d2;stroke-width:2;stroke-linejoin:round;opacity:.9}}
.wheel{{fill:none;stroke:#16171f;stroke-width:1.7}}
.frame{{fill:none;stroke:#2a9d8f;stroke-width:1.6;stroke-linejoin:round}}
.limb{{fill:none;stroke:#2b2d42;stroke-width:2.2;stroke-linecap:round;stroke-linejoin:round}}
.torso{{fill:none;stroke:#e76f51;stroke-width:5.5;stroke-linecap:round}}
.trace{{fill:none;stroke:#fbf5ea;stroke-width:4.5;stroke-linecap:round;stroke-linejoin:round}}
</style>
</helmet>
<div style="width: 794px; height: 1123px; position: relative; overflow: hidden; background: #f2e2c2; font-family: Ubuntu, 'Segoe UI', system-ui, sans-serif; color: #2b2d42">
<svg viewBox="0 0 794 960" width="794" height="960" style="position: absolute; left: 0; top: 0; display: block" role="img" aria-label="Le vélodrome de Rustine vu de haut : la piste de bois et ses virages relevés, la bande bleue, la tribune aux sièges de couleur, des sapins et des montagnes au loin, trois cyclistes en file sur la ligne droite.">
{svg}
</svg>
<div style="position: absolute; left: 56px; right: 56px; top: 28px; display: flex; flex-direction: column; align-items: center; gap: 36px; text-align: center">
<p style="margin: 0; font-size: 16px; font-weight: 500; letter-spacing: 0.24em; color: #2b2d42">RUSTINE · LISTENBOURG</p>
<h1 style="margin: 0; font-family: Archivo, 'Arial Narrow', sans-serif; font-stretch: 62%; font-weight: 900; font-size: 142px; line-height: 0.82; letter-spacing: 0.015em; color: #2b2d42"><span style="display: block">LE</span><span style="display: block">VÉLODROME</span></h1>
</div>
<div style="position: absolute; left: 0; right: 0; top: 960px; height: 163px; box-sizing: border-box; padding: 0 56px; background: #2b2d42; display: flex; align-items: center; gap: 28px">
<div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px">
<p style="margin: 0; font-family: Archivo, 'Arial Narrow', sans-serif; font-stretch: 75%; font-weight: 800; font-size: 32px; line-height: 1; letter-spacing: 0.02em; color: #fbf5ea">À LURENBERG</p>
<p style="margin: 0; font-size: 17px; color: #fbf5ea">S'échauffer, ou tourner entre copains</p>
<p style="margin: 0; font-size: 16px; color: #f2dcb3">250 m le tour · virages relevés à 42°</p>
</div>
<svg viewBox="0 0 300 56" width="200" height="56" preserveAspectRatio="none" aria-hidden="true"><path d="{profile}" fill="#e76f51"></path></svg>
<svg viewBox="0 0 256 256" width="84" height="84" style="flex: none; margin-bottom: 26px" aria-hidden="true"><rect x="12" y="12" width="232" height="232" rx="58" fill="#e76f51"></rect><rect x="50" y="50" width="156" height="156" rx="36" fill="#2b2d42"></rect><g transform="translate(68,68) scale(1.2)"><path class="trace" d="{patch}"></path><circle cx="50" cy="28" r="5" fill="#e76f51"></circle></g></svg>
<div style="position: absolute; right: 56px; bottom: 10px; display: flex; flex-direction: column; align-items: flex-end; color: #f4a261; line-height: 1.2"><p style="margin: 0; font-size: 13px; font-weight: 700; letter-spacing: 0.04em">rustine</p><p style="margin: 0; font-size: 12px">rustine.sw-servers.net</p></div>
</div>
</div>
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{{"$preview":{{"width":794,"height":1123}}}}'>
class Component extends DCLogic {{
  renderVals() {{
    return {{}};
  }}
}}
</script>
</body>
</html>
'''
open(sys.argv[1], 'w').write(html)
print(len(html), 'bytes')
