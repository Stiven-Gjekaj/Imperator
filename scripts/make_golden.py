# /// script
# requires-python = ">=3.10"
# dependencies = [
#   "maia3 @ git+https://github.com/CSSLab/maia3@1e13597c42d4858b7cfd7cfdae01e297263364b2",
#   "chess",
#   "torch",
# ]
# ///
"""Writes the golden data of the Maia-3 tests with the original Maia-3 code.

Run it from the root of the repository:

    uv run scripts/make_golden.py --size 5m
    uv run scripts/make_golden.py --size 79m

It downloads the PyTorch model of the authors. The model plays games against
itself at different Elo levels, so the positions are like the positions of
human games. Some more positions test castling, en passant, and promotion.

Each line of the output is one JSON object:

    fen       the position before the moves
    moves     up to 7 moves, so that the history has up to 8 positions
    elo       the rating of the side to move, and the rating of the opponent
    plain     the result when the model sees only the last position
    history   the result when the model sees each position

A result has the 5 best moves with their probabilities at temperature 1, and
the probabilities of a loss, a draw, and a win for the side to move.
"""

import argparse
import json
import random
from collections import deque
from pathlib import Path

import chess
import torch
from maia3.dataset import get_historical_tokens, get_legal_moves_mask, tokenize_board
from maia3.model_registry import resolve_checkpoint_path, resolve_model_spec
from maia3.uci import load_model, parse_args
from maia3.utils import get_all_possible_moves, mirror_move

ROOT = Path(__file__).resolve().parent.parent
MOVES = get_all_possible_moves()
INDEX = {move: index for index, move in enumerate(MOVES)}

SPECIAL = [
    "r3k2r/pppq1ppp/2npbn2/2b1p3/2B1P3/2NPBN2/PPPQ1PPP/R3K2R w KQkq - 6 8",
    "r3k2r/pppq1ppp/2npbn2/2b1p3/2B1P3/2NPBN2/PPPQ1PPP/R3K2R b KQkq - 6 8",
    "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3",
    "rnbqkbnr/pppp1ppp/8/8/3PpP2/8/PPP1P1PP/RNBQKBNR b KQkq d3 0 3",
    "8/5P1k/8/8/8/8/5K2/8 w - - 0 1",
    "8/5k2/8/8/8/8/3p2K1/2R5 b - - 0 1",
    "5q2/6P1/7k/8/8/8/5K2/8 w - - 0 1",
    "8/2P5/4k3/8/8/8/8/4K3 w - - 0 1",
]


class Reference:
    def __init__(self, size):
        self.config = parse_args(["--model", f"maia3-{size}", "--device", "cpu"])
        spec = resolve_model_spec(f"maia3-{size}")
        self.config.checkpoint_path = resolve_checkpoint_path(spec)
        self.model = load_model(self.config)

    @torch.no_grad()
    def run(self, boards, elo):
        """The probability of each move of the vocabulary, and the value."""
        history = deque((tokenize_board(board) for board in boards), maxlen=8)
        tokens = get_historical_tokens(history, self.config, 0.0, 0.0, 0.0, 0.0)
        own, other = (torch.tensor([value]) for value in elo)
        moves, value, _ = self.model(tokens.unsqueeze(0), own, other)
        legal = get_legal_moves_mask(boards[-1], INDEX)
        logits = moves[0].float().masked_fill(~legal, float("-inf"))
        return torch.softmax(logits, -1), torch.softmax(value[0].float(), -1)


def real_move(board, index):
    move = MOVES[index]
    return move if board.turn == chess.WHITE else mirror_move(move)


def result(reference, boards, elo):
    policy, value = reference.run(boards, elo)
    count = min(5, boards[-1].legal_moves.count())
    best = torch.topk(policy, count)
    return {
        "top": [
            [real_move(boards[-1], index), round(p, 6)]
            for p, index in zip(best.values.tolist(), best.indices.tolist())
        ],
        "value": [round(p, 6) for p in value.tolist()],
    }


def replay(fen, moves):
    board = chess.Board(fen)
    boards = [board.copy(stack=False)]
    for move in moves:
        board.push_uci(move)
        boards.append(board.copy(stack=False))
    return boards


def self_play(reference, count):
    """Positions from games where the model plays both sides."""
    cases = []
    while len(cases) < count:
        elo = [random.randrange(600, 2601, 100) for _ in range(2)]
        boards, moves = [chess.Board()], []
        while not boards[-1].is_game_over() and len(moves) < 160:
            # The rating of the side to move is first.
            own = elo if boards[-1].turn == chess.WHITE else elo[::-1]
            if random.random() < 0.4 and len(cases) < count:
                cases.append((boards[-8:][0].fen(), moves[-7:], own))
            policy, _ = reference.run(boards[-8:], own)
            moves.append(real_move(boards[-1], int(torch.multinomial(policy, 1))))
            board = boards[-1].copy(stack=False)
            board.push_uci(moves[-1])
            boards.append(board)
    return cases


def main():
    parser = argparse.ArgumentParser(description="Write the golden data of Maia-3.")
    parser.add_argument("--size", choices=["5m", "23m", "79m"], default="5m")
    parser.add_argument("--count", type=int, default=1000)
    arguments = parser.parse_args()
    random.seed(1)
    torch.manual_seed(1)
    # The small model plays the games for each size, because it is fast.
    cases = [(fen, [], [elo, elo]) for fen in SPECIAL for elo in (700, 2400)]
    cases += self_play(Reference("5m"), arguments.count - len(cases))
    reference = Reference(arguments.size)
    target = ROOT / "crates/maia/tests/golden" / f"maia3-{arguments.size}.jsonl"
    target.parent.mkdir(parents=True, exist_ok=True)
    with target.open("w") as file:
        for fen, moves, elo in cases:
            boards = replay(fen, moves)
            if not boards[-1].is_valid():
                raise SystemExit(f"the position is not legal: {fen}")
            line = {
                "fen": fen,
                "moves": " ".join(moves),
                "elo": elo,
                "plain": result(reference, boards[-1:], elo),
                "history": result(reference, boards, elo),
            }
            file.write(json.dumps(line, separators=(",", ":")) + "\n")
    print(f"wrote {len(cases)} positions to {target.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
