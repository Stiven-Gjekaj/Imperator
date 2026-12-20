//! Connects the board of the window to the board logic.

use std::cell::RefCell;
use std::rc::Rc;

use shakmaty::{Color, Move, Role, Square};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::board::{Board, Man, Mark, Tint, outline, role_name};
use crate::ui;

/// The answer of the application to a move of the person.
type Played = Rc<dyn Fn(Move)>;

/// The board of the window, with the models that the window reads.
#[derive(Clone)]
pub struct BoardView {
    board: Rc<RefCell<Board>>,
    window: slint::Weak<ui::MainWindow>,
    men: Rc<VecModel<ui::Man>>,
    signs: Rc<VecModel<ui::Sign>>,
    shapes: Rc<VecModel<ui::Shape>>,
}

impl BoardView {
    /// `played` gets each move that the person makes.
    pub fn new(window: &ui::MainWindow, played: impl Fn(Move) + 'static) -> BoardView {
        let view = BoardView {
            board: Rc::default(),
            window: window.as_weak(),
            men: Rc::default(),
            signs: Rc::new(VecModel::from(vec![ui::Sign::default(); 64])),
            shapes: Rc::default(),
        };
        let data = window.global::<ui::BoardData>();
        data.set_men(ModelRc::from(view.men.clone()));
        data.set_signs(ModelRc::from(view.signs.clone()));
        data.set_shapes(ModelRc::from(view.shapes.clone()));
        view.connect(&data, Rc::new(played));
        view.refresh();
        view
    }

    fn connect(&self, data: &ui::BoardData, played: Played) {
        // Changes the board, shows it, and then gives the move to the game.
        let act = {
            let view = self.clone();
            Rc::new(move |change: &dyn Fn(&mut Board) -> Option<Move>| {
                let play = change(&mut view.board.borrow_mut());
                view.refresh();
                if let Some(play) = play {
                    played(play);
                }
            })
        };
        data.on_press({
            let (act, view) = (act.clone(), self.clone());
            move |at| {
                let Some(at) = square(at) else { return -1 };
                let held = std::cell::Cell::new(-1);
                act(&|board| {
                    let (man, play) = board.press(at);
                    held.set(man.map_or(-1, |man| man as i32));
                    play
                });
                // The move can change the pieces, so the hand is then empty.
                if view.board.borrow().selected().is_none() {
                    held.set(-1);
                }
                held.get()
            }
        });
        let simple = |change: fn(&mut Board) -> Option<Move>| {
            let act = act.clone();
            move || act(&change)
        };
        data.on_enter(simple(Board::enter));
        data.on_cancel(simple(|board| {
            board.cancel();
            None
        }));
        data.on_release({
            let act = act.clone();
            move |at| act(&|board| board.release(square(at)))
        });
        data.on_draw_from({
            let act = act.clone();
            move |at| {
                act(&|board| {
                    if let Some(at) = square(at) {
                        board.draw_from(at);
                    }
                    None
                });
            }
        });
        data.on_draw_to({
            let act = act.clone();
            move |at, tint| {
                let tint =
                    [Tint::Green, Tint::Red, Tint::Blue, Tint::Yellow][tint.clamp(0, 3) as usize];
                act(&|board| {
                    board.draw_to(square(at), tint);
                    None
                });
            }
        });
        data.on_promote({
            let act = act.clone();
            move |choice| {
                let role = [Role::Queen, Role::Rook, Role::Bishop, Role::Knight]
                    .get(choice as usize)
                    .copied();
                act(&|board| board.promote(role));
            }
        });
        data.on_step({
            let act = act.clone();
            move |right, up| {
                act(&|board| {
                    board.step(right, up);
                    None
                });
            }
        });
        data.on_focus(move |has| {
            act(&|board| {
                if has && board.cursor().is_none() {
                    board.step(0, 0);
                } else if !has {
                    board.hide_cursor();
                }
                None
            });
        });
    }

    /// Reads the board.
    pub fn look<T>(&self, read: impl FnOnce(&Board) -> T) -> T {
        read(&self.board.borrow())
    }

    /// Changes the board and shows it.
    pub fn change<T>(&self, change: impl FnOnce(&mut Board) -> T) -> T {
        let answer = change(&mut self.board.borrow_mut());
        self.refresh();
        answer
    }

    /// Gives the window only the rows that are different.
    fn refresh(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let board = self.board.borrow();
        let men: Vec<ui::Man> = board.men().iter().map(man).collect();
        update(&self.men, men);
        let signs = board.signs();
        let signs = Square::ALL.map(|square| {
            let sign = signs[usize::from(square)];
            ui::Sign {
                last: sign.last,
                check: sign.check,
                selected: sign.selected,
                target: sign.target,
                waits: sign.waits,
                hint: sign.hint,
                cursor: sign.cursor,
                full: shakmaty::Position::board(board.position())
                    .piece_at(square)
                    .is_some(),
                name: board.name(square).into(),
            }
        });
        update(&self.signs, signs.into());
        let shapes = board.marks().iter().map(|mark| shape(*mark, board.flipped));
        update(&self.shapes, shapes.collect());

        let data = window.global::<ui::BoardData>();
        data.set_flipped(board.flipped);
        let file = board
            .promotion()
            .map_or(-1, |(_, to)| u32::from(to.file()) as i32);
        data.set_promotion(file);
        data.set_promotion_white(shakmaty::Position::turn(board.position()) == Color::White);
        data.set_summary(summary(&board).into());
        data.set_heard(board.heard().into());
        let here = board.cursor().map(|square| board.name(square));
        data.set_here(here.unwrap_or_default().into());
    }
}

/// Changes a model with the smallest number of messages to the window.
pub fn update<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (place, row) in rows.into_iter().enumerate() {
        match model.row_data(place) {
            Some(old) if old == row => {}
            Some(_) => model.set_row_data(place, row),
            None => model.push(row),
        }
    }
}

fn square(index: i32) -> Option<Square> {
    Square::try_from(index).ok()
}

/// The place of a piece in the list of pictures.
pub fn kind(piece: shakmaty::Piece) -> i32 {
    let role = match piece.role {
        Role::King => 0,
        Role::Queen => 1,
        Role::Rook => 2,
        Role::Bishop => 3,
        Role::Knight => 4,
        Role::Pawn => 5,
    };
    role + piece.color.fold_wb(0, 6)
}

fn man(man: &Man) -> ui::Man {
    ui::Man {
        kind: kind(man.piece),
        file: u32::from(man.square.file()) as i32,
        rank: u32::from(man.square.rank()) as i32,
        alive: man.alive,
        glide: man.glide,
    }
}

fn shape(mark: Mark, flipped: bool) -> ui::Shape {
    ui::Shape {
        outline: SharedString::from(outline(mark, flipped)),
        tint: mark.tint as i32,
    }
}

/// All pieces in words, for a screen reader.
fn summary(board: &Board) -> String {
    let pieces = shakmaty::Position::board(board.position());
    let side = |color: Color| {
        let men = Role::ALL.into_iter().rev().flat_map(|role| {
            pieces
                .by_piece(role.of(color))
                .into_iter()
                .map(move |square| format!("{} {square}", role_name(role)))
        });
        format!("{color}: {}", men.collect::<Vec<_>>().join(", "))
    };
    format!("{}. {}.", side(Color::White), side(Color::Black))
}
