//! A position as a picture.

use std::collections::HashMap;
use std::fmt::Write;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use imperator_core::Game;
use imperator_core::pgn::{Arrow, Brush, Circle, Note};
use resvg::tiny_skia::{Pixmap, PixmapPaint, Transform};
use resvg::usvg::Tree;
use shakmaty::{
    Board, CastlingSide, Chess, Color as Side, File, Move, Piece, Position, Rank, Square,
};

use crate::drawing::{self, FONT};
use crate::{Color, ExportError, Theme};

/// The side of a square in the units of the SVG picture.
const UNIT: f32 = 100.0;
const BOARD: f32 = 8.0 * UNIT;

/// A position with its marks. Change the fields, then write it.
#[derive(Clone, Debug)]
pub struct Picture {
    pub board: Board,
    /// The side at the bottom.
    pub side: Side,
    /// The letters and the numbers on the border squares.
    pub coordinates: bool,
    pub last_move: Option<(Square, Square)>,
    /// The king that is in check.
    pub check: Option<Square>,
    pub arrows: Vec<Arrow>,
    pub circles: Vec<Circle>,
}

impl Picture {
    /// A position from the side of White, with a sign for a check.
    pub fn new(position: &Chess) -> Picture {
        let king = position.board().king_of(position.turn());
        Picture {
            board: position.board().clone(),
            side: Side::White,
            coordinates: true,
            last_move: None,
            check: king.filter(|_| position.is_check()),
            arrows: Vec::new(),
            circles: Vec::new(),
        }
    }

    /// The position of a game after some number of moves, with the last move.
    pub fn of_game(game: &Game, moves: usize) -> Picture {
        let moves = moves.min(game.moves().len());
        let mut picture = Picture::new(&game.positions()[moves]);
        let last = moves.checked_sub(1).map(|index| &game.moves()[index]);
        picture.last_move = last.and_then(|last| steps(last).first().copied());
        picture
    }

    /// Adds the arrows and the circles of a note.
    pub fn with_note(mut self, note: &Note) -> Picture {
        self.arrows.extend_from_slice(&note.arrows);
        self.circles.extend_from_slice(&note.circles);
        self
    }

    /// The picture as one SVG file that needs no other file.
    pub fn to_svg(&self, theme: &Theme) -> String {
        let mut pieces = String::new();
        let mut used: HashMap<Piece, String> = HashMap::new();
        for (square, piece) in self.board.iter() {
            let id = used.entry(piece).or_insert_with(|| {
                // Each piece is a picture of its own. So the names in one
                // piece do not change another one.
                let name = crate::PieceSet::file_name(piece);
                let file = BASE64_STANDARD.encode(theme.pieces.svg(piece));
                let _ = write!(
                    pieces,
                    "<symbol id=\"{name}\" viewBox=\"0 0 {UNIT} {UNIT}\">\
                     <image width=\"{UNIT}\" height=\"{UNIT}\" \
                     href=\"data:image/svg+xml;base64,{file}\"/></symbol>"
                );
                name
            });
            let (x, y) = self.corner(square);
            let _ = write!(
                pieces,
                "<use href=\"#{id}\" x=\"{x}\" y=\"{y}\" width=\"{UNIT}\" height=\"{UNIT}\"/>"
            );
        }
        let image = theme.picture.as_ref().map(|picture| {
            let link = picture.link();
            format!(
                "<image width=\"{BOARD}\" height=\"{BOARD}\" \
                 preserveAspectRatio=\"none\" href=\"{link}\"/>"
            )
        });
        let content = [
            self.squares(theme),
            image.unwrap_or_default(),
            self.under(theme),
            pieces,
            self.over(theme),
        ]
        .concat();
        document(BOARD, BOARD, &content)
    }

    /// The picture as a PNG file with this number of pixels on each side.
    pub fn to_png(&self, theme: &Theme, size: u32) -> Result<Vec<u8>, ExportError> {
        let mut target = drawing::pixmap(size, size)?;
        let pieces = Pieces::new(theme, size)?;
        self.paint(theme, &pieces, &mut target, 0.0, size as f32, &[])?;
        drawing::png(&target)
    }

    /// Paints the board at a height of the target. A piece in `slides` is
    /// not on a square. It is between two squares.
    pub(crate) fn paint(
        &self,
        theme: &Theme,
        pieces: &Pieces,
        target: &mut Pixmap,
        top: f32,
        size: f32,
        slides: &[Slide],
    ) -> Result<(), ExportError> {
        let scale = size / BOARD;
        let place = Transform::from_row(scale, 0.0, 0.0, scale, 0.0, top);
        let layer = |content: &str, target: &mut Pixmap| -> Result<(), ExportError> {
            if !content.is_empty() {
                let tree = drawing::parse(&document(BOARD, BOARD, content))?;
                resvg::render(&tree, place, &mut target.as_mut());
            }
            Ok(())
        };
        layer(&self.squares(theme), target)?;
        if let Some(board) = &pieces.board {
            let (paint, place) = (PixmapPaint::default(), Transform::identity());
            target.draw_pixmap(0, top as i32, board.as_ref(), &paint, place, None);
        }
        layer(&self.under(theme), target)?;
        let side = UNIT * scale;
        let mut piece = |piece: Piece, (x, y): (f32, f32)| {
            drawing::paint(pieces.tree(piece), target, x * scale, top + y * scale, side);
        };
        for (square, one) in self.board.iter() {
            if slides.iter().all(|slide| slide.from != square) {
                piece(one, self.corner(square));
            }
        }
        for slide in slides {
            let (from, to) = (self.corner(slide.from), self.corner(slide.to));
            let between = |from: f32, to: f32| from + (to - from) * slide.part;
            piece(slide.piece, (between(from.0, to.0), between(from.1, to.1)));
        }
        layer(&self.over(theme), target)
    }

    /// The corner of a square at the top and the left.
    fn corner(&self, square: Square) -> (f32, f32) {
        let (file, rank) = (square.file() as u8 as f32, square.rank() as u8 as f32);
        match self.side {
            Side::White => (file * UNIT, (7.0 - rank) * UNIT),
            Side::Black => ((7.0 - file) * UNIT, rank * UNIT),
        }
    }

    fn square_path(&self, square: Square) -> String {
        let (x, y) = self.corner(square);
        format!("M{x} {y}h{UNIT}v{UNIT}h-{UNIT}z")
    }

    /// The plain squares. A picture can be above them.
    fn squares(&self, theme: &Theme) -> String {
        let colors = &theme.colors;
        let mut out = String::new();
        for (light, color) in [(true, colors.light), (false, colors.dark)] {
            let squares = Square::ALL
                .into_iter()
                .filter(|square| square.is_light() == light);
            let path: String = squares.map(|square| self.square_path(square)).collect();
            let _ = write!(
                out,
                "<path d=\"{path}\" shape-rendering=\"crispEdges\" {}/>",
                fill(color)
            );
        }
        out
    }

    /// What is between the squares and the pieces: the marks and the
    /// coordinates.
    fn under(&self, theme: &Theme) -> String {
        let colors = &theme.colors;
        let mut out = String::new();
        if let Some((from, to)) = self.last_move {
            let path = [from, to].map(|square| self.square_path(square)).concat();
            let _ = write!(
                out,
                "<path d=\"{path}\" shape-rendering=\"crispEdges\" {}/>",
                fill(colors.last_move)
            );
        }
        if let Some(square) = self.check {
            let (x, y) = self.corner(square);
            let (x, y) = (x + UNIT / 2.0, y + UNIT / 2.0);
            let color = rgb(colors.check);
            let _ = write!(
                out,
                "<defs><radialGradient id=\"check\">\
                 <stop offset=\"0.3\" stop-color=\"{color}\"/>\
                 <stop offset=\"1\" stop-color=\"{color}\" stop-opacity=\"0\"/>\
                 </radialGradient></defs>\
                 <circle cx=\"{x}\" cy=\"{y}\" r=\"{}\" fill=\"url(#check)\"/>",
                UNIT * 0.5
            );
        }
        if self.coordinates {
            self.write_coordinates(theme, &mut out);
        }
        out
    }

    fn write_coordinates(&self, theme: &Theme, out: &mut String) {
        let _ = write!(
            out,
            "<g font-family=\"'{FONT}', Verdana, sans-serif\" font-size=\"18\" font-weight=\"bold\">"
        );
        let bottom = self.side.fold_wb(Rank::First, Rank::Eighth);
        let left = self.side.fold_wb(File::A, File::H);
        // A sign has the color of the squares next to its square.
        let color = |square: Square| {
            let colors = &theme.colors;
            let color = if square.is_light() {
                colors.dark
            } else {
                colors.light
            };
            rgb(color)
        };
        for file in File::ALL {
            let square = Square::from_coords(file, bottom);
            let (x, y) = self.corner(square);
            let _ = write!(
                out,
                "<text x=\"{}\" y=\"{}\" text-anchor=\"end\" fill=\"{}\">{}</text>",
                x + UNIT - 5.0,
                y + UNIT - 6.0,
                color(square),
                file.char()
            );
        }
        for rank in Rank::ALL {
            let square = Square::from_coords(left, rank);
            let (x, y) = self.corner(square);
            let _ = write!(
                out,
                "<text x=\"{}\" y=\"{}\" fill=\"{}\">{}</text>",
                x + 5.0,
                y + 19.0,
                color(square),
                rank.char()
            );
        }
        out.push_str("</g>");
    }

    /// What is above the pieces: the circles and the arrows.
    fn over(&self, theme: &Theme) -> String {
        let mut out = String::new();
        for circle in &self.circles {
            let (x, y) = self.corner(circle.square);
            let color = brush(circle.brush, theme.colors.circle);
            let _ = write!(
                out,
                "<circle cx=\"{}\" cy=\"{}\" r=\"46\" fill=\"none\" stroke=\"{}\" \
                 stroke-opacity=\"{}\" stroke-width=\"7\"/>",
                x + UNIT / 2.0,
                y + UNIT / 2.0,
                rgb(color),
                opacity(color)
            );
        }
        for arrow in self.arrows.iter().filter(|arrow| arrow.from != arrow.to) {
            let color = brush(arrow.brush, theme.colors.arrow);
            let path = self.arrow(arrow);
            let _ = write!(out, "<path d=\"{path}\" {}/>", fill(color));
        }
        out
    }

    /// The border of an arrow. It is one shape, so a transparent color is the
    /// same at each point.
    fn arrow(&self, arrow: &Arrow) -> String {
        let (from, to) = (self.corner(arrow.from), self.corner(arrow.to));
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = dx.hypot(dy);
        let (dx, dy) = (dx / length, dy / length);
        // The points are along the arrow and to the side of it.
        let point = |along: f32, aside: f32| {
            let x = from.0 + UNIT / 2.0 + dx * along - dy * aside;
            let y = from.1 + UNIT / 2.0 + dy * along + dx * aside;
            format!("{x:.1} {y:.1}")
        };
        let (start, tip) = (UNIT * 0.3, length + UNIT * 0.08);
        let neck = tip - UNIT * 0.42;
        let (thin, wide) = (UNIT * 0.085, UNIT * 0.25);
        let points = [
            point(start, -thin),
            point(neck, -thin),
            point(neck, -wide),
            point(tip, 0.0),
            point(neck, wide),
            point(neck, thin),
            point(start, thin),
        ];
        format!("M{}z", points.join("L"))
    }
}

/// A piece on its way between two squares.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Slide {
    pub piece: Piece,
    pub from: Square,
    pub to: Square,
    /// From 0 at the start to 1 at the end.
    pub part: f32,
}

/// The pieces and the board of a theme, ready to paint.
pub(crate) struct Pieces {
    trees: Vec<Tree>,
    /// The picture of the board with the size of the target.
    board: Option<Pixmap>,
}

impl Pieces {
    pub fn new(theme: &Theme, size: u32) -> Result<Pieces, ExportError> {
        let trees = crate::PieceSet::pieces().map(|piece| drawing::parse(theme.pieces.svg(piece)));
        let board = theme.picture.as_ref().map(|picture| picture.paint(size));
        Ok(Pieces {
            trees: trees.collect::<Result<_, _>>()?,
            board: board.transpose()?,
        })
    }

    fn tree(&self, piece: Piece) -> &Tree {
        let index = crate::PieceSet::pieces().position(|other| other == piece);
        &self.trees[index.unwrap_or(0)]
    }
}

/// The squares from which and to which the pieces go. The king comes first
/// when the side castles.
pub(crate) fn steps(play: &Move) -> Vec<(Square, Square)> {
    match *play {
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_king_side(rook > king);
            let place = |file: File| Square::from_coords(file, king.rank());
            vec![
                (king, place(side.king_to_file())),
                (rook, place(side.rook_to_file())),
            ]
        }
        Move::Put { .. } => Vec::new(),
        _ => play
            .from()
            .map(|from| (from, play.to()))
            .into_iter()
            .collect(),
    }
}

/// A full SVG file.
pub(crate) fn document(width: f32, height: f32, content: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         width=\"{width}\" height=\"{height}\">{content}</svg>"
    )
}

/// The first brush has the color of the theme.
pub(crate) fn brush(brush: Brush, first: Color) -> Color {
    let color = |red, green, blue| Color {
        red,
        green,
        blue,
        alpha: first.alpha,
    };
    match brush {
        Brush::Green => first,
        Brush::Red => color(0xc8, 0x2c, 0x2c),
        Brush::Yellow => color(0xe6, 0xb4, 0x1e),
        Brush::Blue => color(0x2a, 0x62, 0xb8),
    }
}

fn rgb(color: Color) -> String {
    Color {
        alpha: 255,
        ..color
    }
    .to_string()
}

fn opacity(color: Color) -> f32 {
    f32::from(color.alpha) / 255.0
}

fn fill(color: Color) -> String {
    format!(
        "fill=\"{}\" fill-opacity=\"{:.3}\"",
        rgb(color),
        opacity(color)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The color of the point in the middle of a square, near its top.
    fn point(png: &[u8], picture: &Picture, square: Square) -> [u8; 3] {
        let pixmap = Pixmap::decode_png(png).unwrap();
        let (x, y) = picture.corner(square);
        let scale = pixmap.width() as f32 / BOARD;
        let pixel = pixmap
            .pixel(((x + 50.0) * scale) as u32, ((y + 4.0) * scale) as u32)
            .unwrap();
        [pixel.red(), pixel.green(), pixel.blue()]
    }

    fn solid(color: Color) -> [u8; 3] {
        [color.red, color.green, color.blue]
    }

    fn game(moves: &str) -> Game {
        let mut game = Game::default();
        for m in moves.split_whitespace() {
            game.play_uci(m).unwrap();
        }
        game
    }

    #[test]
    fn a_png_shows_the_squares_in_each_size_and_from_each_side() {
        let theme = Theme::default();
        let game = game("e2e4");
        for side in Side::ALL {
            for size in [64, 333, 800] {
                let mut picture = Picture::of_game(&game, 1);
                picture.side = side;
                let png = picture.to_png(&theme, size).unwrap();
                assert_eq!(point(&png, &picture, Square::D5), solid(theme.colors.light));
                assert_eq!(point(&png, &picture, Square::D4), solid(theme.colors.dark));
                assert_ne!(point(&png, &picture, Square::E4), solid(theme.colors.light));
            }
        }
    }

    #[test]
    fn an_svg_has_all_its_parts() {
        let theme = Theme::default();
        let arrow = Arrow {
            brush: Brush::Red,
            from: Square::G1,
            to: Square::F3,
        };
        let note = Note {
            arrows: vec![
                arrow,
                Arrow {
                    to: Square::G1,
                    ..arrow
                },
            ],
            circles: vec![Circle {
                brush: Brush::Green,
                square: Square::E5,
            }],
            ..Note::default()
        };
        let picture = Picture::of_game(&game("f2f3 e7e5 g2g4 d8h4"), 4).with_note(&note);
        assert_eq!(picture.check, Some(Square::E1));
        assert_eq!(picture.last_move, Some((Square::D8, Square::H4)));
        let svg = picture.to_svg(&theme);
        assert!(drawing::parse(&svg).is_ok());
        assert_eq!(svg.matches("<symbol").count(), 12);
        assert_eq!(svg.matches("<use").count(), 32);
        assert_eq!(
            svg.matches("#c82c2c").count(),
            1,
            "an arrow to the same square is not there"
        );
        assert_eq!(svg.matches("<circle").count(), 2);
        assert!(svg.contains(">a</text>") && svg.contains(">8</text>"));
        let plain = Picture {
            coordinates: false,
            ..picture
        };
        assert!(!plain.to_svg(&theme).contains("<text"));
    }

    #[test]
    fn the_two_pieces_move_when_a_side_castles() {
        let game = game("e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 e1g1");
        let last = game.moves().last().unwrap();
        assert_eq!(
            steps(last),
            [(Square::E1, Square::G1), (Square::H1, Square::F1)]
        );
        assert_eq!(
            Picture::of_game(&game, 99).last_move,
            Some((Square::E1, Square::G1))
        );
    }

    #[test]
    fn a_board_with_a_picture_shows_it_below_the_marks() {
        let boards = crate::Board::all();
        let board = boards.iter().find(|board| board.picture.is_some());
        let mut theme = Theme::from_board(board.unwrap());
        let red = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 8 8\">\
                   <path fill=\"#f00\" d=\"M0 0h8v8H0z\"/></svg>";
        theme.picture = Some(crate::BoardPicture::own("Red", red.as_bytes()).unwrap());
        let mut picture = Picture::new(&Chess::default());
        let (free, marked) = (Square::E5, Square::E4);
        let last = theme.colors.last_move;
        picture.last_move = Some((marked, marked));
        for size in [160, 401] {
            let png = picture.to_png(&theme, size).unwrap();
            assert_eq!(point(&png, &picture, free), [255, 0, 0]);
            let [red, green, _] = point(&png, &picture, marked);
            assert!(red < 255 && u32::from(green) > u32::from(last.green) / 4);
        }
        let svg = picture.to_svg(&theme);
        let place = |text: &str| svg.find(text).expect(text);
        assert!(place("data:image/png;base64,") < place("<symbol"));
        let picture = crate::BoardPicture::find("wood.jpg").unwrap();
        assert!(picture.link().starts_with("data:image/jpeg;base64,"));
    }
}
