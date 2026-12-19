# Decisions

This file records each choice for Imperator.
Add a new choice at the end.
Do not remove an old choice.
Mark it as replaced.
The plan is in [PROGRESS.md](../PROGRESS.md).

## 2026-12-19: Scope

- Imperator has three uses: analysis, matches between engines, and play on a
  local board on the screen where both sides use the same device.
- It does not play rated or online games against other people through the
  normal player page of a site.
- For online play, use the Lichess Bot API with a registered bot account.
- The first version does not train a model, does not read a physical board,
  and does not play chess variants.

## 2026-12-19: The parts

| Area | Choice | Reason |
|---|---|---|
| Language | Rust | It is fast, and the bot is one process with no Python. |
| Human model | Maia-3 as ONNX | It needs no training, and one model covers each level. |
| Inference | `ort`: TensorRT or CUDA on an RTX 5060, CoreML on a Mac, then the CPU | It answers in a few milliseconds. |
| Strong engine | Stockfish as a UCI process that stays open | It is the strongest engine. |
| Chess rules | `shakmaty` and `shakmaty-uci` | They are correct and fast. |
| Screen | `xcap` | It uses the capture API of each system. |
| Vision | Template matching with `image` and `imageproc` | It needs no training data. |
| Mouse | `enigo` | It operates on each system. |
| Threads | Standard threads and `crossbeam-channel` | They are simple and have a low cost. |
| Measurement | `tracing` and `criterion` | We measure before we make the code faster. |

## 2026-12-19: The rating scale

- Each Elo value inside Imperator is a Lichess blitz rating.
- Only the user interface converts a rating to a different scale.

## 2026-12-19: The name

- The project, the crates, and the programs use the name Imperator.
- The plan also used the name "humanfish". That name is not in use.
- The `crates/uci` package has the name `imperator-protocol`, because the
  program has the name `imperator-uci`.

## 2026-12-19: The license

- Imperator has the GPL-3.0-or-later license. The `shakmaty` crate has the
  same license.
- Maia-3 has the AGPL-3.0 license. The first plan said Apache 2.0, and that
  was not correct.
- The repository and its releases do not contain the Maia-3 files. The user
  downloads them with `scripts/fetch_models.py`.

## 2026-12-19: The source of the ONNX files

- The authors of Maia-3 publish PyTorch files only.
- The ONNX files come from
  [bqrio/maia3-onnx](https://huggingface.co/bqrio/maia3-onnx), because it has
  fp16 and fp32 files and it documents the inputs and the outputs.
- The script fixes the revision and the SHA-256 hash of each file.
- Another person made these files. Thus phase 1 must compare them with the
  original PyTorch model before other code uses them.
- The default size is 79M, the most accurate one. Phase 1 measures its time.
- These files see the current position only. A separate fp16 file accepts the
  last eight positions. Phase 1 decides if Imperator needs it.

## 2026-12-19: The build for one machine

- The release profile uses `lto = "fat"`, `codegen-units = 1`, and
  `panic = "abort"`.
- `target-cpu=native` is not in the repository, because a program from such a
  build can stop on a different processor. The README gives the command.

## 2026-12-19: The model that sees the history

- The default is the 79M fp16 model that sees the last eight positions.
- Maia-3 learned with the history. With and without it, the first move is the
  same on only 84.6 percent of 970 positions.
- The fp32 model is two times faster on a CPU, but it does not see the
  history.

## 2026-12-19: The CPU on a Mac

- This replaces the choice of CoreML on a Mac.
- CoreML needs approximately 51 ms for the 79M fp32 model on an Apple M5. The
  CPU needs 12.8 ms. CoreML does not load the fp16 models.
- `ort` adds CoreML on macOS without a request. The code sets the policy
  `PreferCPU` to prevent this.
- A build with the `coreml` feature can still ask for CoreML.
