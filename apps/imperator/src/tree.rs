//! A game with the other moves that a person tries.

use std::time::Duration;

use imperator_core::Game;
use imperator_core::pgn::{Note, Record, Variation};
use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, Move, Position};

/// The first position of a tree.
pub const ROOT: usize = 0;

#[derive(Clone, Debug)]
pub struct Node {
    pub position: Chess,
    /// The move that led here. Only the first position has none.
    pub play: Option<Move>,
    pub san: String,
    pub parent: usize,
    /// The first child continues the line. The others are variations.
    pub children: Vec<usize>,
    /// The comment, the signs, the evaluation, and the arrows.
    pub note: Note,
    pub clock: Option<Duration>,
    /// Half-moves from the first position.
    pub depth: usize,
}

/// One move in the list of moves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// The node, or 0 if the cell is empty.
    pub node: usize,
    pub san: String,
    pub glyphs: Vec<u8>,
}

/// One line in the list of moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Moves {
        number: u32,
        cells: [Cell; 2],
    },
    /// A variation, with its depth below the game.
    Side {
        level: usize,
        cells: Vec<Cell>,
    },
    Comment(String),
}

/// The parts of a record that a game and a variation have together.
struct Line<'a> {
    game: &'a Game,
    clocks: &'a [Option<Duration>],
    notes: &'a [Note],
    variations: &'a [Variation],
}

#[derive(Clone, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    at: usize,
}

impl Tree {
    pub fn new(start: Chess) -> Tree {
        Tree {
            nodes: vec![Node {
                position: start,
                play: None,
                san: String::new(),
                parent: ROOT,
                children: Vec::new(),
                note: Note::default(),
                clock: None,
                depth: 0,
            }],
            at: ROOT,
        }
    }

    pub fn from_game(game: &Game) -> Tree {
        let mut tree = Tree::new(game.positions()[0].clone());
        for play in game.moves() {
            tree.extend(*play);
        }
        tree.at = tree.last();
        tree
    }

    /// Reads a game with its notes and its variations.
    pub fn from_record(record: &Record) -> Tree {
        let mut tree = Tree::new(record.game.positions()[0].clone());
        tree.nodes[ROOT].note = record.start.clone();
        let line = Line {
            game: &record.game,
            clocks: &record.clocks,
            notes: &record.notes,
            variations: &record.variations,
        };
        tree.read(ROOT, &line);
        tree.at = tree.last();
        tree
    }

    fn read(&mut self, start: usize, line: &Line) {
        let mut nodes = vec![start];
        for (place, play) in line.game.moves().iter().enumerate() {
            let parent = *nodes.last().expect("the line has a start");
            let Some(new) = self.add(parent, *play) else {
                break;
            };
            let node = &mut self.nodes[new];
            node.clock = line.clocks.get(place).copied().flatten();
            node.note = line.notes.get(place).cloned().unwrap_or_default();
            nodes.push(new);
        }
        for side in line.variations {
            if let Some(parent) = nodes.get(side.at) {
                let line = Line {
                    game: &side.game,
                    clocks: &side.clocks,
                    notes: &side.notes,
                    variations: &side.variations,
                };
                self.read(*parent, &line);
            }
        }
    }

    /// Writes the moves, the notes, and the variations into a record. The
    /// tags and the result do not change.
    pub fn write(&self, record: &mut Record) {
        let Variation {
            game,
            clocks,
            notes,
            variations,
            ..
        } = self.branch(ROOT, ROOT, 0);
        record.start = self.nodes[ROOT].note.clone();
        record.game = game;
        record.clocks = clocks;
        record.notes = notes;
        record.variations = variations;
    }

    /// The line that starts with a child of a node. The other children of
    /// that node are a work for the caller.
    fn branch(&self, parent: usize, first: usize, at: usize) -> Variation {
        let mut found = Variation {
            at,
            game: Game::from_position(self.nodes[parent].position.clone()),
            ..Variation::default()
        };
        let mut node = first;
        if first != ROOT {
            self.push(&mut found, first);
        }
        while let Some((main, sides)) = self.nodes[node].children.split_first() {
            let place = found.game.moves().len();
            self.push(&mut found, *main);
            let sides = sides.iter().map(|side| self.branch(node, *side, place));
            found.variations.extend(sides);
            node = *main;
        }
        found
    }

    fn push(&self, line: &mut Variation, node: usize) {
        let node = &self.nodes[node];
        let play = node.play.expect("only the first position has no move");
        line.game.play(play).expect("the tree has only legal moves");
        line.clocks.push(node.clock);
        line.notes.push(node.note.clone());
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn node(&self, node: usize) -> &Node {
        &self.nodes[node]
    }

    pub fn node_mut(&mut self, node: usize) -> &mut Node {
        &mut self.nodes[node]
    }

    pub fn here(&self) -> &Node {
        &self.nodes[self.at]
    }

    /// Goes to a node. An unknown one changes nothing.
    pub fn go(&mut self, node: usize) {
        if node < self.nodes.len() {
            self.at = node;
        }
    }

    /// The last move of the line that starts at a node.
    fn end_of(&self, mut node: usize) -> usize {
        while let Some(next) = self.nodes[node].children.first() {
            node = *next;
        }
        node
    }

    /// The last move of the game.
    pub fn last(&self) -> usize {
        self.end_of(ROOT)
    }

    pub fn forward(&mut self) {
        if let Some(next) = self.here().children.first() {
            self.at = *next;
        }
    }

    pub fn back(&mut self) {
        self.at = self.here().parent;
    }

    pub fn start(&mut self) {
        self.at = ROOT;
    }

    pub fn end(&mut self) {
        self.at = self.end_of(self.at);
    }

    /// Goes to the next or the previous variation of the same move.
    pub fn sibling(&mut self, step: isize) {
        if self.at == ROOT {
            return;
        }
        let all = &self.nodes[self.here().parent].children;
        let place = all.iter().position(|node| *node == self.at).unwrap_or(0);
        if let Some(next) = place
            .checked_add_signed(step)
            .and_then(|place| all.get(place))
        {
            self.at = *next;
        }
    }

    /// Plays a move here. The same move again goes to the node that exists.
    pub fn play(&mut self, play: Move) -> Option<usize> {
        self.at = self.add(self.at, play)?;
        Some(self.at)
    }

    /// Adds a move to a node.
    pub fn add(&mut self, parent: usize, play: Move) -> Option<usize> {
        let old = self.nodes[parent]
            .children
            .iter()
            .find(|node| self.nodes[**node].play == Some(play));
        if let Some(old) = old {
            return Some(*old);
        }
        let before = &self.nodes[parent];
        let san = SanPlus::from_move(before.position.clone(), play).to_string();
        let node = Node {
            position: before.position.clone().play(play).ok()?,
            play: Some(play),
            san,
            parent,
            children: Vec::new(),
            note: Note::default(),
            clock: None,
            depth: before.depth + 1,
        };
        self.nodes.push(node);
        let new = self.nodes.len() - 1;
        self.nodes[parent].children.push(new);
        Some(new)
    }

    /// Adds a move at the end of the game. It does not change the place of
    /// the person.
    pub fn extend(&mut self, play: Move) -> Option<usize> {
        let last = self.last();
        self.add(last, play)
    }

    /// Removes a move and all after it. Returns the place that it had, for
    /// [`Tree::put_back`].
    pub fn remove(&mut self, node: usize) -> Option<usize> {
        if node == ROOT || node >= self.nodes.len() {
            return None;
        }
        let parent = self.nodes[node].parent;
        let children = &mut self.nodes[parent].children;
        let place = children.iter().position(|child| *child == node)?;
        children.remove(place);
        if self.line(self.at).contains(&node) {
            self.at = parent;
        }
        Some(place)
    }

    /// Takes back [`Tree::remove`].
    pub fn put_back(&mut self, node: usize, place: usize) {
        let parent = self.nodes[node].parent;
        let children = &mut self.nodes[parent].children;
        if !children.contains(&node) {
            children.insert(place.min(children.len()), node);
            self.at = node;
        }
    }

    /// Makes a variation the first one.
    pub fn promote(&mut self, node: usize) {
        if node != ROOT {
            let parent = self.nodes[node].parent;
            let children = &mut self.nodes[parent].children;
            children.retain(|child| *child != node);
            children.insert(0, node);
        }
    }

    /// The nodes from the first move to a node.
    pub fn line(&self, node: usize) -> Vec<usize> {
        let mut line = Vec::new();
        let mut now = node;
        while now != ROOT {
            line.push(now);
            now = self.nodes[now].parent;
        }
        line.reverse();
        line
    }

    /// The nodes of the game itself.
    pub fn main(&self) -> Vec<usize> {
        self.line(self.last())
    }

    /// True if a node is a part of the game and not of a variation.
    pub fn is_main(&self, node: usize) -> bool {
        let depth = self.nodes[node].depth;
        node == ROOT || self.main().get(depth - 1) == Some(&node)
    }

    /// The game that leads to a node.
    pub fn game(&self, node: usize) -> Game {
        let mut game = Game::from_position(self.nodes[ROOT].position.clone());
        for step in self.line(node) {
            if let Some(play) = self.nodes[step].play {
                game.play(play).expect("the tree has only legal moves");
            }
        }
        game
    }

    /// The moves as a person reads them.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        self.list(ROOT, &mut rows);
        rows
    }

    fn list(&self, mut node: usize, rows: &mut Vec<Row>) {
        let mut open = false;
        while let Some((main, sides)) = self.nodes[node].children.split_first() {
            let before = &self.nodes[node].position;
            let white = before.turn() == Color::White;
            if white || !open {
                rows.push(Row::Moves {
                    number: before.fullmoves().get(),
                    cells: Default::default(),
                });
            }
            if let Some(Row::Moves { cells, .. }) = rows.last_mut() {
                cells[usize::from(!white)] = self.cell(*main, false);
            }
            open = white;
            let comment = &self.nodes[*main].note.comment;
            if !comment.is_empty() {
                rows.push(Row::Comment(comment.clone()));
                open = false;
            }
            for side in sides {
                self.side(*side, 1, rows);
                open = false;
            }
            node = *main;
        }
    }

    /// Writes a variation and the variations in it.
    fn side(&self, first: usize, level: usize, rows: &mut Vec<Row>) {
        let mut cells = vec![self.cell(first, true)];
        let mut inner = Vec::new();
        let mut node = first;
        while let Some((main, sides)) = self.nodes[node].children.split_first() {
            let white = self.nodes[node].position.turn() == Color::White;
            cells.push(self.cell(*main, white));
            for side in sides {
                self.side(*side, level + 1, &mut inner);
            }
            node = *main;
        }
        rows.push(Row::Side { level, cells });
        rows.append(&mut inner);
    }

    /// The move with its number, for example "12... Nf6".
    pub fn name(&self, node: usize) -> String {
        self.cell(node, true).san
    }

    fn cell(&self, node: usize, numbered: bool) -> Cell {
        let this = &self.nodes[node];
        let before = &self.nodes[this.parent].position;
        let number = match (numbered, before.turn()) {
            (false, _) => String::new(),
            (true, Color::White) => format!("{}. ", before.fullmoves()),
            (true, Color::Black) => format!("{}... ", before.fullmoves()),
        };
        Cell {
            node,
            san: format!("{number}{}", this.san),
            glyphs: this.note.nags.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(moves: &str) -> Tree {
        let mut game = Game::default();
        for play in moves.split_whitespace() {
            game.play_uci(play).unwrap();
        }
        Tree::from_game(&game)
    }

    fn read(tree: &Tree, node: usize, uci: &str) -> Move {
        tree.game(node).play_uci(uci).unwrap()
    }

    #[test]
    fn goes_through_the_game() {
        let mut tree = tree("e2e4 e7e5 g1f3");
        assert_eq!(tree.here().san, "Nf3");
        tree.back();
        assert_eq!(tree.here().san, "e5");
        tree.start();
        tree.back();
        assert_eq!(tree.at(), ROOT);
        tree.forward();
        assert_eq!(tree.here().san, "e4");
        tree.end();
        tree.forward();
        assert_eq!(tree.at(), tree.last());
    }

    #[test]
    fn another_move_is_a_variation() {
        let mut tree = tree("e2e4 e7e5 g1f3");
        tree.go(1);
        let sicilian = read(&tree, 1, "c7c5");
        let side = tree.play(sicilian).unwrap();
        assert!(!tree.is_main(side));
        assert_eq!(tree.main().len(), 3);
        assert_eq!(tree.game(side).moves().len(), 2);
        // The same move again does not make a second variation.
        tree.back();
        assert_eq!(tree.play(sicilian), Some(side));
    }

    #[test]
    fn the_arrow_keys_select_a_variation() {
        let mut tree = tree("e2e4 e7e5");
        tree.go(1);
        let sicilian = read(&tree, 1, "c7c5");
        let side = tree.play(sicilian).unwrap();
        tree.sibling(-1);
        assert_eq!(tree.here().san, "e5");
        tree.sibling(1);
        tree.sibling(1);
        assert_eq!(tree.at(), side);
    }

    #[test]
    fn a_move_of_the_game_does_not_move_the_person() {
        let mut tree = tree("e2e4 e7e5");
        tree.go(1);
        let play = read(&tree, tree.last(), "g1f3");
        tree.extend(play);
        assert_eq!(tree.at(), 1);
        assert_eq!(tree.main().len(), 3);
    }

    #[test]
    fn removes_and_promotes_a_variation() {
        let mut tree = tree("e2e4 e7e5 g1f3");
        let french = read(&tree, 1, "e7e6");
        let side = tree.add(1, french).unwrap();
        tree.promote(side);
        assert_eq!(tree.main(), [1, side]);
        tree.go(side);
        assert_eq!(tree.remove(side), Some(0));
        assert_eq!(tree.remove(side), None);
        assert_eq!(tree.at(), 1);
        assert_eq!(tree.main().len(), 3);
        tree.put_back(side, 0);
        assert_eq!((tree.at(), tree.main()), (side, vec![1, side]));
    }

    #[test]
    fn writes_the_list_of_moves() {
        let mut tree = tree("e2e4 e7e5 g1f3");
        let french = read(&tree, 1, "e7e6");
        let side = tree.add(1, french).unwrap();
        let play = read(&tree, side, "d2d4");
        tree.add(side, play);
        let texts = |cells: &[Cell]| cells.iter().map(|c| c.san.clone()).collect::<Vec<_>>();
        let rows = tree.rows();
        assert_eq!(rows.len(), 3);
        assert!(
            matches!(&rows[0], Row::Moves { number: 1, cells } if texts(cells) == ["e4", "e5"])
        );
        assert!(
            matches!(&rows[1], Row::Side { level: 1, cells } if texts(cells) == ["1... e6", "2. d4"])
        );
        assert!(matches!(&rows[2], Row::Moves { number: 2, cells } if texts(cells) == ["Nf3", ""]));
    }

    #[test]
    fn a_comment_divides_a_pair_of_moves() {
        let mut tree = tree("e2e4 e7e5");
        tree.node_mut(1).note.comment = "The king's pawn.".to_string();
        let rows = tree.rows();
        assert_eq!(rows.len(), 3);
        assert!(matches!(&rows[2], Row::Moves { cells, .. } if cells[0].node == 0));
    }

    #[test]
    fn a_record_keeps_its_notes_and_its_variations() {
        let text = "1. e4 { best } 1... e5 $2 ( 1... c5 2. Nf3 ( 2. c3 d5 ) 2... d6 ) ( 1... e6 ) \
                    2. Nf3 { [%clk 0:01:00] } *";
        let read = |text: &str| {
            imperator_core::pgn::Records::new(text.as_bytes())
                .next()
                .unwrap()
                .unwrap()
        };
        let first = read(text);
        let tree = Tree::from_record(&first);
        assert_eq!(tree.main().len(), 3);
        assert_eq!(tree.here().clock, Some(Duration::from_secs(60)));
        let mut second = first.clone();
        tree.write(&mut second);
        assert_eq!(second.to_string(), first.to_string());
        assert_eq!(second.variations.len(), 2);
        assert_eq!(second.variations[0].variations.len(), 1);
    }
}
