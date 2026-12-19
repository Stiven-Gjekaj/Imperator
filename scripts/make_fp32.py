#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "onnx==1.19.1"]
# ///
"""Convert the Maia-3 model that sees the history from fp16 to fp32.

Run it with `uv run scripts/make_fp32.py` after `scripts/fetch_models.py`.

A processor without fp16 instructions for each operation converts each number
again and again. An fp32 model is larger, but it is faster on a CPU. A
graphics card does not need this file.
"""

import argparse
from pathlib import Path

import numpy
import onnx
from onnx import AttributeProto, TensorProto, numpy_helper

MODELS = Path(__file__).resolve().parent.parent / "models"
HALF, FULL = TensorProto.FLOAT16, TensorProto.FLOAT


def tensor(old: TensorProto) -> None:
    if old.data_type == HALF:
        values = numpy_helper.to_array(old).astype(numpy.float32)
        old.CopyFrom(numpy_helper.from_array(values, old.name))


def graph(g: onnx.GraphProto) -> None:
    for value in g.initializer:
        tensor(value)
    for info in [*g.input, *g.output, *g.value_info]:
        if info.type.tensor_type.elem_type == HALF:
            info.type.tensor_type.elem_type = FULL
    for node in g.node:
        for attribute in node.attribute:
            if attribute.type == AttributeProto.TENSOR:
                tensor(attribute.t)
            elif attribute.type == AttributeProto.GRAPH:
                graph(attribute.g)
            elif attribute.name in ("to", "dtype") and attribute.i == HALF:
                attribute.i = FULL


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--folder", type=Path, default=MODELS)
    folder = parser.parse_args().folder
    source = folder / "maia3-79m.fp16.history.onnx"
    if not source.is_file():
        parser.error(f"there is no file {source}: run scripts/fetch_models.py")
    model = onnx.load(source)
    graph(model.graph)
    for function in model.functions:
        for node in function.node:
            assert not any(a.i == HALF for a in node.attribute), "a function uses fp16"
    onnx.checker.check_model(model)
    target = folder / "maia3-79m.fp32.history.onnx"
    part = target.with_suffix(".part")
    onnx.save(model, part)
    part.replace(target)
    print(f"wrote {target}")


if __name__ == "__main__":
    main()
