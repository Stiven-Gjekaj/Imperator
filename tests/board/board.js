// The rules and the mouse of the local board.
//
// The text after # in the address has these names:
//   fen, set, theme, size, x, y, flip=1, labels=in|out|none,
//   last=e2e4, arrows=e2e4,g1f3, chosen=e2, page=#333333

const THEMES = {
  brown: ["#f0d9b5", "#b58863", "#9bc70069"],
  green: ["#ebecd0", "#739552", "#ffff3380"],
  blue: ["#dee3e6", "#8ca2ad", "#9bc70069"],
  purple: ["#efe6f5", "#7d5ba6", "#46c8f066"],
  gray: ["#cfcfcf", "#8a8a8a", "#e0a03080"],
};
const START = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const options = Object.fromEntries(new URLSearchParams(location.hash.slice(1)));
const size = Number(options.size ?? 72);
const flip = options.flip === "1";
const set = SETS[options.set ?? "burnett"];
const element = document.getElementById("board");

// A square is a number from 0 (a1) to 63 (h8). A piece is a text: "wK".
const square = (name) => name.charCodeAt(0) - 97 + 8 * (name.charCodeAt(1) - 49);
const nameOf = (at) => "abcdefgh"[at % 8] + ((at >> 3) + 1);

let state = read(options.fen ?? START);
let last = options.last ? [options.last.slice(0, 2), options.last.slice(2, 4)].map(square) : [];
let chosen = options.chosen ? square(options.chosen) : null;
let held = null;
let dialog = null;
// A test reads this: the moves, and the clicks that had no effect.
const record = { moves: [], errors: 0 };

function read(fen) {
  const [rows, turn, castle, passant] = fen.split(" ");
  const board = Array(64).fill(null);
  rows.split("/").forEach((row, index) => {
    let file = 0;
    for (const c of row) {
      if (c >= "1" && c <= "8") file += Number(c);
      else board[(7 - index) * 8 + file++] = (c < "a" ? "w" : "b") + c.toUpperCase();
    }
  });
  return { board, turn, castle, passant: passant === "-" ? null : square(passant) };
}

const JUMPS = [[1, 2], [2, 1], [2, -1], [1, -2], [-1, -2], [-2, -1], [-2, 1], [-1, 2]];
const LINES = [[0, 1], [1, 0], [0, -1], [-1, 0]];
const DIAGONALS = [[1, 1], [1, -1], [-1, -1], [-1, 1]];

function step(at, [x, y]) {
  const file = (at % 8) + x;
  const rank = (at >> 3) + y;
  return file < 0 || file > 7 || rank < 0 || rank > 7 ? null : rank * 8 + file;
}

// The squares that a piece goes to, with no look at the check.
function reach(s, from, attack) {
  const piece = s.board[from];
  const side = piece[0];
  const free = (to) => to !== null && s.board[to]?.[0] !== side;
  if (piece[1] === "N") return JUMPS.map((j) => step(from, j)).filter(free);
  const all = [...LINES, ...DIAGONALS];
  if (piece[1] === "K") return all.map((j) => step(from, j)).filter(free);
  if (piece[1] === "P") {
    const up = side === "w" ? 1 : -1;
    const takes = [step(from, [-1, up]), step(from, [1, up])].filter((to) => to !== null);
    if (attack) return takes;
    const found = takes.filter((to) => (s.board[to] ? free(to) : to === s.passant));
    const one = step(from, [0, up]);
    if (one !== null && !s.board[one]) {
      found.push(one);
      const two = step(one, [0, up]);
      if (from >> 3 === (side === "w" ? 1 : 6) && !s.board[two]) found.push(two);
    }
    return found;
  }
  const found = [];
  for (const line of { R: LINES, B: DIAGONALS, Q: all }[piece[1]]) {
    for (let to = step(from, line); to !== null; to = step(to, line)) {
      if (free(to)) found.push(to);
      if (s.board[to]) break;
    }
  }
  return found;
}

function attacked(s, at, by) {
  return s.board.some((piece, from) => piece?.[0] === by && reach(s, from, true).includes(at));
}

function inCheck(s, side) {
  return attacked(s, s.board.indexOf(side + "K"), side === "w" ? "b" : "w");
}

function play(s, from, to, promotion) {
  const board = [...s.board];
  const piece = board[from];
  board[to] = piece;
  board[from] = null;
  if (piece[1] === "P") {
    if (to === s.passant) board[to + (piece[0] === "w" ? -8 : 8)] = null;
    if (to >> 3 === 0 || to >> 3 === 7) board[to] = piece[0] + (promotion ?? "Q");
  }
  if (piece[1] === "K" && Math.abs(to - from) === 2) {
    const [corner, beside] = to > from ? [from + 3, from + 1] : [from - 4, from - 1];
    board[beside] = board[corner];
    board[corner] = null;
  }
  const lost = { 4: "KQ", 60: "kq", 0: "Q", 7: "K", 56: "q", 63: "k" };
  let castle = s.castle;
  for (const at of [from, to]) for (const c of lost[at] ?? "") castle = castle.replace(c, "");
  const double = piece[1] === "P" && Math.abs(to - from) === 16;
  return { board, castle, turn: s.turn === "w" ? "b" : "w", passant: double ? (from + to) / 2 : null };
}

function legal(s, from) {
  const side = s.board[from]?.[0];
  if (side !== s.turn) return [];
  const other = side === "w" ? "b" : "w";
  const found = reach(s, from).filter((to) => !inCheck(play(s, from, to), side));
  if (s.board[from][1] === "K" && !inCheck(s, side)) {
    for (const [right, way, between] of [["k", 1, [1, 2]], ["q", -1, [-1, -2, -3]]]) {
      const mark = side === "w" ? right.toUpperCase() : right;
      const free = between.every((x) => !s.board[from + x]);
      if (s.castle.includes(mark) && free && !attacked(s, from + way, other) && !attacked(s, from + 2 * way, other))
        found.push(from + 2 * way);
    }
  }
  return found;
}

function place(node, at) {
  const [x, y] = flip ? [7 - (at % 8), at >> 3] : [at % 8, 7 - (at >> 3)];
  node.style.left = x * size + "px";
  node.style.top = y * size + "px";
  return node;
}

function add(className, at, html = "") {
  const node = document.createElement("div");
  node.className = className;
  node.innerHTML = html;
  element.append(place(node, at));
  return node;
}

function label(text, at, style) {
  const [light, dark] = THEMES[options.theme ?? "brown"];
  const node = add("", at, `<span class="label" style="${style}">${text}</span>`);
  const onLight = ((at % 8) + (at >> 3)) % 2 === 1;
  const out = options.labels === "out";
  node.firstChild.style.color = out ? "#999" : onLight ? dark : light;
}

function draw(slide) {
  element.replaceChildren();
  const king = inCheck(state, state.turn) ? state.board.indexOf(state.turn + "K") : null;
  const targets = chosen === null ? [] : legal(state, chosen);
  for (let at = 0; at < 64; at++) {
    const node = add(((at % 8) + (at >> 3)) % 2 ? "light" : "dark", at);
    if (last.includes(at)) node.classList.add("last");
    if (at === chosen) node.classList.add("chosen");
    if (at === king) node.classList.add("check");
    if (targets.includes(at)) node.classList.add(state.board[at] ? "take" : "dot");
  }
  const kind = options.labels ?? "in";
  for (let i = 0; i < 8 && kind !== "none"; i++) {
    const out = kind === "out" ? "-1.2em" : "3%";
    label("abcdefgh"[i], flip ? 56 + i : i, `right:4%;bottom:${out}`);
    label(i + 1, i * 8 + (flip ? 7 : 0), `left:${out};top:3%`);
  }
  state.board.forEach((piece, at) => {
    if (!piece) return;
    const moves = slide && at === slide[1];
    const node = add("piece", moves ? slide[0] : at, set[piece]);
    node.dataset.at = at;
    if (moves) requestAnimationFrame(() => {
      node.getBoundingClientRect();
      node.classList.add("slide");
      place(node, at);
    });
  });
  if (options.arrows) arrows(options.arrows.split(","));
  if (dialog) ask();
}

function arrows(list) {
  const middle = (at) => (flip ? [7.5 - (at % 8), (at >> 3) + 0.5] : [(at % 8) + 0.5, 7.5 - (at >> 3)]);
  const lines = list.map((text) => {
    const [a, b] = [middle(square(text.slice(0, 2))), middle(square(text.slice(2, 4)))];
    const long = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const end = [0, 1].map((i) => b[i] - ((b[i] - a[i]) / long) * 0.35);
    return `<line x1="${a[0]}" y1="${a[1]}" x2="${end[0]}" y2="${end[1]}" stroke="#15781b" stroke-width="0.16" marker-end="url(#head)"/>`;
  });
  element.insertAdjacentHTML("beforeend", `<svg id="arrows" viewBox="0 0 8 8" opacity="0.6"><defs>
    <marker id="head" orient="auto" markerWidth="4" markerHeight="4" refX="2.05" refY="2">
    <path d="M0,0 V4 L3,2 Z" fill="#15781b"/></marker></defs>${lines.join("")}</svg>`);
}

// The choices of a promotion start at the last rank and go to the middle.
const CHOICES = ["Q", "N", "R", "B"];

function ask() {
  const way = dialog.to >> 3 === 7 ? -8 : 8;
  for (let at = 0; at < 64; at++) add("shade", at);
  CHOICES.forEach((role, i) => add("choice", dialog.to + i * way, set[state.turn + role]));
}

function under(event) {
  const box = element.getBoundingClientRect();
  const x = Math.floor((event.clientX - box.left) / size);
  const y = Math.floor((event.clientY - box.top) / size);
  if (x < 0 || x > 7 || y < 0 || y > 7) return null;
  return flip ? y * 8 + 7 - x : (7 - y) * 8 + x;
}

function move(from, to, slide) {
  if (!legal(state, from).includes(to)) return false;
  if (state.board[from][1] === "P" && (to >> 3 === 0 || to >> 3 === 7)) {
    dialog = { from, to };
    chosen = null;
    draw();
    return true;
  }
  finish(from, to, "", slide);
  return true;
}

function finish(from, to, role, slide) {
  state = play(state, from, to, role || undefined);
  record.moves.push(nameOf(from) + nameOf(to) + role.toLowerCase());
  last = [from, to];
  chosen = null;
  draw(slide ? [from, to] : null);
}

addEventListener("mousedown", (event) => {
  const at = under(event);
  if (dialog) {
    const index = at === null || at % 8 !== dialog.to % 8 ? -1 : Math.abs((at >> 3) - (dialog.to >> 3));
    const { from, to } = dialog;
    dialog = null;
    if (index >= 0 && index < 4) return finish(from, to, CHOICES[index], false);
    record.errors++;
    return draw();
  }
  if (at === null) return record.errors++;
  if (chosen !== null && chosen !== at && move(chosen, at, true)) return;
  if (state.board[at]?.[0] !== state.turn) {
    if (chosen !== null || state.board[at] === null) record.errors++;
    chosen = null;
    return draw();
  }
  chosen = at;
  draw();
  held = { from: at, node: element.querySelector(`[data-at="${at}"]`) };
  held.node.classList.add("held");
});

addEventListener("mousemove", (event) => {
  if (!held) return;
  const box = element.getBoundingClientRect();
  held.node.style.left = event.clientX - box.left - size / 2 + "px";
  held.node.style.top = event.clientY - box.top - size / 2 + "px";
});

addEventListener("mouseup", (event) => {
  if (!held) return;
  const { from } = held;
  const to = under(event);
  held = null;
  if (to === from) return draw();
  if (to === null || !move(from, to, false)) {
    record.errors++;
    chosen = null;
    draw();
  }
});

const [light, dark, mark] = THEMES[options.theme ?? "brown"];
const style = document.documentElement.style;
const page = options.page ?? "#262421";
for (const [name, value] of Object.entries({ light, dark, mark, page, size: size + "px", ink: "#999" }))
  style.setProperty("--" + name, value);
element.style.left = (options.x ?? 40) + "px";
element.style.top = (options.y ?? 40) + "px";
const text = document.getElementById("text");
text.style.left = Number(options.x ?? 40) + 8 * size + 24 + "px";
text.textContent = "Two players use this board on one device. Drag a piece, or click it and then click a square.";
draw();
