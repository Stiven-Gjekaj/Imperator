# The sources and the licenses of the assets

Each asset has a license that agrees with the license of Imperator,
GPL-3.0-or-later.

| Asset | Source | License |
|---|---|---|
| `pieces/classic` | Colin M. L. Burnett, through the package `chess` 1.11.2 (python-chess). The original files are [on Wikimedia Commons](https://commons.wikimedia.org/wiki/Category:SVG_chess_pieces). | GPL-2.0-or-later, BSD-3-Clause, or GFDL-1.2-or-later. Imperator uses the GPL. |
| `pieces/print` | The chess symbols U+265A to U+265F of the font DejaVu Sans. `scripts/make_sets.py` changes them to SVG. | The license of the font: [fonts/DejaVuSans-LICENSE.txt](fonts/DejaVuSans-LICENSE.txt) |
| `pieces/legion` | Drawn for Imperator in `scripts/make_sets.py`. | GPL-3.0-or-later |
| `pieces/marble` | Drawn for Imperator in `scripts/make_sets.py`. | GPL-3.0-or-later |
| `boards.json` | `scripts/make_sets.py` gives the first six boards. They are for Imperator. `scripts/make_lichess.py` measures the colors of the other boards from the pictures of Lichess. | GPL-3.0-or-later for the first six boards, AGPL-3.0-or-later for the other boards |
| `fonts/DejaVuSans.ttf` | [DejaVu fonts](https://dejavu-fonts.github.io/), through the package `matplotlib` 3.10.6. The file has no change. | [fonts/DejaVuSans-LICENSE.txt](fonts/DejaVuSans-LICENSE.txt) |
| `sounds/wood`, `sounds/glass` | Computed for Imperator in `scripts/make_sounds.py`. | GPL-3.0-or-later |
| `portraits`, `opponents.json` | Drawn and written for Imperator in `scripts/make_portraits.py`. The persons are invented. | GPL-3.0-or-later |
| `icon` | Made from `logo.svg` in `scripts/make_icon.py`. | GPL-3.0-or-later |

## The files from Lichess

These files come from [lila](https://github.com/lichess-org/lila), the server
of Lichess, at the commit `f821455a3f04bf47ddf20845d6c79c9d10a106bf`.
The file `COPYING.md` of that commit gives the author and the license of each
file.
`scripts/make_lichess.py` copies the files and makes the changes.
Lichess does not make Imperator and does not approve it.

| Asset | Source in lila | Author | License | Change |
|---|---|---|---|---|
| `pieces/merida` | `public/piece/merida` | Armando Hernandez Marroquin | GPL-2.0-or-later | None |
| `pieces/mpchess` | `public/piece/mpchess` | [Maxime Chupin](https://github.com/chupinmaxime) | GPL-3.0-or-later | None |
| `pieces/mono` | `public/piece/mono` | Thibault Duplessis and [Colin M. L. Burnett](https://en.wikipedia.org/wiki/User:Cburnett) | GPL-2.0-or-later | One gray picture becomes a white piece and a black piece, each with a border. |
| `pieces/chessnut` | `public/piece/chessnut` | [Alexis Luengas](https://github.com/LexLuengas/chessnut-pieces) | [Apache-2.0](licenses/Apache-2.0.txt) | None |
| `pieces/letter` | `public/piece/letter` | [usolando](https://lichess.org/@/usolando) | [AGPL-3.0-or-later](licenses/AGPL-3.0.txt) | None |
| `pieces/pirouetti` | `public/piece/pirouetti` | [pirouetti](https://lichess.org/@/pirouetti) | [AGPL-3.0-or-later](licenses/AGPL-3.0.txt) | None |
| `pieces/pixel` | `public/piece/pixel` | therealqtpi | [AGPL-3.0-or-later](licenses/AGPL-3.0.txt) | None |
| `pieces/shapes` | `public/piece/shapes` | [flugsio](https://github.com/flugsio/chess_shapes) | [CC-BY-SA-4.0](licenses/CC-BY-SA-4.0.txt) | None |
| `pieces/rhosgfx` | `public/piece/rhosgfx` | [RhosGFX](https://rhosgfx.itch.io/) | [CC0-1.0](licenses/CC0-1.0.txt) | None |
| `pieces/fantasy`, `pieces/spatial`, `pieces/celtic` | `public/piece/fantasy`, `public/piece/spatial`, `public/piece/celtic` | [Maurizio Monge](https://github.com/maurimo/chess-art) | [MIT](licenses/MIT-chess-art.txt) | None |
| `pieces/kiwen-suwi` | `public/piece/kiwen-suwi` | [neverRare](https://github.com/neverRare) | [CC-BY-4.0](licenses/CC-BY-4.0.txt) | None |
| `pieces/firi` | `public/piece/firi` | [James Faure](https://github.com/jfaure/Firi-pieceset) | [CC-BY-4.0](licenses/CC-BY-4.0.txt) | None |
| `boards/` | `public/images/board` | The authors of lila and [pirouetti](https://lichess.org/@/pirouetti) | [AGPL-3.0-or-later](licenses/AGPL-3.0.txt) | `newspaper` is a PNG picture of the SVG file. The boards `blue`, `brown`, `green`, `ic`, `purple`, and `ncf-board` are only two colors in `boards.json`. The other pictures have no change. |
| `sounds/futuristic`, `sounds/nes`, `sounds/piano`, `sounds/sfx` | `public/sound` | [Enigmahack](https://github.com/Enigmahack) | [AGPL-3.0-or-later](licenses/AGPL-3.0.txt) | The sounds are WAV files with one channel and less volume. The script removes the silence at the end. |

## The programs, the models, and the data

Imperator downloads Maia-3, Stockfish, and the puzzles only after the person
agrees. They are not in the package.

| Part | Source | License |
|---|---|---|
| Maia-3 | [CSSLab](https://github.com/CSSLab/maia3) | [AGPL-3.0](licenses/AGPL-3.0.txt) |
| Stockfish | [The Stockfish developers](https://github.com/official-stockfish/Stockfish) | GPL-3.0-or-later |
| ONNX Runtime | [Microsoft](https://github.com/microsoft/onnxruntime). It is in the program. | MIT |
| The names of the openings | [lichess-org/chess-openings](https://github.com/lichess-org/chess-openings) | [CC0-1.0](licenses/CC0-1.0.txt) |
| The puzzles | [The Lichess puzzle database](https://database.lichess.org/#puzzles) | [CC0-1.0](licenses/CC0-1.0.txt) |

## The crates

The file [CRATES.txt](CRATES.txt) has each crate in the program with its
license. `scripts/licenses.py` writes it.
Slint has the GPL-3.0-only as one of its licenses, and Imperator uses that one.
Thus the complete program is under the GPL version 3.
The program makes videos with OpenH264. Its license is for the code only. In
some countries a company needs a separate license for the patents of H.264.

## The texts of the licenses

The text of the GPL is in the file [LICENSE](../LICENSE) of the repository.

The files with the AGPL stay under the AGPL.
Section 13 of the GPL version 3 permits the combination of these files with
Imperator.
The other parts of Imperator stay under the GPL.
Section 13 of the AGPL applies to the combination when users interact with it
through a network.
