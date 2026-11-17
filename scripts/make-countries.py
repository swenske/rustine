#!/usr/bin/env python3
"""Writes the countries a rider may say they are from, and their names.

The codes are ISO 3166-1's (Debian's `iso-codes`), and Kosovo's `XK`,
which ISO leaves out and everyone uses; the names are the Unicode CLDR's
(Babel, Debian's `python3-babel`), in the game's three languages. It
writes:

- `crates/net/src/countries.rs`, the codes, which the server accepts and
  nothing else;
- `crates/game/src/countries.rs`, the key of the catalogues that names
  each of them;
- the `[countries]` section of `crates/game/locales/{fr,en,de}.toml`,
  in place, or at the end of a catalogue that has none.

    python3 scripts/make-countries.py

The names' licence goes with the game's notices
(`crates/game/locales/COUNTRIES-LICENSE.txt`).
"""

import json
import re
from pathlib import Path

from babel import Locale

ROOT = Path(__file__).resolve().parent.parent
ISO = Path("/usr/share/iso-codes/json/iso_3166-1.json")
# Not in ISO 3166-1, in every list of countries all the same.
MORE = ["XK"]
LANGS = ["fr", "en", "de"]


def codes():
    listed = [entry["alpha_2"] for entry in json.loads(ISO.read_text())["3166-1"]]
    return sorted(set(listed) | set(MORE))


def net(all_codes):
    rows = "\n".join(f'    "{code}",' for code in all_codes)
    return f"""//! The countries a rider may say they are from: ISO 3166-1's codes, and
//! Kosovo's `XK`. Written by `scripts/make-countries.py`.

/// The codes, in alphabetical order.
pub const CODES: [&str; {len(all_codes)}] = [
{rows}
];

/// Whether `code` is one of them, as it is written there (`FR`).
pub fn is_country(code: &str) -> bool {{
    CODES.binary_search(&code).is_ok()
}}

#[cfg(test)]
mod tests {{
    use super::*;

    #[test]
    fn the_codes_are_sorted_and_known() {{
        assert!(CODES.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(is_country("FR") && is_country("XK"));
        assert!(!is_country("fr") && !is_country("XL") && !is_country(""));
    }}
}}
"""


def game(all_codes):
    rows = "\n".join(f'    ("{code}", "countries.{code}"),' for code in all_codes)
    return f"""//! The key of the catalogues that names each country of
//! `rustine_net::countries::CODES`, in the same order. Written by
//! `scripts/make-countries.py`.

pub const KEYS: [(&str, &str); {len(all_codes)}] = [
{rows}
];
"""


def section(lang, all_codes):
    names = Locale(lang).territories
    lines = ["[countries]"]
    for code in all_codes:
        lines.append(f"{code} = {json.dumps(names[code], ensure_ascii=False)}")
    return "\n".join(lines) + "\n"


def put(catalogue, text):
    old = catalogue.read_text()
    found = re.search(r"^\[countries\]\n(?:(?!\[).*\n?)*", old, flags=re.M)
    if found:
        rest = old[found.end() :]
        new = old[: found.start()] + text + ("\n" + rest if rest else "")
    else:
        new = old.rstrip("\n") + "\n\n" + text
    catalogue.write_text(new)


def main():
    all_codes = codes()
    (ROOT / "crates/net/src/countries.rs").write_text(net(all_codes))
    (ROOT / "crates/game/src/countries.rs").write_text(game(all_codes))
    for lang in LANGS:
        put(ROOT / f"crates/game/locales/{lang}.toml", section(lang, all_codes))
    print(f"{len(all_codes)} countries")


if __name__ == "__main__":
    main()
