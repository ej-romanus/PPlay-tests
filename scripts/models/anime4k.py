#!/usr/bin/env python3
"""Makes the models that do Anime4K's Restore on the neural engine from the shaders in Resources/mpv/shaders.

They have the very weights of the shaders: a picture in red, green and blue goes in, and comes out restored. Upscale stays with
the graphics chip, which works at the same time. The app writes the size of the film into a copy (SMPVFrameStage.mm).

    pip install coremltools numpy
    scripts/models/anime4k.py                # writes Resources/mpv/models/Anime4K_Restore_*.mlmodel
    scripts/models/anime4k.py --check        # draws a picture with the shaders' sums and with the models' layers

On an M1 Pro, for a film of 1920 by 1080 (measured 27 December 2026):

                                                    UL      VL
    as below                                        31.5    25.2 ms
    a small layer after each, added one by one      36.7    28.4        (until then)
    all that is added by one layer at the end       34.3    24.3
    each value once, and a small layer to turn it   60      40
    without what is added, to see what it costs     25.4    16.6
    on the graphics chip                            21.5    11.7
    in two rows of two pieces, with 688 rows        16.5    12.9 ms instead of 20.2 and more
    in three rows of them, with 832 rows            20.2    15.6    instead of 22.8 and 17.7 in two

The neural engine is slow at moving values around, not at sums. So a convolution makes each value and its opposite, and cutting
both off below zero gives the two parts that the shaders want. The values of each layer are read once: what they add to the
picture is worked out together with the next layer (beside), and comes first in its results. The same as an ML program takes
just as long.

The app cuts the picture into pieces, and each goes through all the layers before the next one begins, because what lies between two
layers of a whole picture is more than the engine's own memory holds (PPPieces.h).
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
SHADERS, MODELS = ROOT / "Resources/mpv/shaders", ROOT / "Resources/mpv/models"
# A size that no weight can be mistaken for. The app looks for both in the file and puts the film's in their place.
WIDTH, HEIGHT = 1920, 1080
NUMBER = r"[-+0-9.e]+"


class Layer:
    """One convolution: every four results are a pass of their own in the shader."""

    def __init__(self, sources, split):
        self.sources, self.split = sources, split   # the names it reads, and whether it sees them as positive and negative parts
        self.names, self.weights, self.bias = [], [], []


def passes(text):
    for part in re.split(r"(?=^//!DESC)", text, flags=re.M)[1:]:
        tags = {}
        for key, value in re.findall(r"^//!(\w+) (.*)$", part, flags=re.M):
            tags.setdefault(key, []).append(value.strip())
        yield tags, part


def read(path):
    """The layers of a shader, in order. The last one's results are added to the picture."""
    layers = []
    for tags, code in passes(path.read_text()):
        # What each go_0(x, y) or g_0 stands for: a texture, and whether it is turned round before what is below zero is cut off.
        inputs = {}
        for name, body in re.findall(r"^#define (go?_\d+)(?:\(x_off, y_off\))? (.*)$", code, flags=re.M):
            sign = -1 if "-(" in body else 1
            inputs[name] = (re.search(r"(\w+)_tex(?:Off)?\(", body)[1], sign, "max(" in body)
        sources = list(dict.fromkeys(source for source, _, _ in inputs.values()))
        split = any(cut for _, _, cut in inputs.values())
        assert all(cut == split for _, _, cut in inputs.values())
        kernel = 3 if "_texOff" in code else 1
        # Results, then the positive and the negative part of every value, then down and across.
        weights = np.zeros((4, 2 if split else 1, len(sources) * 4, kernel, kernel), np.float64)
        terms = re.findall(rf"mat4\(([^)]*)\) \* (go?_\d+)(?:\(({NUMBER}), ({NUMBER})\))?;", code)
        assert len(terms) == len(inputs) * kernel * kernel == code.count("mat4("), path
        for numbers, name, x, y in terms:
            source, sign, _ = inputs[name]
            at = sources.index(source) * 4
            # GLSL writes matrices column by column, and a column belongs to one value that comes in.
            matrix = np.array([float(n) for n in numbers.split(",")]).reshape(4, 4).T
            place = (int(float(y)) + 1, int(float(x)) + 1) if kernel == 3 else (0, 0)
            weights[(slice(None), 0 if sign > 0 else 1, slice(at, at + 4)) + place] += matrix
        bias = [float(n) for n in re.search(r"result \+= vec4\(([^)]*)\);", code)[1].split(",")]
        if not layers or layers[-1].sources != sources:
            layers.append(Layer(sources, split))
        layers[-1].names.append(tags.get("SAVE", ["MAIN"])[0])
        layers[-1].weights.append(weights)
        layers[-1].bias.append(bias)
        if re.search(r"return result \+ MAIN_tex\(MAIN_pos\)", code):
            layers[-1].names[-1] = "MAIN"
    for layer in layers:
        layer.weights, layer.bias = np.concatenate(layer.weights), np.concatenate(layer.bias)
    return layers


def both_ways(weights, bias):
    return np.concatenate([weights, -weights]), np.concatenate([bias, -bias])


def both_parts(weights):
    return np.concatenate([weights[:, 0], weights[:, 1]], axis=1)


def network(name):
    """The steps of a model: (kind, name, inputs, weights, bias). For a part of what comes in, the weights are where it begins and ends."""
    *layers, last = read(SHADERS / f"{name}.glsl")
    assert layers[0].sources == ["MAIN"] and all(layer.sources == before.names for before, layer in zip(layers, layers[1:]))
    # What each layer adds to the picture, as three rows of weights for its values both ways. Nothing for the first ones of UL.
    adds = []
    for layer in layers:
        at = [last.sources.index(name) * 4 + k for name in layer.names if name in last.sources for k in range(4)]
        assert len(at) in (0, len(layer.bias))
        adds.append(both_parts(last.weights[np.ix_(range(3), [0, 1], at)])[:, :, 0, 0] if at else None)
    assert adds[-1] is not None, "the last layer has to count, or its bias is lost"
    return beside(layers, adds, last.bias[:3])


def in_the_middle(weights):
    """A layer that looks at one dot only, as one of three by three."""
    made = np.zeros(weights.shape + (3, 3))
    made[:, :, 1, 1] = weights
    return made


def beside(layers, adds, bias):
    """What a layer adds to the picture is worked out by the layer after it, before its own values, so that they are read only once."""
    steps, parts = [], []

    def step(kind, name, inputs, weights=None, bias=None):
        steps.append((kind, name, inputs, weights, bias))
        return name

    before = "film"
    for number, layer in enumerate(layers):
        weights, own = both_ways(both_parts(layer.weights) if number else layer.weights[:, 0, :3], layer.bias)
        count, more = len(own), adds[number - 1] if number else None
        if more is not None:
            weights, own = np.concatenate([in_the_middle(more), weights]), np.concatenate([np.zeros(3), own])
        made = step("conv", f"restore {number}", [before], weights, own)
        if more is not None:
            parts.append(step("part", f"restore {number} gives", [made], (0, 3)))
            made = step("part", f"restore {number} keeps", [made], (3, 3 + count))
        before = step("relu", f"restore {number} above", [made])
    total = step("conv", "restore end", [before], adds[-1][:, :, None, None], bias)
    for number, part in enumerate(parts):
        total = step("add", f"restore sum {number}", [total, part])
    step("add", "larger", [total, "film"])
    return steps


def model(steps):
    from coremltools.proto import FeatureTypes_pb2, Model_pb2, NeuralNetwork_pb2
    made = Model_pb2.Model(specificationVersion=7)
    for features, name in ((made.description.input, "film"), (made.description.output, "larger")):
        feature = features.add(name=name)
        feature.type.multiArrayType.shape.extend([1, 3, HEIGHT, WIDTH])
        feature.type.multiArrayType.dataType = FeatureTypes_pb2.ArrayFeatureType.FLOAT16
    network = made.neuralNetwork
    network.arrayInputShapeMapping = NeuralNetwork_pb2.EXACT_ARRAY_MAPPING
    for kind, name, inputs, weights, bias in steps:
        layer = network.layers.add(name=name, input=inputs, output=[name])
        if kind == "conv":
            conv = layer.convolution
            conv.outputChannels, conv.kernelChannels = weights.shape[:2]
            conv.nGroups, conv.hasBias = 1, True
            conv.kernelSize.extend(weights.shape[2:])
            conv.stride.extend([1, 1])
            conv.dilationFactor.extend([1, 1])
            conv.same.SetInParent()
            conv.weights.float16Value = weights.astype("<f2").tobytes()
            conv.bias.float16Value = np.asarray(bias).astype("<f2").tobytes()
        elif kind == "relu":
            layer.activation.ReLU.SetInParent()
        elif kind == "part":
            layer.slice.startIndex, layer.slice.endIndex = weights
            layer.slice.stride, layer.slice.axis = 1, NeuralNetwork_pb2.SliceLayerParams.CHANNEL_AXIS
        else:
            layer.add.SetInParent()
    data = made.SerializeToString()
    # Batch, colours, height and width, as the app looks for them.
    size = FeatureTypes_pb2.ArrayFeatureType(shape=[1, 3, HEIGHT, WIDTH]).SerializeToString()
    assert data.count(size[2:]) == 2, "the size has to be there once for each"
    return data


def resized(data, height, width):
    """For a picture of another size, as the app does it (SMPVFrameStage.mm)."""
    def packed(*size):
        return bytes(byte for number in size for byte in (number & 127 | 128, number >> 7))
    return data.replace(b"\x01\x03" + packed(HEIGHT, WIDTH), b"\x01\x03" + packed(height, width))


def cut(data, height, width, rows):
    """In pieces, by the app's own code."""
    with tempfile.TemporaryDirectory() as folder:
        source, program = Path(folder) / "cut.cpp", Path(folder) / "cut"
        source.write_text('''#include "PPPieces.h"
            #include <iostream>
            #include <iterator>
            int main(int count, char **given) {
                const std::string model{std::istreambuf_iterator<char>(std::cin), {}};
                std::cout << pieces::cut(model, atoi(given[1]), atoi(given[2]), atoi(given[3]));
            }''')
        subprocess.run(["c++", "-std=c++20", "-O1", f"-I{ROOT / 'Engine/Apple/Shaders'}", source, "-o", program], check=True)
        return subprocess.run([program, str(width), str(height), str(rows)], input=data, stdout=subprocess.PIPE, check=True).stdout


def convolved(value, weights, bias, edge):
    """Beyond the picture its edge goes on, as in a shader, or there is nothing, as in a model."""
    reach = weights.shape[-1] // 2
    around = np.pad(value, ((0, 0), (reach, reach), (reach, reach)), mode="edge" if edge else "constant")
    height, width = value.shape[1:]
    result = np.zeros((weights.shape[0], height, width))
    for y in range(weights.shape[2]):
        for x in range(weights.shape[3]):
            result += np.tensordot(weights[:, :, y, x], around[:, y:y + height, x:x + width], 1)
    return result + np.asarray(bias)[:, None, None]


def drawn_by_shader(picture, name):
    """Step by step what the shader says, without any of the shortcuts above."""
    textures = {"MAIN": np.concatenate([picture, np.ones((1,) + picture.shape[1:])])}
    for layer in read(SHADERS / f"{name}.glsl"):
        value = np.concatenate([textures[name] for name in layer.sources])
        if layer.split:
            value = np.concatenate([np.maximum(value, 0), np.maximum(-value, 0)])
        weights = np.concatenate([layer.weights[:, part] for part in range(layer.weights.shape[1])], axis=1)
        result = convolved(value, weights, layer.bias, edge=True)
        textures.update({name: result[4 * at:4 * at + 4] for at, name in enumerate(layer.names)})
    return picture + result[:3]


def drawn_by_model(picture, data):
    """What the file says."""
    from coremltools.proto import Model_pb2
    model = Model_pb2.Model()
    model.ParseFromString(data)
    values = {"film": picture}
    for layer in model.neuralNetwork.layers:
        first = values[layer.input[0]]
        kind = layer.WhichOneof("layer")
        if kind == "convolution":
            conv = layer.convolution
            weights = np.frombuffer(conv.weights.float16Value, "<f2").reshape(conv.outputChannels, conv.kernelChannels, *conv.kernelSize)
            made = convolved(first, weights.astype(float), np.frombuffer(conv.bias.float16Value, "<f2").astype(float), edge=False)
        elif kind == "activation":
            made = np.maximum(first, 0)
        elif kind == "slice":
            made = first[layer.slice.startIndex:layer.slice.endIndex]
        elif kind == "sliceStatic":
            cut = layer.sliceStatic
            made = first[tuple(slice(begin, end) for begin, end in list(zip(cut.beginIds, cut.endIds))[1:])]
        elif kind == "concatND":
            made = np.concatenate([values[name] for name in layer.input], axis=layer.concatND.axis - 1)
        else:
            made = first + values[layer.input[1]]
        values[layer.output[0]] = made
    assert values["larger"].shape == picture.shape
    return values["larger"]


def main():
    random = np.random.default_rng(1)
    picture = np.clip(np.kron(random.random((3, 16, 20)), np.ones((5, 4))) + random.normal(0, .02, (3, 80, 80)), 0, 1)
    for name in ("Anime4K_Restore_CNN_VL", "Anime4K_Restore_CNN_UL", "Anime4K_Restore_CNN_Soft_VL", "Anime4K_Restore_CNN_Soft_UL"):
        data = model(network(name))
        if "--check" not in sys.argv:
            (MODELS / f"{name}.mlmodel").write_bytes(data)
            print(f"{name}: {len(data)} bytes")
            continue
        # Every layer sees one dot further. Nearer to the edge than that the two see something else beyond it. The weights are halves.
        whole = resized(data, *picture.shape[1:])
        drawn = drawn_by_model(picture, whole)
        apart = np.abs(drawn_by_shader(picture, name) - drawn)[:, 17:-17, 17:-17].max()
        seams = max(np.abs(drawn_by_model(picture, cut(whole, *picture.shape[1:], rows)) - drawn).max() for rows in (2, 3))
        print(f"{name}: at most {apart:.1e} from the shader, and {seams:.1e} more in pieces")
        assert apart < 1e-3 and seams < 1e-9


if __name__ == "__main__":
    main()
