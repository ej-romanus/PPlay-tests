#!/usr/bin/env python3
"""Writes a trained network of ArtCNN's shape (C4F16) into the app, in the three forms that it has there: the shader, what the engine
draws of it on the graphics chip, and the model for the neural engine.

    pip install numpy coremltools
    scripts/models/film.py WEIGHTS.npz ArtCNN_C4F16_Film

WEIGHTS.npz has c.0.weight (16, 1, 3, 3), c.0.bias (16) and so on to c.6. The shader and the model of ArtCNN C4F16 DS are the pattern, and
all their numbers are replaced. Networks up to now begin where a film is enlarged 1.3 times. This one begins at 1.2, because 1080p on an
11-inch iPad is 1.26 times. How it was trained and what it brings: docs/superpowers/plans/2026-12-28-closer-to-the-studio.md.
"""
import hashlib
import json
import re
import sys
from pathlib import Path

import numpy as np

MPV = Path(__file__).resolve().parents[2] / "Resources/mpv"
PATTERN, PATTERNS_WORDS, BEGINS = "ArtCNN_C4F16_DS", "ArtCNN C4F16 DS", "1.2"
NUMBER = re.compile(r"-?\d+(?:\.\d+)?(?:e-?\d+)?")
# Winograd's F(2x2, 3x3): sixteen sums of the nine weights, with which four dots take less work.
SUMS = np.array([[1, 0, 0], [.5, .5, .5], [.5, -.5, .5], [0, 0, 1]])


def shader(text, layers, name):
    """Each layer first has its 16 (or 4) constants, and then, for each four of its results, the weights of each dot."""
    parts = re.split(r"(?m)^(?=//!DESC )", text)
    for at, (weight, bias) in enumerate(layers, 1):
        lines, results, dots = parts[at].split("\n"), {}, {}
        for i, line in enumerate(lines):
            if start := re.match(r"\s*V4 result(\d) = V4\(", line):
                numbers = bias[int(start[1]) * 4:][:4]
            elif part := re.match(r"\s*result(\d) \+= (V4|M4)\((.*)\) \* inp_(\d+)_(\d)_(\d);", line):
                out, into, x, y = int(part[1]) * 4, int(part[4]), int(part[5]), int(part[6])
                numbers = weight[out:out + 4, into * 4:into * 4 + 4, y, x].T.ravel() if part[2] == "M4" else weight[out:out + 4, into, y, x]
            else:
                continue
            opening, closing = line.index("(") + 1, line.index(")")
            assert len(numbers) == len(line[opening:closing].split(",")), line
            lines[i] = line[:opening] + ", ".join(str(np.float32(n)) for n in numbers) + line[closing:]
            results[i] = numbers
        assert sum(len(n) for n in results.values()) == weight.size + bias.size, f"layer {at}"
        parts[at] = "\n".join(lines)
    made = "".join(parts).replace(PATTERNS_WORDS, name.replace("_", " ")).replace("/ 1.3 >", f"/ {BEGINS} >")
    return made.replace("\n//!DESC", "\n// The weights are PPlay's own, trained on from those of ArtCNN C4F16 DS with open films that Netflix shares (CC BY 4.0).\n\n//!DESC", 1)


def packed(weight, bias, pattern):
    out, into = weight.shape[:2]
    sums = np.einsum("pa,oiab,qb->oipq", SUMS, weight.astype(np.float64), SUMS).reshape(out, into, 16)
    full = np.zeros((out, max(4, into), 16))
    full[:, :into] = sums
    block = full.reshape(out // 4, 4, -1, 4, 16).transpose(2, 4, 0, 3, 1).ravel()
    made = np.concatenate([block, bias, pattern[len(block) + len(bias):]]).astype(np.float16)
    return made


def main(weights, name):
    kept = np.load(weights)
    layers = [(kept[f"c.{i}.weight"], kept[f"c.{i}.bias"]) for i in range(7)]
    text = shader((MPV / f"shaders/{PATTERN}.glsl").read_text(), layers, name)
    (MPV / f"shaders/{name}.glsl").write_text(text)

    passes, block = json.loads((MPV / "metal/passes.json").read_text()), (MPV / "metal/networks.bin").read_bytes()
    known = np.frombuffer(block, np.float16)
    mine = passes.get(f"{name}.glsl")                         # made before: its place is used again
    entry = json.loads(json.dumps(passes[f"{PATTERN}.glsl"]).replace("/ 1.3 >", f"/ {BEGINS} >").replace(PATTERNS_WORDS, name.replace("_", " ")))
    entry["sha256"] = hashlib.sha256(text.encode()).hexdigest()
    block = bytearray(block)
    for at, (weight, bias) in enumerate(layers):
        size = 16 * max(4, weight.shape[1]) * weight.shape[0] + 128
        made = packed(weight, bias, known[entry["passes"][at]["weights"] // 2:][:size]).tobytes()
        place = mine["passes"][at]["weights"] if mine else -(-len(block) // 256) * 256
        block.extend(bytes(max(0, place + len(made) - len(block))))
        block[place:place + len(made)] = made
        entry["passes"][at]["weights"] = place
    passes[f"{name}.glsl"] = entry
    (MPV / "metal/networks.bin").write_bytes(block)
    (MPV / "metal/passes.json").write_text(json.dumps(dict(sorted(passes.items())), indent=2) + "\n")

    from coremltools.proto import Model_pb2
    model = Model_pb2.Model()
    model.ParseFromString((MPV / f"models/{PATTERN}.mlmodel").read_bytes())
    convolutions = [layer.convolution for layer in model.neuralNetwork.layers if layer.WhichOneof("layer") == "convolution"]
    assert len(convolutions) == len(layers)
    for convolution, (weight, bias) in zip(convolutions, layers):
        for place, numbers in (convolution.weights, weight), (convolution.bias, bias):
            made = numbers.astype(np.float16).tobytes()
            assert len(made) == len(place.float16Value)
            place.float16Value = made
    model.description.metadata.shortDescription = f"{name}, trained on from {PATTERNS_WORDS}"
    (MPV / f"models/{name}.mlmodel").write_bytes(model.SerializeToString())


if __name__ == "__main__":
    main(*sys.argv[1:])
