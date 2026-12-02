"""make-manifest.sh, the release's manifest: what is new at length (NEWS_DIR) goes into it as the players read it.

    python3 -m unittest discover -s scripts/tests          (part of `make check`)
"""
import json, os, subprocess, tempfile, unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "make-manifest.sh")


class News(unittest.TestCase):
    def test_what_is_for_the_administrators_stays_out_and_so_does_the_colour_mark(self):
        with tempfile.TemporaryDirectory() as directory:
            installer = os.path.join(directory, "rustine-setup-9.9.9.exe")
            with open(installer, "wb") as f:
                f.write(b"MZ")
            news = os.path.join(directory, "news")
            os.mkdir(news)
            said = {
                "fr": "🚴 Des virages.\n🛠️ Une variable de plus pour le serveur.\n\n🔧 Corrigé : la caméra.\n",
                "en": "🛠️ Only for administrators.\n",
                "de": "🗺️ Neue Strecke.\n",
            }
            for lang, text in said.items():
                with open(os.path.join(news, f"{lang}.txt"), "w", encoding="utf-8") as f:
                    f.write(text)
            out = subprocess.run(
                ["sh", SCRIPT, "9.9.9", installer, "https://rustine.example.org/download/windows", "Des virages."],
                env={**os.environ, "NEWS_DIR": news},
                check=True, capture_output=True, text=True,
            ).stdout
        manifest = json.loads(out)
        self.assertEqual(manifest["news"]["fr"], "🚴 Des virages.\n🔧 Corrigé : la caméra.")
        # A language with nothing left for the players says nothing.
        self.assertNotIn("en", manifest["news"])
        self.assertEqual(manifest["news"]["de"], "\U0001f5fa Neue Strecke.")
        self.assertEqual(manifest["version"], "9.9.9")


if __name__ == "__main__":
    unittest.main()
