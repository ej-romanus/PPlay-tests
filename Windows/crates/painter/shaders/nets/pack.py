#!/usr/bin/env python3
"""Writes weights.bin: all networks that the Swift app has, with plain weights and in one shape, for src/nets/model.rs.

    pip install numpy
    crates/painter/shaders/nets/pack.py

It reads what the Swift app is built with, in Resources/mpv: metal/passes.json with metal/networks.bin, whose weights were made ready for Winograd's way
(scripts/models/film.py has the sums) and are taken back here, and the two large networks of PPlay's own from models/. Run it again after one of those changed.
"""
import json
import struct
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
MPV = HERE.parents[4] / "Resources/mpv"
SUMS = np.array([[1, 0, 0], [.5, .5, .5], [.5, -.5, .5], [0, 0, 1]])
BACK = np.linalg.pinv(SUMS)

CONVOLUTION, GUESS_ROWS, WEAVE_ROWS, GUESS_COLUMNS, WEAVE_COLUMNS = range(5)
EARLIER, LIGHT, FOLDED, PICTURE = range(4)
ZERO, GOES_ON = range(2)
PLAIN, CUT, CAPPED, BENT = range(4)
(PLANES, DOUBLE, DOUBLE_ABOVE, QUADRUPLE, TONE, ON_PICTURE, ONE_ABOVE, THREE_ABOVE, COLOUR) = range(9)
NOTHING = 255


def halves(all):
    return np.asarray(all, np.float16).tobytes()


def layer(kind=CONVOLUTION, size=3, split=0, source=EARLIER, edge=ZERO, act=PLAIN, end=PLANES, skip=NOTHING, froms=(), each=1, weight=None, bias=(),
        slope=(), raw=None):
    """`weight` is outputs, inputs, rows, dots. With `split` the inputs are there twice: for what is above zero, and for all of it."""
    outs = into = 0
    if weight is not None:
        outs, into = weight.shape[0] // 4, weight.shape[1] // (8 if split else 4)
        # Which of the last four values ever count.
        last = np.abs(weight.reshape(outs * 4, 1 + split, into, 4, size, size)[:, :, -1]).max(axis=(0, 1, 3, 4))
        used = max((i + 1 for i in range(4) if last[i] > 0), default=1)
        if act == BENT and not np.any(slope):
            act = CUT
        if act == BENT and np.all(np.asarray(slope) == 1):
            act = PLAIN
        numbers = halves(weight) + halves(bias) + (halves(slope) if act == BENT else b"")
    else:
        used, numbers = 1, raw if raw is not None else b""
    made = struct.pack("<15B", kind, size, split, source, edge, act, end, skip, outs, into, used, each, len(froms), 0, 0)
    return made + bytes(froms) + struct.pack("<I", len(numbers)) + numbers, outs


class Known:
    def __init__(self):
        self.passes = json.loads((MPV / "metal/passes.json").read_text())
        self.numbers = np.frombuffer((MPV / "metal/networks.bin").read_bytes(), np.float16).astype(np.float64)

    def plain(self, at, into, outs, size, split, bends):
        """The weights of a layer as they were before they were made ready, its constants, and what becomes of values below zero."""
        at //= 2
        many, places = (2 if split else 1), 16 if size == 3 else size * size
        block = self.numbers[at:at + into * places * outs * many * 16].reshape(into, places, outs, many, 4, 4)
        at += block.size
        bias, slope = self.numbers[at:at + outs * 4], self.numbers[at + outs * 4:at + outs * 8] if bends else ()
        # As outputs, what is above zero or all, inputs, places.
        block = block.transpose(2, 5, 3, 0, 4, 1).reshape(outs * 4, many * into * 4, places)
        if size == 3:
            block = np.einsum("ap,oipq,bq->oiab", BACK, block.reshape(outs * 4, many * into * 4, 4, 4), BACK)
        else:
            block = block.reshape(outs * 4, many * into * 4, size, size)
        return block, bias, slope


def read(known, name):
    """The layers of one of them, in the order in which they run."""
    layers, places, chunks = [], {}, {}
    passes = known.passes[name + ".glsl"]["passes"]

    def froms(names):
        """Which layers these came from, and how many fours each of those gives."""
        found = []
        for one in names:
            if not found or places[one][0] != found[-1]:
                found.append(places[one][0])
        assert len(names) % len(found) == 0, name
        return found, len(names) // len(found)

    at = 0
    while at < len(passes):
        one = passes[at]
        kernel, binds, saves, weights = one["kernel"], one["bind"], one.get("save"), one.get("weights")
        kind, *numbers = kernel.split("_")
        add = numbers and numbers[-1] == "add"
        if add:
            numbers.pop()
        number = len(layers)
        assert number < NOTHING
        if kind in ("first", "layer"):
            into, outs = (1, int(numbers[0])) if kind == "first" else (int(numbers[0]), int(numbers[1]))
            split = kind == "layer"
            w, bias, _ = known.plain(weights, into, outs, 3, split, False)
            where = dict(source=PICTURE) if kind == "first" else dict(zip(("froms", "each"), froms(binds[:into])))
            end, following = ON_PICTURE if add else PLANES, passes[at + 1]["kernel"] if at + 1 < len(passes) else ""
            # What only puts these values in their places is done at once.
            if following.startswith("join_"):
                assert passes[at + 1]["bind"][:-1] == saves
                end = {"join_1": ONE_ABOVE, "join_3": THREE_ABOVE}[following]
                at += 1
            made, _ = layer(split=int(split), edge=GOES_ON, end=end, weight=w, bias=bias, **where)
        elif kind in ("last", "enlarge"):
            into, outs = int(numbers[0]), int(numbers[1])
            w, bias, _ = known.plain(weights, into, outs, 1, True, False)
            end = ON_PICTURE if kind == "last" else ONE_ABOVE if outs == 1 else THREE_ABOVE
            found, each = froms(binds[:into])
            made, _ = layer(size=1, split=1, edge=GOES_ON, end=end, froms=found, each=each, weight=w, bias=bias)
        elif kind in ("dense", "edge", "near", "map"):
            into, outs = int(numbers[0]), 4
            w, bias, slope = known.plain(weights, into, outs, 3, False, True)
            names = list(saves)
            # The wide ones were made in two halves.
            while at + 1 < len(passes) and passes[at + 1]["kernel"] == kernel and passes[at + 1]["bind"] == binds:
                at += 1
                more = known.plain(passes[at]["weights"], into, outs, 3, False, True)
                w, bias, slope = (np.concatenate(pair) for pair in zip((w, bias, slope), more))
                names += passes[at]["save"]
            saves = names
            first = binds[0] in ("LUMA", "NATIVE")
            where = dict(source=PICTURE if binds[0] == "NATIVE" else LIGHT) if first else dict(zip(("froms", "each"), froms(binds)))
            # The last layer looks at the first one and the one before together, so they are added here already.
            after = passes[at + 1]["kernel"]
            skip = places[passes[at + 1]["bind"][into]][0] if after.startswith(("finish_", "colour_")) else NOTHING
            made, _ = layer(edge=ZERO if kind == "dense" else GOES_ON, act=CAPPED if kind == "near" else BENT, skip=skip, weight=w, bias=bias,
                          slope=slope, **where)
        elif kind in ("finish", "above", "subpixel", "colour"):
            into = int(numbers[0])
            w, bias, _ = known.plain(weights, into, 1, 3, False, False)
            found, each = froms(binds[:into])
            end = {"finish": DOUBLE, "above": DOUBLE_ABOVE, "subpixel": DOUBLE, "colour": COLOUR}[kind]
            made, _ = layer(edge=ZERO if kind == "finish" else GOES_ON, end=end, froms=found, each=each, weight=w, bias=bias)
        elif kind == "begin":
            # Light is one value, and four outputs follow each other for each of the 25 dots.
            block = known.numbers[weights // 2:][:104 * 4].reshape(104, 4)
            w = np.zeros((16, 4, 5, 5))
            w[:, 0] = block[:100].reshape(25, 16).T.reshape(16, 5, 5)
            made, _ = layer(size=5, source=LIGHT, edge=GOES_ON, weight=w, bias=block[100:].ravel())
        elif kind == "mix":
            w, bias, slope = known.plain(weights, 4, 4, 1, False, True)
            found, each = froms(binds[:4])
            made, _ = layer(size=1, edge=GOES_ON, act=BENT, skip=places[binds[4]][0], froms=found, each=each, weight=w, bias=bias, slope=slope)
        elif kind in ("row", "column"):
            neurons, where = int(numbers[0]), dict(source=LIGHT) if kind == "row" else dict(froms=[number - 1])
            raw = halves(known.numbers[weights // 2:][:(neurons * 4 + neurons // 8) * 16])
            made, _ = layer(kind=GUESS_ROWS if kind == "row" else GUESS_COLUMNS, size=8, edge=GOES_ON, raw=raw, **where)
            layers.append(made)
            # And the shader after it, which puts the guesses between the rows that were there.
            assert passes[at + 1]["kernel"].startswith("smpv_nnedi3")
            at, number = at + 1, number + 1
            made, _ = layer(kind=WEAVE_ROWS if kind == "row" else WEAVE_COLUMNS, size=8, edge=GOES_ON, end=PLANES if kind == "row" else DOUBLE,
                          froms=[number - 1])
            saves = []
        else:
            raise ValueError(kernel)
        for place, save in enumerate(saves if isinstance(saves, list) else [saves]):
            places[save] = (number, place)
        layers.append(made)
        at += 1
    return layers


def fields(data):
    """The parts of a protobuf message."""
    at, found = 0, []

    def number():
        nonlocal at
        n = by = 0
        while True:
            byte = data[at]
            at, n, by = at + 1, n | (byte & 127) << by, by + 7
            if byte < 128:
                return n

    while at < len(data):
        key = number()
        if key & 7 == 0:
            found.append((key >> 3, number()))
        else:
            size = number() if key & 7 == 2 else 8 if key & 7 == 1 else 4
            found.append((key >> 3, data[at:at + size]))
            at += size
    return found


def large(name, with_tone):
    """One of PPlay's own two. It sees the film folded: four dots of light and the colour that they share are one place."""
    network = dict(fields((MPV / f"models/{name}.mlmodel").read_bytes()))[500]
    convolutions = []
    for field, one in fields(network):
        about = fields(one) if field == 1 else []
        title = next((text.decode() for key, text in about if key == 1), "")
        for key, what in about:
            if key != 100:
                continue
            parts = dict(fields(what))
            shape = (parts[1], parts[2], 3, 3)
            w, bias = (np.frombuffer(dict(fields(parts[part]))[2], np.float16).astype(np.float64) for part in (90, 91))
            convolutions.append((title, w.reshape(shape), bias))
    names = [title for title, _, _ in convolutions]
    body = len(names) - 3
    assert names == ["head"] + [f"layer {i}" for i in range(body)] + ["light", "tone"]
    layers = []
    for number, (title, w, bias) in enumerate(convolutions):
        if title == "head":
            w = np.concatenate([w, np.zeros((w.shape[0], 2, 3, 3))], axis=1)
            made, _ = layer(source=FOLDED, weight=w, bias=bias)
        elif title.startswith("layer"):
            is_last = number == body
            made, _ = layer(act=PLAIN if is_last else CUT, skip=0 if is_last else NOTHING, froms=[number - 1], each=12, weight=w, bias=bias)
        elif title == "light":
            made, _ = layer(end=QUADRUPLE, froms=[body], each=12, weight=w, bias=bias)
        elif with_tone:
            made, _ = layer(end=TONE, froms=[body], each=12, weight=w, bias=bias)
        else:
            continue
        layers.append(made)
    return layers


def main():
    known, nets = Known(), {}
    for file, about in known.passes.items():
        if any("weights" in one for one in about["passes"]):
            nets[file.removesuffix(".glsl")] = read(known, file.removesuffix(".glsl"))
    # The large ones have the names of the small ones, which take over where there is no time for them. The app takes the film's own colour beside lines as
    # crisp as those of the one for anime (SMPVFrameStage.mm), so what it would make of that isn't worked out at all.
    nets["PPlay_Film"], nets["PPlay_Anime"] = large("ArtCNN_C4F16_Film", True), large("ArtCNN_C4F16_Anime", False)
    bodies, table, place = b"", b"", 0
    for name, layers in nets.items():
        body = struct.pack("<B", len(layers)) + b"".join(layers)
        table += struct.pack("<B", len(name)) + name.encode() + struct.pack("<II", len(bodies), len(body))
        bodies += body
    made = b"PPN1" + struct.pack("<HI", len(nets), len(table)) + table + bodies
    (HERE / "weights.bin").write_bytes(made)
    print(len(nets), "networks,", len(made), "bytes")


if __name__ == "__main__":
    main()
