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
    in four pieces, the larger one with 688 rows    16.8            instead of 20.2 ms

The neural engine is slow at moving values around, not at sums. So a convolution makes each value and its opposite, and cutting
both off below zero gives the two parts that the shaders want. The values of each layer are read once: what they add to the
picture is worked out together with the next layer. The larger network does that beside its values (beside), and the smaller one
takes the picture along (carried), which the larger one is too wide for. The same as an ML program takes just as long.

A piece of the picture goes through all the layers before the next one begins, because what lies between two layers of a whole
picture is more than its own memory holds (pieces). Smaller pieces than a quarter are no faster, and each sees a little of the next.
"""
import re
import sys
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
    return (carried if name.endswith("_VL") else beside)(layers, adds, last.bias[:3])


def in_the_middle(weights):
    """A layer that looks at one dot only, as one of three by three."""
    made = np.zeros(weights.shape + (3, 3))
    made[:, :, 1, 1] = weights
    return made


def beside(layers, adds, bias):
    """What a layer adds to the picture is worked out by the layer after it, beside its own values, so that they are read only once."""
    steps, parts = [], []

    def step(kind, name, inputs, weights=None, bias=None):
        steps.append((kind, name, inputs, weights, bias))
        return name

    before = "film"
    for number, layer in enumerate(layers):
        weights, own = both_ways(both_parts(layer.weights) if number else layer.weights[:, 0, :3], layer.bias)
        count, more = len(own), adds[number - 1] if number else None
        if more is not None:
            weights, own = np.concatenate([weights, in_the_middle(more)]), np.concatenate([own, np.zeros(3)])
        made = step("conv", f"restore {number}", [before], weights, own)
        if more is not None:
            parts.append(step("part", f"restore {number} gives", [made], (count, count + 3)))
            made = step("part", f"restore {number} keeps", [made], (0, count))
        before = step("relu", f"restore {number} above", [made])
    total = step("conv", "restore end", [before], adds[-1][:, :, None, None], bias)
    for number, part in enumerate(parts):
        total = step("add", f"restore sum {number}", [total, part])
    step("add", "larger", [total, "film"])
    return steps


def carried(layers, adds, bias):
    """The picture goes through the layers as three more values, and what a layer adds to it is added by the next one. Each value
    travels as its positive and its negative part, so nothing is lost below zero."""
    steps = []
    for number, layer in enumerate(layers):
        count, before = len(layer.bias), len(layers[number - 1].bias)
        weights = np.zeros((count + 3, 2 * before + 6 if number else 3, 3, 3))
        if number:
            weights[:count, :2 * before] = both_parts(layer.weights)
            weights[count:, 2 * before:] = in_the_middle(np.concatenate([np.eye(3), -np.eye(3)], axis=1))
            if adds[number - 1] is not None:
                weights[count:, :2 * before] = in_the_middle(adds[number - 1])
        else:
            weights[:count] = layer.weights[:, 0, :3]
            weights[count:] = in_the_middle(np.eye(3))
        weights, own = both_ways(weights, np.concatenate([layer.bias, np.zeros(3)]))
        # The layer's own values first, both ways, and then the picture.
        order = [*range(count), *range(count + 3, 2 * count + 3), *range(count, count + 3), *range(2 * count + 3, 2 * count + 6)]
        steps.append(("conv", f"restore {number}", [f"restore {number - 1} above"] if number else ["film"], weights[order], own[order]))
        steps.append(("relu", f"restore {number} above", [f"restore {number}"], None, None))
    steps.append(("conv", "larger", [steps[-1][1]], np.concatenate([adds[-1], np.eye(3), -np.eye(3)], axis=1)[:, :, None, None], bias))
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


# What a piece sees of its neighbours: one dot for each layer.
BESIDE = 8


def pieces(data):
    """The same model, but each quarter of the picture goes through it alone. The film's size is a multiple of 16."""
    from coremltools.proto import Model_pb2
    whole = Model_pb2.Model()
    whole.ParseFromString(data)
    made = Model_pb2.Model()
    made.CopyFrom(whole)
    del made.neuralNetwork.layers[:]
    network = made.neuralNetwork

    def part(name, source, begin, end):
        """From begin to end of rows and dots. An end of 0 is the end of what there is."""
        layer = network.layers.add(name=name, input=[source], output=[name])
        layer.sliceStatic.beginIds.extend([0, 0, *begin])
        layer.sliceStatic.endIds.extend([1, 3, *end])
        layer.sliceStatic.beginMasks.extend([False] * 4)
        layer.sliceStatic.endMasks.extend([False, False, *(at == 0 for at in end)])
        layer.sliceStatic.strides.extend([1] * 4)
        layer.sliceStatic.squeezeMasks.extend([False] * 4)

    def join(name, sources, axis):
        network.layers.add(name=name, input=sources, output=[name]).concatND.axis = axis

    half = (HEIGHT // 2, WIDTH // 2)
    for lower in (0, 1):
        for right in (0, 1):
            place, tail = (lower, right), f" {lower}{right}"
            part("film" + tail, "film", [(size - BESIDE) * at for size, at in zip(half, place)], [(size + BESIDE) * (1 - at) for size, at in zip(half, place)])
            for old in whole.neuralNetwork.layers:
                layer = network.layers.add()
                layer.CopyFrom(old)
                layer.name += tail
                layer.input[:] = [name + tail for name in old.input]
                layer.output[:] = [name + tail for name in old.output]
            part("own" + tail, "larger" + tail, [BESIDE * at for at in place], [size * (1 - at) for size, at in zip(half, place)])
        join(f"rows {lower}", [f"own {lower}0", f"own {lower}1"], 3)
    join("larger", ["rows 0", "rows 1"], 2)
    data = made.SerializeToString()
    for numbers in sizes(HEIGHT, WIDTH)[1:]:
        assert data.count(packed(numbers)) == 1, f"{numbers} has to be there once"
    return data


def sizes(height, width):
    """All that depends on the film's size, as the app writes it (SMPVFrameStage.mm)."""
    y, x = height // 2, width // 2
    less, more = -BESIDE, BESIDE
    return [[1, 3, height, width],
            [0, 0, 0, x + less], [0, 0, y + less, 0], [0, 0, y + less, x + less],
            [1, 3, y + more, x + more], [1, 3, y + more, 0], [1, 3, 0, x + more],
            [1, 3, y, x], [1, 3, y, 0], [1, 3, 0, x]]


def packed(numbers):
    """As they are in the file: the bytes of all of them, and two for each that depends on the size."""
    values = b"".join(bytes([n]) if n < 4 else bytes([n & 127 | 128, n >> 7]) for n in numbers)
    return bytes([len(values)]) + values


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
    """What the file says, once the app has written this picture's size into it."""
    from coremltools.proto import Model_pb2
    for numbers, now in zip(sizes(HEIGHT, WIDTH), sizes(*picture.shape[1:])):
        data = data.replace(packed(numbers), packed(now))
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
            made = first[tuple(slice(begin, None if open_ else end) for begin, end, open_ in list(zip(cut.beginIds, cut.endIds, cut.endMasks))[1:])]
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
        whole = model(network(name))
        data = pieces(whole)
        if "--check" not in sys.argv:
            (MODELS / f"{name}.mlmodel").write_bytes(data)
            print(f"{name}: {len(data)} bytes")
            continue
        # Every layer sees one dot further. Nearer to the edge than that the two see something else beyond it. The weights are halves.
        drawn = drawn_by_model(picture, data)
        apart = np.abs(drawn_by_shader(picture, name) - drawn)[:, 17:-17, 17:-17].max()
        seams = np.abs(drawn_by_model(picture, whole) - drawn).max()
        print(f"{name}: at most {apart:.1e} from the shader, and {seams:.1e} from the picture in one piece")
        assert apart < 1e-3 and seams < 1e-9


if __name__ == "__main__":
    main()
