# NVIDIA DLSS: an additional permission

Rustine is free software, under the GNU General Public License, version 3
or (at your option) any later version: see [LICENSE](LICENSE).

NVIDIA DLSS is not free software. It is part of the NVIDIA DLSS SDK, which
NVIDIA licenses under its own terms (the "NVIDIA RTX SDKs License", in the
SDK and at <https://github.com/NVIDIA/DLSS/blob/v310.9.1/LICENSE.txt>). A game
built with this project's `dlss` feature links NVIDIA's library and is
distributed with NVIDIA's DLSS libraries beside it. The GPL alone does not
allow that combination to be conveyed; this permission does.

## Additional permission under GNU GPL version 3 section 7

If you modify this Program, or any covered work, by linking or combining
it with the NVIDIA DLSS SDK (or a modified version of that library),
containing parts covered by the terms of the NVIDIA RTX SDKs License, the
licensors of this Program grant you additional permission to convey the
resulting work.

Granted by Sébastien Wenske, copyright holder of Rustine, on 12 November
2026.

## What it does and does not change

- It covers the NVIDIA DLSS SDK and nothing else. Every other dependency
  of Rustine is, and has to be, compatible with the GPL (`about.toml`,
  `make notices`).
- Rustine's own code stays under the GPL, in every build. What the GPL
  asks of whoever distributes Rustine holds for all of it but NVIDIA's
  part: the source of the game, not of NVIDIA's libraries.
- NVIDIA's libraries stay under NVIDIA's licence. Whoever builds Rustine
  with DLSS accepts that licence themselves, and whoever passes such a
  build on has to follow it: among other things, DLSS is for systems with
  NVIDIA graphics cards, its libraries are passed on as they are, with
  NVIDIA's notices, and a game that uses it says so.
- As section 7 of the GPL says, anyone may remove this permission from
  their own copy or modified version of Rustine. A build without the
  `dlss` feature contains nothing of NVIDIA's and needs no permission.

"NVIDIA" and "DLSS" are trademarks of NVIDIA Corporation, which neither
sponsors nor endorses this project.
