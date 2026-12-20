# Lichess

This file has the facts that `crates/lichess` uses, and the source of each one.
[SPEC.md](SPEC.md#14-lichess) tells what the application does.

## The sources

- [A]: the [official API documentation](https://lichess.org/api).
  Its text is the OpenAPI files in
  [lichess-org/api](https://github.com/lichess-org/api/tree/master/doc/specs).
  We read these files in December 2026, at specification 2.0.188.
- [A] refers to the [welcome text for bots](https://lichess.org/blog/WvDNticAAMu_mHKP/welcome-lichess-bots).
  The site refused our reader, so we did not read that text.

A fact with no source in this file is marked as "not verified".

## The rules for a bot

All of these are in the part "Bot" of [A].

- A bot account can use an engine. A usual account cannot.
- A bot plays challenge games only. It cannot play in a pool or a tournament.
- A bot cannot play UltraBullet. The time controls 0+1 and ½+0 are permitted.
- A bot obeys the terms of service. It does not abort many games, lose on
  purpose, or raise a rating with arranged games.
- A developer plays casual games during a test.
- The documentation gives no number for the games of one day.

## The account

- `POST /api/bot/account/upgrade` makes an account a bot. Nobody can undo this.
  The account must have no game. [A, Bot]
- `GET /api/account` has `"title": "BOT"` for a bot account. [A, Account]
- The token needs the permission `bot:play` only. This permission covers the
  bot games, the event stream, and the challenges. [A, security of each request]
- `POST /api/token/test` gives the permissions of a token. The token is in the
  body, so it is not in an address. [A, OAuth]
- No request writes the profile. Thus the application shows a text that the
  person copies, and the bot sends a text in the chat of each game. The two
  texts name Imperator, Maia-3, and Stockfish.

## The limits

- Send one request at a time. [A, Rate limiting]
- After the answer 429, wait for one minute. Some limits need more time.
  Imperator waits for 65 seconds, or for the time in `Retry-After` if it is
  longer. [A, Rate limiting]
- A stream stays open, so Imperator counts only its start as a request.
- Each request has a `User-Agent`. Imperator sends the word `imperator` and no
  data about the person.

## The streams

Each line is one JSON object. An empty line comes each 7 seconds. [A, Bot]

- `GET /api/stream/event`: `gameStart`, `gameFinish`, `challenge`,
  `challengeCanceled`, and `challengeDeclined`. When it opens, it sends all
  games and challenges that exist now. A token has one such stream: a new one
  closes the old one.
- `GET /api/bot/game/stream/{id}`: `gameFull` first, then `gameState`,
  `chatLine`, and `opponentGone`. Each state has all moves and the two clocks.

Imperator opens a lost stream again after 1 second, then 2, 4, and up to 60
seconds. The delay starts again after a connection that lived for more than 60
seconds.

## A game

All of these are `POST /api/bot/game/{id}/...`. [A, Bot]

| Path | Effect |
|---|---|
| `move/{uci}` | Plays a move. |
| `draw/yes`, `draw/no` | Offers or accepts a draw, or refuses it. |
| `takeback/yes`, `takeback/no` | The same for a takeback. |
| `abort`, `resign` | Ends the game. |
| `claim-victory`, `claim-draw` | Ends the game after the other player left. |
| `chat` | Sends a text to the player or to the persons who watch. |

- The status `draw` does not tell the reason. Imperator finds it in the
  position.
- `aborted` has no result.
- The last clock of each state belongs to the last move. After a lost
  connection, the clocks of the moves between are not known.
- Imperator claims a draw with `draw/yes` after a third repetition or 50 moves,
  because the other ways to play in Imperator end there. Not verified: the
  documentation does not say that Lichess then ends the game at once. If it
  does not, the request is a usual offer and the game continues.

## Challenges

- `POST /api/challenge/{id}/accept` and `/decline`. The words for a refusal are
  `generic`, `later`, `tooFast`, `tooSlow`, `timeControl`, `rated`, `casual`,
  `standard`, `variant`, `noBot`, and `onlyBot`. [A, Challenges]
- `POST /api/challenge/{user}` sends one. It ends after 20 seconds with no
  answer. The time at the start is 0, 15, 30, 45, 60, or 90 seconds, or whole
  minutes up to 180. The increment is 60 seconds or less. [A, Challenges]
- `GET /api/bot/online` lists the bots that are online, 512 or less. [A, Bot]
  Imperator challenges only a bot from this list, and never a person.

## The games of a user

`GET /api/games/user/{name}` gives public games as PGN text, with the newest one
first. It gives 25 games each second with no token, and 30 with a token.
[A, Games]

## What the tests do

The tests use a server on the same computer. It repeats the examples of the
documentation. No test contacts Lichess, and no test has a true token.
Nobody played a game on the true site with this code.
