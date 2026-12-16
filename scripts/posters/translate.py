"""Copies of the poster artboards in another language: NAME.dc.html ->
NAME-LANG.dc.html.

Usage: python3 translate.py LANG assets/posters/project crates/game/src/lap_board.rs
LANG is en (every board) or de (what the website shows: the travel
posters, and the Col du Lurenberg's three: Main, Topo, Ftp). Every French string is replaced by its translation (the website's
and the game's own texts where they exist); a string that is not found is
an error, so a change to a French artboard shows up here. The lap board's
lights are written again for what the game shows in English ("LAPS 3"),
from lap_board.rs' own font."""
import re, sys, os

LANG, PROJECT, GLYPHS_SRC = sys.argv[1], sys.argv[2], sys.argv[3]

def glyphs():
    src = open(GLYPHS_SRC).read()
    out = {}
    for m in re.finditer(r"'(.)' => \[\s*((?:\"[.#]{5}\",\s*){7})\]", src):
        out[m.group(1)] = re.findall(r'"([.#]{5})"', m.group(2))
    return out

def lit_dots(text, columns=41):
    g = glyphs()
    letters = list(text.upper())
    wide = len(letters) * 6 - 1
    first = (columns - wide) // 2
    on = []
    for n, c in enumerate(letters):
        for row, line in enumerate(g.get(c, ['.....'] * 7)):
            for col, ch in enumerate(line):
                if ch == '#':
                    on.append((first + n * 6 + col, row))
    return on

OPEN = 'Open-source indoor cycling game'
TAG = 'Indoor cycling, only prettier.'

def kicker(n):
    return [(f'LES PARCOURS DE RUSTINE · N° {n}', f'THE ROUTES OF RUSTINE · NO. {n}'),
            (f'<title>Rustine · N° {n} ·', f'<title>Rustine · No. {n} ·')]

def climb(fr_km, m):
    return [(f'{fr_km} km · {m} m de dénivelé', f'{fr_km.replace(",", ".")} km · {m} m of climbing')]

T_EN = {
 'Voyage-01-Selva': kicker('01') + climb('43,8', 513) + [
    ('font-size: 165px; line-height: 0.82', 'font-size: 158px; line-height: 0.82'),
    ('<span style="display: block">PORT DE</span>', '<span style="display: block">EL PORT DE</span>'),
    ('Port de la Selva</title>', 'El Port de la Selva</title>'),
    ('>LA CÔTE CATALANE<', '>THE CATALAN COAST<'),
    ('De Llançà au Port de la Selva', 'From Llançà to El Port de la Selva')],
 'Voyage-02-Cretes': kicker('02') + climb('16,7', 194) + [
    ('>LES COTEAUX DE LA SEINE<', '>ABOVE THE SEINE<'),
    ('La Roche-Guyon et Haute-Isle', 'La Roche-Guyon and Haute-Isle')],
 'Voyage-03-Montgri': kicker('03') + climb('21,8', 344) + [
    (">L'ESTARTIT ET LE MONTGRÍ<", ">ABOVE L'ESTARTIT<"),
    ('En partie sur les chemins', 'Partly on tracks')],
 'Voyage-04-Montgo': kicker('04') + climb('4,1', 120) + [
    (">L'ESCALA ET SA CALA<", ">L'ESCALA AND ITS CALA<"),
    ('Une montée au-dessus de la mer', 'A climb above the sea')],
 'Voyage-05-Viosne': kicker('05') + climb('21,9', 288) + [
    ('font-size: 158px; line-height: 0.82', 'font-size: 150px; line-height: 0.82'),
    ('<span style="display: block">VALLÉE DE</span><span style="display: block">LA VIOSNE</span>',
     '<span style="display: block">THE VIOSNE</span><span style="display: block">VALLEY</span>'),
    ('Vallée de la Viosne</title>', 'The Viosne valley</title>'),
    (">D'OSNY À CHARS<", '>FROM OSNY TO CHARS<'),
    ('De village en village, dans le Vexin', 'Village after village, in the Vexin')],
 'Voyage-06-Andelys': kicker('06') + climb('25,4', 322) + [
    ('>AU BORD DE LA SEINE<', '>BY THE SEINE<'),
    ('Une boucle, de la rivière aux coteaux', 'A loop, from the river up to the slopes')],
 'Voyage-07-Conflans': kicker('07') + climb('25,3', 128) + [
    ('>LES BORDS DE SEINE<', '>ALONG THE SEINE<'),
    ("Ses ponts et ses péniches, jusqu'à ", 'Its bridges and barges, down to ')],
 'Voyage-08-Cesar': kicker('08') + climb('30,7', 316) + [
    ('>LA VOIE ROMAINE<', '>THE ROMAN ROAD<'),
    ('À travers le plateau du Vexin', 'Across the Vexin plateau')],
 'Voyage-09-Lac': kicker('09') + climb('2,2', 12) + [
    ('<span style="display: block">LE TOUR</span><span style="display: block">DU LAC</span>',
     '<span style="display: block">ROUND</span><span style="display: block">THE LAKE</span>'),
    ('Le tour du lac</title>', 'Round the lake</title>'),
    ('Un petit tour en gravel autour du lac', 'A short gravel ride round the lake')],
 'Voyage-10-Fluvia': kicker('10') + climb('19,4', 65) + [
    ('font-size: 172px; line-height: 0.82', 'font-size: 156px; line-height: 0.82'),
    ('>LE FLUVIÀ</h1>', '>THE FLUVIÀ</h1>'),
    ('Le Fluvià</title>', 'The Fluvià</title>'),
    ('>SUR LA DIGUE, EN GRAVEL<', '>GRAVEL ON THE DYKE<'),
    ("De L'Escala à Sant Pere Pescador", "From L'Escala to Sant Pere Pescador")],
 'Voyage-11-RocheGuyon': kicker('11') + climb('38,3', 203) + [
    ('>LA VALLÉE DE LA SEINE<', '>THE SEINE VALLEY<'),
    ('De La Roche-Guyon aux Andelys', 'From La Roche-Guyon to Les Andelys')],
 'Voyage-12-CoteFleurie': kicker('12') + climb('39,2', 229) + [
    (">D'OUISTREHAM À TROUVILLE<", '>THE NORMANDY COAST<'),
    ('Entre la mer et les coteaux', 'From Ouistreham to Trouville')],
 'Voyage-13-DolceVia': kicker('13') + climb('20,0', 214) + [
    ('>DU CHEYLARD À LAMASTRE<', '>LE CHEYLARD TO LAMASTRE<'),
    ('Sur une ancienne voie ferrée', 'Along an old railway line')],
 'Voyage-14-Annecy': kicker('14') + climb('37,6', 249) + [
    ('<span style="display: block">LE LAC</span><span style="display: block">D’ANNECY</span>',
     '<span style="display: block">LAKE</span><span style="display: block">ANNECY</span>'),
    ('Le Lac d’Annecy</title>', 'Lake Annecy</title>'),
    ('>LE TOUR DU LAC<', '>ROUND THE LAKE<'),
    ('Entre les montagnes et l’eau turquoise', 'Mountains and turquoise water')],
 'Voyage-15-Astreinte': kicker('15') + climb('11,3', 98) + [
    ('>LA BOUCLE D’ASTREINTE<', '>THE ON-CALL LOOP<'),
    ('Jamais loin de la maison', 'Never far from home')],
 'Voyage-16-Troisfontaines': kicker('16') + climb('32,6', 248) + [
    ('>AU PAYS DE SARREBOURG<', '>AROUND SARREBOURG<'),
    ('Une boucle au pied des Vosges', 'A loop at the foot of the Vosges')],
 'Velodrome': [
    ('LES ROUTES DU LISTENBOURG · N° 1', 'THE ROADS OF LISTENBOURG · NO. 1'),
    ('Rustine · Le vélodrome</title>', 'Rustine · The velodrome</title>'),
    ('font-size: 142px; line-height: 0.82', 'font-size: 140px; line-height: 0.82'),
    ('<span style="display: block">LE</span><span style="display: block">VÉLODROME</span>',
     '<span style="display: block">THE</span><span style="display: block">VELODROME</span>'),
    ('>À LURENBERG<', '>IN LURENBERG<'),
    ("S'échauffer, ou tourner entre copains", 'Warm up, or go round with your friends'),
    ('250 m le tour · virages relevés à 42°', '250 m a lap · bends banked at 42°'),
    ('aria-label="Le vélodrome de Rustine vu de haut : la piste de bois et ses virages relevés, la bande bleue, la tribune aux sièges de couleur, des sapins et des montagnes au loin, trois cyclistes en file sur la ligne droite."',
     'aria-label="Rustine\'s velodrome seen from above: the wooden track and its banked bends, the blue band, the stand with its coloured seats, fir trees and mountains in the distance, three riders in a line on the straight."')],
 'Listenbourg-02-Lurenberg': [
    ('LES ROUTES DU LISTENBOURG · N° 2', 'THE ROADS OF LISTENBOURG · NO. 2'),
    ('Rustine · Les routes du Listenbourg · N° 2 · Le Col du Lurenberg</title>',
     'Rustine · The roads of Listenbourg · No. 2 · The Col du Lurenberg</title>'),
    ('>DE LURENBACH AU COL<', '>FROM LURENBACH TO THE PASS<'),
    ('Vingt-cinq kilomètres à 5 %, en lacets', 'Twenty-five kilometres at 5 %, in hairpins'),
    ('25,0 km · 1 235 m de dénivelé', '25.0 km · 1,235 m of climbing')],
 'Listenbourg-03-Firn': [
    ('LES ROUTES DU LISTENBOURG · N° 3', 'THE ROADS OF LISTENBOURG · NO. 3'),
    ('Rustine · Les routes du Listenbourg · N° 3 · Le Col du Firn</title>',
     'Rustine · The roads of Listenbourg · No. 3 · The Col du Firn</title>'),
    ('>JUSQU’AU GLACIER<', '>UP TO THE GLACIER<'),
    ('De Lärchenwald au refuge du Firnenhorn, le long d’un lac turquoise',
     'From Lärchenwald to the Firnenhorn refuge, past a turquoise lake'),
    ('15,9 km · 1 055 m de dénivelé', '15.9 km · 1,055 m of climbing')],
 'Listenbourg-04-Erg': [
    ('LES ROUTES DU LISTENBOURG · N° 4', 'THE ROADS OF LISTENBOURG · NO. 4'),
    ('Rustine · Les routes du Listenbourg · N° 4 · Le Grand Erg</title>',
     'Rustine · The roads of Listenbourg · No. 4 · The Grand Erg</title>'),
    ('>DES DUNES AUX TABLES<', '>DUNES AND MESAS<'),
    ('De l’oasis de Palmenau aux Tables de Rotfels, à travers les dunes',
     'From the oasis of Palmenau across the dunes to the Tables de Rotfels'),
    ('28,3 km · 426 m de dénivelé', '28.3 km · 426 m of climbing')],
 'Listenbourg-05-Glutberg': [
    ('LES ROUTES DU LISTENBOURG · N° 5', 'THE ROADS OF LISTENBOURG · NO. 5'),
    ('Rustine · Les routes du Listenbourg · N° 5 · Le Glutberg</title>',
     'Rustine · The roads of Listenbourg · No. 5 · The Glutberg</title>'),
    ('>JUSQU’AU CRATÈRE<', '>UP TO THE CRATER<'),
    ('D’Aschenbach et ses vignes au cratère du Glutberg et son lac de lave',
     'From Aschenbach and its vines to the Glutberg’s crater and its lava lake'),
    ('19,8 km · 1 094 m de dénivelé', '19.8 km · 1,094 m of climbing')],
 'Listenbourg-06-Lumen': [
    ('LES ROUTES DU LISTENBOURG · N° 6', 'THE ROADS OF LISTENBOURG · NO. 6'),
    ('Rustine · Les routes du Listenbourg · N° 6 · La Voie céleste</title>',
     'Rustine · The roads of Listenbourg · No. 6 · La Voie céleste</title>'),
    ('>LUMENSTADT LA NUIT<', '>LUMENSTADT BY NIGHT<'),
    ('Une route dans le ciel, des faubourgs jusqu’au toit de la Tour Lumen',
     'A road in the sky, from the suburbs to the roof of the Tour Lumen'),
    ('22,0 km · 284 m de dénivelé', '22.0 km · 284 m of climbing')],
 'Listenbourg-Carte': [
    ('LES ROUTES DU LISTENBOURG · LA CARTE', 'THE ROADS OF LISTENBOURG · THE MAP'),
    ('Rustine · Les routes du Listenbourg · La carte</title>',
     'Rustine · The roads of Listenbourg · The map</title>'),
    ('>VÉLODROME<', '>VELODROME<'),
    ('>CINQ ROUTES, CINQ PAYS<', '>FIVE ROADS, FIVE LANDS<'),
    ('Du glacier du Firnenhorn aux dunes du Grand Erg, du volcan à la ville',
     'From the glacier to the dunes, from the volcano to the city'),
    ('111 km · 4 094 m de dénivelé', '111 km · 4,094 m of climbing')],
 'Main': [
    ('<title>Rustine · Le Col</title>', '<title>Rustine · The Col</title>'),
    ('LE HOME TRAINER, EN PLUS JOLI.', 'INDOOR CYCLING, ONLY PRETTIER.'),
    ('25 km de montée régulière à 5 % · Listenbourg', '25 km of steady climbing at 5 % · Listenbourg'),
    ("Jeu de vélo d'intérieur libre", OPEN),
    ('"options":["été","automne","hiver"],"default":"été"', '"options":["summer","autumn","winter"],"default":"summer"'),
    ("'été': {", "'summer': {"), ("'automne': {", "'autumn': {"), ("'hiver': {", "'winter': {"),
    ("ramps[this.props.season ?? 'été'] ?? ramps['été']", "ramps[this.props.season ?? 'summer'] ?? ramps['summer']")],
 'Nuit': [
    ('LE JOUR ET LA NUIT', 'DAY AND NIGHT'),
    ('>Le soleil<', '>The sun<'), ('>se couche.<', '>goes down.<'), ('>Pas toi.<', ">You don't.<"),
    ("Une journée entière en deux heures de selle : l'aube, le grand soleil, une averse et son arc-en-ciel, puis la nuit, ses fenêtres allumées et ses étoiles filantes.",
     'A whole day in two hours in the saddle: dawn, full sun, a shower and its rainbow, then the night, its lit windows and its shooting stars.'),
    ("Jeu de vélo d'intérieur libre", OPEN)],
 'Rustine': [
    ('/ʁys.tin/ · nom féminin', '/ʁys.tin/ · French, feminine noun'),
    ('Logiciel libre · GPL-3.0', 'Free software · GPL-3.0'),
    ("Petite pièce de caoutchouc que l'on colle sur une chambre à air crevée, pour repartir.",
     'A small rubber patch you stick on a punctured inner tube, to get going again.'),
    ("Jeu de vélo d'intérieur libre : ton home trainer, de vraies routes, et tes amis sur le même parcours.",
     'An open-source indoor cycling game: your smart trainer, real roads, and your friends on the same route.'),
    ('>De vraies routes<', '>Real roads<'),
    ('Une trace GPX et les données publiques : le relief, les maisons, les ponts, les cafés au bord de la route.',
     'A GPX track and public data: the relief, the houses, the bridges, the cafés by the road.'),
    ('>Ton home trainer<', '>Your smart trainer<'),
    ('Il suit la pente (Wahoo KICKR, tout appareil FTMS) ; les manettes Zwift Ride passent les vitesses.',
     'It follows the gradient (Wahoo KICKR, any FTMS device); the Zwift Ride controllers change gear.'),
    ('>À plusieurs<', '>Together<'),
    ('Roule avec tes amis, compare tes temps sur chaque parcours, envoie tes sorties à Strava.',
     'Ride with your friends, compare your times on every route, send your rides to Strava.'),
    ('>Un monde vivant<', '>A living world<'),
    ('Le jour, la nuit, la météo, les saisons ; des promeneurs, des animaux, des péniches sur les fleuves.',
     'Day and night, the weather, the seasons; walkers, animals, barges on the rivers.')],
 'Jaquette': [
    ('Ton home trainer, de vraies routes.', 'Your smart trainer, real roads.'),
    ("Rustine est un jeu de vélo d'intérieur libre. Branche ton home trainer, choisis une route de France ou d'Espagne, ses lacets, ses villages, ses ponts, et roule : seul, ou avec tes amis sur le même parcours.",
     'Rustine is an open-source indoor cycling game. Connect your smart trainer, pick a road in France or Spain, its hairpins, its villages, its bridges, and ride: alone, or with your friends on the same route.'),
    ('>Les coteaux de la Seine<', '>The slopes above the Seine<'),
    ('>La côte catalane<', '>The Catalan coast<'),
    ('>Le vélodrome<', '>The velodrome<'),
    ("De vraies routes de France et d'Espagne", 'Real roads in France and Spain'),
    ('La pente envoyée au home trainer', 'The gradient sent to your trainer'),
    ('24 vitesses virtuelles aux manettes Zwift Ride', '24 virtual gears on the Zwift Ride controllers'),
    ('Le jour, la nuit, la météo et les saisons', 'Day and night, the weather and the seasons'),
    ('Tes sorties sur Strava, ta FTP et tes zones', 'Your rides on Strava, your FTP and your zones'),
    ('Pour rouler : un home trainer connecté en Bluetooth (FTMS, Wahoo KICKR…) ou un capteur de puissance ; une ceinture cardio si tu veux.',
     'To ride: a Bluetooth smart trainer (FTMS, Wahoo KICKR…) or a power meter; a heart-rate strap if you like.'),
    ('Logiciel libre · GPL-3.0 · Linux · Windows', 'Free software · GPL-3.0 · Linux · Windows'),
    ('Le home trainer, en plus joli.', TAG),
    ("Jeu de vélo d'intérieur libre · Linux · Windows", OPEN + ' · Linux · Windows'),
    ('alt="Une route au pied d\'un coteau boisé aux couleurs d\'automne, la Seine au loin."',
     'alt="A road at the foot of a wooded slope in autumn colours, the Seine in the distance."'),
    ('alt="La route descend vers un village aux toits rouges au bord de la mer."',
     'alt="The road goes down to a village of red roofs by the sea."'),
    ('alt="Le vélodrome en plein air, vu d\'en haut."', 'alt="The open-air velodrome, seen from above."'),
    ('"Coteaux de la Seine"', '"Seine slopes"'), ("'Coteaux de la Seine'", "'Seine slopes'"),
    ('alt: "Un cycliste en low-poly sur une route de montagne qui serpente au-dessus du Port de la Selva."',
     'alt: "A low-poly cyclist on a mountain road winding above El Port de la Selva."'),
    ('alt: "Une route au pied d\'un coteau boisé aux couleurs d\'automne."', 'alt: "A road at the foot of a wooded slope in autumn colours."'),
    ('alt: "Une route en lacet au-dessus des toits rouges de L\'Escala, la mer au loin."', 'alt: "A winding road above the red roofs of L\'Escala, the sea in the distance."'),
    ('alt: "Une route qui tourne entre les arbres d\'automne vers un village du Vexin."', 'alt: "A road winding between autumn trees towards a village of the Vexin."')],
 'Capsule': [
    ('Le home trainer, en plus joli.', TAG),
    ("Jeu de vélo d'intérieur libre · Linux · Windows", OPEN + ' · Linux · Windows'),
    ("alt=\"Un cycliste en low-poly sur une route de montagne qui serpente au-dessus du Port de la Selva, les collines vertes dans la lumière de l'après-midi.\"",
     'alt="A low-poly cyclist on a mountain road winding above El Port de la Selva, green hills in the afternoon light."'),
    ('"options":["corail","encre","vert"],"default":"corail"', '"options":["coral","ink","green"],"default":"coral"'),
    ("'corail': {", "'coral': {"), ("'encre': {", "'ink': {"), ("'vert': {", "'green': {"),
    ("bands[this.props.bandeau ?? 'corail'] ?? bands['corail']", "bands[this.props.bandeau ?? 'coral'] ?? bands['coral']")],
 'Banniere': [
    ('Le home trainer, en plus joli.', TAG),
    ("Jeu de vélo d'intérieur libre", OPEN),
    ('Seine et Méditerranée', 'Seine and Mediterranean'), ('Vexin et Catalogne', 'Vexin and Catalonia'),
    ('alt: "Une route au pied d\'un coteau boisé aux couleurs d\'automne, la Seine au loin."', 'alt: "A road at the foot of a wooded slope in autumn colours, the Seine in the distance."'),
    ('alt: "Une route en lacet au-dessus des toits rouges de L\'Escala, la mer au loin."', 'alt: "A winding road above the red roofs of L\'Escala, the sea in the distance."'),
    ('alt: "Une route qui tourne entre les arbres d\'automne vers un village du Vexin."', 'alt: "A road winding between autumn trees towards a village of the Vexin."'),
    ('alt: "La route descend vers un village aux toits rouges au bord de la mer."', 'alt: "The road goes down to a village of red roofs by the sea."')],
 'Topo': [
    ('<title>Rustine · Carte du Col du Lurenberg</title>', '<title>Rustine · Map of the Col du Lurenberg</title>'),
    ('LES PARCOURS DE RUSTINE · LA CARTE', 'THE ROUTES OF RUSTINE · THE MAP'),
    ('1:25 000, imprimée en A4', '1:25,000, printed on A4'),
    ('1616 m · Refuge', '1616 m · Mountain hut'),
    ('Route L 7 : 25 km à 5 %, bornée à chaque kilomètre', 'Road L 7: 25 km at 5 %, a marker at every kilometre'),
    ('Courbes de niveau tous les 20 m', 'Contour lines every 20 m'),
    ('aria-label="La route du col, en lacets, de Lurenbach au Col du Lurenberg"', 'aria-label="The pass road, in hairpins, from Lurenbach to the Col du Lurenberg"'),
    ('aria-label="Nord"', 'aria-label="North"')],
 'Ftp': [
    ('<title>Rustine · Vingt minutes</title>', '<title>Rustine · Twenty minutes</title>'),
    ('LE TEST FTP DE RUSTINE', "RUSTINE'S FTP TEST"),
    ('<span style="display: block">minutes,</span><span style="display: block">le plus fort</span><span style="display: block">que tu peux</span><span style="display: block">tenir.</span>',
     '<span style="display: block">minutes,</span><span style="display: block">as hard as</span><span style="display: block">you can</span><span style="display: block">hold.</span>'),
    ("Le protocole d'Allen et Coggan · 65 minutes", "Allen and Coggan's protocol · 65 minutes"),
    ('>5 min à fond<', '>5 min all out<'),
    ('>LE TEST<', '>THE TEST<'),
    ('20 minutes, 105 % de ta FTP', '20 minutes at 105 % of your FTP'),
    ('Échauffement · 20 min', 'Warm-up · 20 min'),
    ('dont trois minutes à 100 tr/min', 'with three minutes at 100 rpm'),
    ('>10 min faciles<', '>10 min easy<'),
    ('>Retour au calme</span>', '>Cool-down</span>'),
    ('Ta FTP = 95 % de ta moyenne sur ces vingt minutes.', 'Your FTP = 95 % of your average over those twenty minutes.'),
    ("La puissance que tu peux tenir environ une heure. Elle découpe tes 7 zones, dont la couleur s'affiche sur tes watts pendant que tu roules.",
     'The power you can hold for about an hour. It sets your 7 zones, whose colour shows on your watts as you ride.'),
    ('>Récupération<', '>Recovery<'), ('>Seuil<', '>Thresh­old<'), ('>Anaérobie<', '>Anaerobic<'), ('>Neuromusculaire<', '>Neuromuscular<'),
    ('Sur le Col du Lurenberg · 25 km à 5 %', 'On the Col du Lurenberg · 25 km at 5 %'),
    ("aria-label=\"Les phases du test : vingt minutes d'échauffement avec trois accélérations, cinq minutes à fond, dix minutes faciles, vingt minutes au plus fort, dix minutes de retour au calme\"",
     'aria-label="The phases of the test: twenty minutes of warm-up with three spins, five minutes all out, ten easy minutes, twenty minutes as hard as you can, ten minutes of cool-down"')],
 'Tours': [
    ('Encore un tour.', 'One more lap.'),
    ('Sur chaque boucle, un portique au-dessus de la route compte tes tours. Ses lumières orange brillent de jour comme de nuit.',
     'On every loop, a gantry over the road counts your laps. Its orange lights glow by day as by night.')],
 'Photo': [
    ('LE MODE PHOTO', 'PHOTO MODE'),
    ('Fais-en une carte postale.', 'Make it a postcard.'),
    ("La caméra libre autour du cycliste, une vraie focale et sa profondeur de champ, l'heure, la météo et la saison de ton choix.",
     'A free camera around the rider, a real focal length and its depth of field, the time of day, the weather and the season of your choice.'),
    ('>Focale</span>', '>Focal length</span>'), ('>Ouverture</span> f/2,8', '>Aperture</span> f/2.8'),
    ('>Mise au point</span> sur le cycliste', '>Focus</span> on the rider'), ('>Taille</span>', '>Size</span>'),
    ('"options":["Les lacets","Le village"],"default":"Les lacets"', '"options":["The hairpins","The village"],"default":"The hairpins"'),
    ("'Les lacets': {", "'The hairpins': {"), ("'Le village': {", "'The village': {"),
    ("shots[this.props.capture ?? 'Les lacets'] ?? shots['Les lacets']", "shots[this.props.capture ?? 'The hairpins'] ?? shots['The hairpins']"),
    ('alt: "Un cycliste en low-poly dans un lacet du Col du Lurenberg, entre les sapins et les arbres d\'automne."',
     'alt: "A low-poly cyclist in a hairpin of the Col du Lurenberg, among fir trees and autumn trees."'),
    ('alt: "Un cycliste en low-poly entre les maisons blanches de Lurenbach, au pied du col."',
     'alt: "A low-poly cyclist between the white houses of Lurenbach, at the foot of the pass."')],
}


def kicker_de(n):
    return [(f'LES PARCOURS DE RUSTINE · N° {n}', f'DIE STRECKEN VON RUSTINE · NR. {n}'),
            (f'<title>Rustine · N° {n} ·', f'<title>Rustine · Nr. {n} ·')]


def climb_de(km, m):
    return [(f'{km} km · {m} m de dénivelé', f'{km} km · {m} Höhenmeter')]


BAND = 'line-height: 1; letter-spacing: 0.02em; color: #fbf5ea">'

T_DE = {
 'Listenbourg-02-Lurenberg': [
    ('LES ROUTES DU LISTENBOURG · N° 2', 'DIE STRASSEN VON LISTENBOURG · NR. 2'),
    ('Rustine · Les routes du Listenbourg · N° 2 · Le Col du Lurenberg</title>',
     'Rustine · Die Straßen von Listenbourg · Nr. 2 · Der Col du Lurenberg</title>'),
    ('>DE LURENBACH AU COL<', '>VON LURENBACH ZUM PASS<'),
    ('Vingt-cinq kilomètres à 5 %, en lacets', 'Fünfundzwanzig Kilometer mit 5 %, in Kehren'),
    ('25,0 km · 1 235 m de dénivelé', '25,0 km · 1.235 Höhenmeter')],
 'Listenbourg-03-Firn': [
    ('LES ROUTES DU LISTENBOURG · N° 3', 'DIE STRASSEN VON LISTENBOURG · NR. 3'),
    ('Rustine · Les routes du Listenbourg · N° 3 · Le Col du Firn</title>',
     'Rustine · Die Straßen von Listenbourg · Nr. 3 · Der Col du Firn</title>'),
    ('>JUSQU’AU GLACIER<', '>BIS ZUM GLETSCHER<'),
    ('De Lärchenwald au refuge du Firnenhorn, le long d’un lac turquoise',
     'Von Lärchenwald zur Firnenhorn-Hütte, an einem türkisfarbenen See vorbei'),
    ('15,9 km · 1 055 m de dénivelé', '15,9 km · 1.055 Höhenmeter')],
 'Listenbourg-04-Erg': [
    ('LES ROUTES DU LISTENBOURG · N° 4', 'DIE STRASSEN VON LISTENBOURG · NR. 4'),
    ('Rustine · Les routes du Listenbourg · N° 4 · Le Grand Erg</title>',
     'Rustine · Die Straßen von Listenbourg · Nr. 4 · Der Grand Erg</title>'),
    ('>DES DUNES AUX TABLES<', '>DÜNEN UND TAFELBERGE<'),
    ('De l’oasis de Palmenau aux Tables de Rotfels, à travers les dunes',
     'Von der Oase Palmenau durch die Dünen zu den Tables de Rotfels'),
    ('28,3 km · 426 m de dénivelé', '28,3 km · 426 Höhenmeter')],
 'Listenbourg-05-Glutberg': [
    ('LES ROUTES DU LISTENBOURG · N° 5', 'DIE STRASSEN VON LISTENBOURG · NR. 5'),
    ('Rustine · Les routes du Listenbourg · N° 5 · Le Glutberg</title>',
     'Rustine · Die Straßen von Listenbourg · Nr. 5 · Der Glutberg</title>'),
    ('>JUSQU’AU CRATÈRE<', '>BIS ZUM KRATER<'),
    ('D’Aschenbach et ses vignes au cratère du Glutberg et son lac de lave',
     'Von Aschenbach und seinen Reben zum Krater des Glutberg und seinem Lavasee'),
    ('19,8 km · 1 094 m de dénivelé', '19,8 km · 1.094 Höhenmeter')],
 'Listenbourg-06-Lumen': [
    ('LES ROUTES DU LISTENBOURG · N° 6', 'DIE STRASSEN VON LISTENBOURG · NR. 6'),
    ('Rustine · Les routes du Listenbourg · N° 6 · La Voie céleste</title>',
     'Rustine · Die Straßen von Listenbourg · Nr. 6 · La Voie céleste</title>'),
    ('>LUMENSTADT LA NUIT<', '>LUMENSTADT BEI NACHT<'),
    ('Une route dans le ciel, des faubourgs jusqu’au toit de la Tour Lumen',
     'Eine Straße im Himmel, von den Vororten bis aufs Dach der Tour Lumen'),
    ('22,0 km · 284 m de dénivelé', '22,0 km · 284 Höhenmeter')],
 'Listenbourg-Carte': [
    ('LES ROUTES DU LISTENBOURG · LA CARTE', 'DIE STRASSEN VON LISTENBOURG · DIE KARTE'),
    ('Rustine · Les routes du Listenbourg · La carte</title>',
     'Rustine · Die Straßen von Listenbourg · Die Karte</title>'),
    ('>VÉLODROME<', '>VELODROM<'),
    ('>CINQ ROUTES, CINQ PAYS<', '>FÜNF STRASSEN<'),
    ('Du glacier du Firnenhorn aux dunes du Grand Erg, du volcan à la ville',
     'Vom Gletscher zu den Dünen, vom Vulkan bis zur Stadt'),
    ('111 km · 4 094 m de dénivelé', '111 km · 4.094 Höhenmeter')],
 'Voyage-01-Selva': kicker_de('01') + climb_de('43,8', 513) + [
    ('font-size: 165px; line-height: 0.82', 'font-size: 158px; line-height: 0.82'),
    ('<span style="display: block">PORT DE</span>', '<span style="display: block">EL PORT DE</span>'),
    ('Port de la Selva</title>', 'El Port de la Selva</title>'),
    ('font-size: 36px; ' + BAND + 'LA CÔTE CATALANE<', 'font-size: 32px; ' + BAND + 'KATALANISCHE KÜSTE<'),
    ('De Llançà au Port de la Selva', 'Von Llançà nach El Port de la Selva')],
 'Voyage-02-Cretes': kicker_de('02') + climb_de('16,7', 194) + [
    ('>LES COTEAUX DE LA SEINE<', '>ÜBER DER SEINE<'),
    ('La Roche-Guyon et Haute-Isle', 'La Roche-Guyon und Haute-Isle')],
 'Voyage-03-Montgri': kicker_de('03') + climb_de('21,8', 344) + [
    (">L'ESTARTIT ET LE MONTGRÍ<", ">ÜBER L'ESTARTIT<"),
    ('En partie sur les chemins', 'Teils auf Feldwegen')],
 'Voyage-04-Montgo': kicker_de('04') + climb_de('4,1', 120) + [
    (">L'ESCALA ET SA CALA<", ">L'ESCALA UND IHRE CALA<"),
    ('Une montée au-dessus de la mer', 'Ein Anstieg über dem Meer')],
 'Voyage-05-Viosne': kicker_de('05') + climb_de('21,9', 288) + [
    ('font-size: 158px; line-height: 0.82', 'font-size: 150px; line-height: 0.82'),
    ('<span style="display: block">VALLÉE DE</span><span style="display: block">LA VIOSNE</span>',
     '<span style="display: block">DAS TAL</span><span style="display: block">DER VIOSNE</span>'),
    ('Vallée de la Viosne</title>', 'Das Tal der Viosne</title>'),
    ('font-size: 34px; ' + BAND + "D'OSNY À CHARS<", 'font-size: 32px; ' + BAND + 'VON OSNY NACH CHARS<'),
    ('De village en village, dans le Vexin', 'Von Dorf zu Dorf, im Vexin')],
 'Voyage-06-Andelys': kicker_de('06') + climb_de('25,4', 322) + [
    ('>AU BORD DE LA SEINE<', '>AN DER SEINE<'),
    ('Une boucle, de la rivière aux coteaux', 'Eine Runde, vom Fluss zu den Hängen')],
 'Voyage-07-Conflans': kicker_de('07') + climb_de('25,3', 128) + [
    ('>LES BORDS DE SEINE<', '>ENTLANG DER SEINE<'),
    ("Ses ponts et ses péniches, jusqu'à ", 'Ihre Brücken und Lastkähne, bis ')],
 'Voyage-08-Cesar': kicker_de('08') + climb_de('30,7', 316) + [
    ('>LA VOIE ROMAINE<', '>DIE RÖMERSTRASSE<'),
    ('À travers le plateau du Vexin', 'Quer über die Hochebene des Vexin')],
 'Voyage-09-Lac': kicker_de('09') + climb_de('2,2', 12) + [
    ('<span style="display: block">LE TOUR</span><span style="display: block">DU LAC</span>',
     '<span style="display: block">RUND UM</span><span style="display: block">DEN SEE</span>'),
    ('Le tour du lac</title>', 'Rund um den See</title>'),
    ('Un petit tour en gravel autour du lac', 'Eine kurze Gravel-Runde um den See')],
 'Voyage-10-Fluvia': kicker_de('10') + climb_de('19,4', 65) + [
    ('font-size: 172px; line-height: 0.82', 'font-size: 154px; line-height: 0.82'),
    ('>LE FLUVIÀ</h1>', '>DER FLUVIÀ</h1>'),
    ('Le Fluvià</title>', 'Der Fluvià</title>'),
    ('>SUR LA DIGUE, EN GRAVEL<', '>GRAVEL AUF DEM DEICH<'),
    ("De L'Escala à Sant Pere Pescador", "Von L'Escala nach Sant Pere Pescador")],
 'Voyage-11-RocheGuyon': kicker_de('11') + climb_de('38,3', 203) + [
    ('>LA VALLÉE DE LA SEINE<', '>DAS SEINETAL<'),
    ('De La Roche-Guyon aux Andelys', 'Von La Roche-Guyon nach Les Andelys')],
 'Voyage-12-CoteFleurie': kicker_de('12') + climb_de('39,2', 229) + [
    (">D'OUISTREHAM À TROUVILLE<", '>NORMANNISCHE KÜSTE<'),
    ('Entre la mer et les coteaux', 'Von Ouistreham nach Trouville')],
 'Voyage-13-DolceVia': kicker_de('13') + climb_de('20,0', 214) + [
    ('>DU CHEYLARD À LAMASTRE<', '>LE CHEYLARD – LAMASTRE<'),
    ('Sur une ancienne voie ferrée', 'Auf einer alten Bahntrasse')],
 'Voyage-14-Annecy': kicker_de('14') + climb_de('37,6', 249) + [
    ('<span style="display: block">LE LAC</span><span style="display: block">D’ANNECY</span>',
     '<span style="display: block">LAC</span><span style="display: block">D’ANNECY</span>'),
    ('Le Lac d’Annecy</title>', 'Lac d’Annecy</title>'),
    ('>LE TOUR DU LAC<', '>RUND UM DEN SEE<'),
    ('Entre les montagnes et l’eau turquoise', 'Berge und türkisblaues Wasser')],
 'Voyage-15-Astreinte': kicker_de('15') + climb_de('11,3', 98) + [
    ('>LA BOUCLE D’ASTREINTE<', '>DIE BEREITSCHAFTSRUNDE<'),
    ('Jamais loin de la maison', 'Nie weit von zu Hause')],
 'Voyage-16-Troisfontaines': kicker_de('16') + climb_de('32,6', 248) + [
    ('>AU PAYS DE SARREBOURG<', '>RUND UM SARREBOURG<'),
    ('Une boucle au pied des Vosges', 'Eine Runde am Fuß der Vogesen')],
}


NB, SHY = ' ', '­'

# The Col du Lurenberg's three, which the website shows in its FTP section.
T_DE.update({
 'Main': [
    ('<title>Rustine · Le Col</title>', '<title>Rustine · Der Pass</title>'),
    ('LE HOME TRAINER, EN PLUS JOLI.', 'ROLLENTRAINING, NUR SCHÖNER.'),
    ('25 km de montée régulière à 5 % · Listenbourg', '25 km gleichmäßiger Anstieg mit 5 % · Listenbourg'),
    ("Jeu de vélo d'intérieur libre", 'Freies Indoor-Cycling-Spiel'),
    ('"options":["été","automne","hiver"],"default":"été"', '"options":["Sommer","Herbst","Winter"],"default":"Sommer"'),
    ("'été': {", "'Sommer': {"), ("'automne': {", "'Herbst': {"), ("'hiver': {", "'Winter': {"),
    ("ramps[this.props.season ?? 'été'] ?? ramps['été']", "ramps[this.props.season ?? 'Sommer'] ?? ramps['Sommer']")],
 'Topo': [
    ('<title>Rustine · Carte du Col du Lurenberg</title>', '<title>Rustine · Karte des Col du Lurenberg</title>'),
    ('LES PARCOURS DE RUSTINE · LA CARTE', 'DIE STRECKEN VON RUSTINE · DIE KARTE'),
    ('1:25 000, imprimée en A4', '1:25.000, gedruckt auf A4'),
    ('1616 m · Refuge', '1616 m · Hütte'),
    ('Route L 7 : 25 km à 5 %, bornée à chaque kilomètre', 'Straße L 7: 25 km mit 5 %, jeder Kilometer markiert'),
    ('Courbes de niveau tous les 20 m', 'Höhenlinien alle 20 m'),
    ('aria-label="La route du col, en lacets, de Lurenbach au Col du Lurenberg"', 'aria-label="Die Passstraße in Kehren, von Lurenbach zum Col du Lurenberg"'),
    ('aria-label="Nord"', 'aria-label="Norden"')],
 'Ftp': [
    ('<title>Rustine · Vingt minutes</title>', '<title>Rustine · Zwanzig Minuten</title>'),
    ('LE TEST FTP DE RUSTINE', 'DER FTP-TEST VON RUSTINE'),
    ('<span style="display: block">minutes,</span><span style="display: block">le plus fort</span><span style="display: block">que tu peux</span><span style="display: block">tenir.</span>',
     '<span style="display: block">Minuten,</span><span style="display: block">so hart du</span><span style="display: block">halten</span><span style="display: block">kannst.</span>'),
    ("Le protocole d'Allen et Coggan · 65 minutes", 'Das Protokoll von Allen und Coggan · 65 Minuten'),
    (f'>5{NB}min à fond<', f'>5{NB}min Vollgas<'),
    ('>LE TEST<', '>DER TEST<'),
    (f'20 minutes, 105{NB}% de ta FTP', f'20 Minuten bei 105{NB}% deiner{NB}FTP'),
    (f'Échauffement · 20{NB}min', f'Aufwärmen · 20{NB}min'),
    ('dont trois minutes à 100 tr/min', 'davon drei Minuten mit 100 U/min'),
    ('>10 min faciles<', '>10 min locker<'),
    ('>Retour au calme</span>', '>Ausfahren</span>'),
    ('Ta FTP = 95 % de ta moyenne sur ces vingt minutes.', 'Deine FTP = 95 % deines Schnitts über diese zwanzig Minuten.'),
    ("La puissance que tu peux tenir environ une heure. Elle découpe tes 7 zones, dont la couleur s'affiche sur tes watts pendant que tu roules.",
     'Die Leistung, die du etwa eine Stunde halten kannst. Sie teilt deine 7 Zonen ein, deren Farbe beim Fahren auf deinen Watt erscheint.'),
    ('>Récupération<', '>Regeneration<'), ('>Endurance<', '>Grundlage<'), ('>Seuil<', f'>Schwel{SHY}le<'),
    ('>Anaérobie<', '>Anaerob<'), ('>Neuromusculaire<', '>Neuromuskulär<'),
    ('Sur le Col du Lurenberg · 25 km à 5 %', 'Am Col du Lurenberg · 25 km mit 5 %'),
    ("aria-label=\"Les phases du test : vingt minutes d'échauffement avec trois accélérations, cinq minutes à fond, dix minutes faciles, vingt minutes au plus fort, dix minutes de retour au calme\"",
     'aria-label="Die Phasen des Tests: zwanzig Minuten Aufwärmen mit drei schnellen Phasen, fünf Minuten Vollgas, zehn lockere Minuten, zwanzig Minuten so hart du kannst, zehn Minuten Ausfahren"')],
})

def tours_dots(s):
    on = lit_dots('LAPS 3')
    pos = lambda c, r: (26.75 + c * 15.5, 23.75 + r * 15.5)
    glow = ''.join('<circle cx="%g" cy="%g" r="10"></circle>' % pos(c, r) for c, r in on)
    lamp = ''.join('<circle cx="%g" cy="%g" r="5.6"></circle>' % pos(c, r) for c, r in on)
    s, n1 = re.subn(r'(<g fill="#ff9a3c" opacity="0.22">)(.*?)(</g>)', lambda m: m.group(1) + glow + m.group(3), s, count=1)
    s, n2 = re.subn(r'(<g fill="#ffb066">)(.*?)(</g>)', lambda m: m.group(1) + lamp + m.group(3), s, count=1)
    assert n1 == n2 == 1
    return s, len(on)

T = {'en': T_EN, 'de': T_DE}[LANG]
for name, pairs in T.items():
    s = open(os.path.join(PROJECT, name + '.dc.html')).read()
    for fr, tr in pairs:
        if s.count(fr) == 0:
            sys.exit(f'{name}: not found: {fr[:70]}')
        s = s.replace(fr, tr)
    s = s.replace('<html lang="fr">', f'<html lang="{LANG}">', 1)
    if name == 'Tours':
        s, n = tours_dots(s)
        print('Tours: LAPS 3 lights', n)
    open(os.path.join(PROJECT, f'{name}-{LANG}.dc.html'), 'w').write(s)
    print('ok', name, LANG)
