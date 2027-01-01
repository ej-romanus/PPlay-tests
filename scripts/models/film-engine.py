#!/usr/bin/env python3
"""Writes PPlay's own network for films as a model for the neural engine. It makes brightness twice as large and colour as large as the film.

    pip install numpy coremltools
    scripts/models/film-engine.py WEIGHTS.npz ArtCNN_C4F16_Film
    scripts/models/film-engine.py WEIGHTS.npz ArtCNN_C4F16_Anime PAINT.npz

It sees the film folded, four dots as four parts of one, so that each layer has a quarter of the places to work on, and the film's own colour
fits beside them. WEIGHTS.npz has head.w (filters, 6, 3, 3), head.b, body.0.w and so on, and tail.w (24, filters, 3, 3): sixteen parts of
brightness, four of blue and four of red. What the first layer gives is added again before the last one. With a second file of weights, PAINT.npz,
the colour is left out, and the output of that name says something else instead, a number for each 4x4 dots of the film (the same in all sixteen). In its
first half: how surely that place is painted and not drawn. In its second: how surely the film itself is better there than what was made of it. The app
leads the film's own colour there and has no use for another. The app makes the sizes fit the
film (`fitted` in SMPVFrameStage.mm) and keeps what it made by this file's length. Weights of the same shape have the same length, so give
each new network another VERSION, one letter longer. How it was trained and what it brings: docs/superpowers/plans/2026-12-29-finer-colour.md.
"""
import sys
from pathlib import Path

import numpy as np
from coremltools.proto import FeatureTypes_pb2, Model_pb2

MODELS = Path(__file__).resolve().parents[2] / "Resources/mpv/models"
WIDTH, HEIGHT = 1920, 1080
VERSION = "12345678901"
# The one for anime went on from there.
LEARNED = ", then on drawings that a program made and stills of anime"


def main(weights, name, paint=None):
    kept = np.load(weights)
    model = Model_pb2.Model()
    model.specificationVersion = 7
    model.description.metadata.shortDescription = f"{name}: brightness and colour, PPlay's own, trained on open films (CC BY 4.0){LEARNED if 'Anime' in name else ''}" + VERSION[1:]
    places = [(model.description.input, "film", (1, 1, HEIGHT, WIDTH)), (model.description.input, "colour", (1, 2, HEIGHT // 2, WIDTH // 2)),
              (model.description.output, "larger", (1, 1, HEIGHT * 2, WIDTH * 2)), (model.description.output, "tint", (1, 2, HEIGHT, WIDTH))]
    for where, title, shape in places:
        feature = where.add()
        feature.name = title
        feature.type.multiArrayType.shape.extend(shape)
        feature.type.multiArrayType.dataType = FeatureTypes_pb2.ArrayFeatureType.FLOAT16
    network = model.neuralNetwork
    network.arrayInputShapeMapping = 1

    def layer(title, *inputs):
        made = network.layers.add()
        made.name = title
        made.input.extend(inputs)
        made.output.append(title)
        return made

    def convolution(title, source, weight, bias, step=1, apart=1):
        made = layer(title, source).convolution
        made.outputChannels, made.kernelChannels = weight.shape[:2]
        made.nGroups = 1
        made.kernelSize.extend(weight.shape[2:])
        made.stride.extend([step, step])
        made.dilationFactor.extend([apart, apart])
        for _ in range(2):
            border = made.valid.paddingAmounts.borderAmounts.add()
            border.startEdgeSize = border.endEdgeSize = weight.shape[2] // 2 * apart
        made.hasBias = True
        made.weights.float16Value = weight.astype(np.float16).tobytes()
        made.bias.float16Value = bias.astype(np.float16).tobytes()

    def fold(title, source, by, apart):
        made = layer(title, source).reorganizeData
        made.mode = made.DEPTH_TO_SPACE if apart else made.SPACE_TO_DEPTH
        made.blockSize = by

    def paints(seen):
        """Where the film is painted, seen in the film and in what was made of it, at a quarter of the film's size, and wider around at an eighth."""
        def drawn(title, source, part, **how):
            convolution(title, source, seen[part + ".weight"], seen[part + ".bias"], **how)
            layer(title + " on", title).activation.ReLU.SetInParent()
            return title + " on"

        def plus(title, *both):
            layer(title, *both).add.SetInParent()
            return title

        fold("pieces", "film", 4, False)
        fold("made", "light", 2, False)
        layer("pieces of both", "pieces", "made").concat.sequenceConcat = False
        near = drawn("seen", "pieces of both", "head")
        near = plus("near", near, drawn("near 2", drawn("near 1", near, "f1"), "f2"))
        wide = drawn("wide", near, "down", step=2)
        for i, apart in enumerate(seen["apart"]):
            wide = plus(f"wider {i}", wide, drawn(f"wider {i} 1", wide, f"mid.{i}", apart=int(apart)))
        # Four dots of each part lie behind one another there, and the engine wants the parts of a dot side by side.
        parts = seen["back.weight"].shape[0] // 4
        side = [part * 4 + dot for dot in range(4) for part in range(parts)]
        convolution("back", wide, seen["back.weight"][side], seen["back.bias"][side])
        fold("back again", "back", 2, True)
        last = drawn("known", plus("all", near, "back again"), "last")
        # Two numbers for each place, one in each half.
        convolution("tone", last, np.tile(seen["out.weight"], (16, 1, 1, 1)), np.tile(seen["out.bias"], 16))
        fold("tint", "tone", 4, True)

    fold("folded", "film", 2, False)
    layer("both", "folded", "colour").concat.sequenceConcat = False
    convolution("head", "both", kept["head.w"], kept["head.b"])
    last, count = "head", sum(key.startswith("body.") and key.endswith(".w") for key in kept.files)
    for i in range(count):
        convolution(f"layer {i}", last, kept[f"body.{i}.w"], kept[f"body.{i}.b"])
        last = f"layer {i}"
        if i < count - 1:
            layer(f"on {i}", last).activation.ReLU.SetInParent()
            last = f"on {i}"
    layer("sum", last, "head").add.SetInParent()
    # Each has a last layer of its own, so that nothing has to be taken apart. The engine wants blue and red of a dot side by side.
    side = [16 + part * 4 + dot for dot in range(4) for part in range(2)]
    convolution("light", "sum", kept["tail.w"][:16], kept["tail.b"][:16])
    fold("larger", "light", 4, True)
    if paint:
        paints(np.load(paint))
    else:
        convolution("tone", "sum", kept["tail.w"][side], kept["tail.b"][side])
        fold("tint", "tone", 2, True)
    (MODELS / f"{name}.mlmodel").write_bytes(model.SerializeToString())


if __name__ == "__main__":
    main(*sys.argv[1:])
